//! The page's side of the shell bridge, `window.tc4Shell` (APP-DESIGN 5.7, AD21). Without the
//! shell (a browser, Playwright without a stub) there is no bridge, and every call here does
//! nothing: the buffer then lives in `localStorage` alone.
//!
//! - `bufferChanged(line)`: one `BufferLine` as JSON; the shell appends it to
//!   `drafts-buffer.log`. Fire and forget.
//! - `takeBuffered(): Promise<string[]>`: the shell's current lines, the last per field and
//!   server run, with the entries a removal of the same run ended left out, on every call
//!   (`buffer::current_lines`).
//! - `setCanClose(bool)`: whether everything is saved.
//! - `onCloseRequested(fn)`: `fn` returns `Promise<boolean>`; the page runs the navigation gate
//!   and answers whether everything is saved. The shell closes on `true` and asks its "Unsaved
//!   changes, close anyway?" question on `false`, or if no answer came within 5 s.
//! - `openExternal(url)`: an `http` or `https` page of another site, in the system browser
//!   (5.6 point 8). Without the shell, `window.open` with `noopener`.
//! - `feedbackSend({category, message, name, email, version, attachment}): Promise<{ok:
//!   boolean, reason?: 'offline' | 'timeout' | 'refused' | 'not-configured'}>`: the shell sends
//!   the Feedback report (Q-2) once the page asked the internet question; `category` is the
//!   help desk's English name. A reason the page does not know, or a call that throws, is
//!   `refused`, as in tC4 (`tC4:src/state.jsx:4155-4161`).
//! - `onDownloadDone(fn)`: the shell calls `fn({state, filename})` when a download's save dialog
//!   closes (`completed`, `interrupted`, `cancelled`) and answers a remover.
//! - `setSaveTitle(title)`: the title of a download's Save dialog, in the app language (#1098).
//!   Fire and forget; the shell keeps the last one, and "Save file" before the first and in
//!   place of an empty one.
//! - `printPdf(url): Promise<{ok: true, file} | {ok: false, reason: 'cancelled' | 'failed' |
//!   'refused'}>`: the shell prints the app's own `/print/<job>` page at `url` to a PDF, names it
//!   from the page's `<title>` and saves it; it never rejects.
//! - `installUpdate({path, sha256, size, version}): Promise<{ok: true, action: 'quitting'} |
//!   {ok: true, action: 'saved', file} | {ok: false, reason: 'refused' | 'mismatch' | 'unsaved' |
//!   'failed' | 'busy'}>` (J31): the app update's "Close and install" or "Save to Downloads". The
//!   shell asks tc4 itself which installer is ready, checks the file again, and then starts it
//!   after the close flow (Windows, macOS) or copies it to Downloads (Linux). It never rejects; a
//!   throw or an answer it does not describe is `failed`.
//! - `onCheckForUpdates(fn)`: the shell calls `fn()` when the person chooses the macOS app menu's
//!   "Check for Updates…", and answers a remover.

use js_sys::{Array, Function, Object, Promise, Reflect};
use tc_api::refusal::FeedbackRefusal;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::js;
use crate::app::app_update::InstallAnswer;
use crate::app::feedback::ShellReport;
use crate::app::print::{DownloadDone, PdfAnswer};

fn shell() -> Option<JsValue> {
    let window = js::window().ok()?;
    let shell = Reflect::get(&window, &JsValue::from_str("tc4Shell")).ok()?;
    shell.is_object().then_some(shell)
}

fn method(name: &str) -> Option<(JsValue, Function)> {
    let shell = shell()?;
    let function = Reflect::get(&shell, &JsValue::from_str(name))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    Some((shell, function))
}

pub(super) fn has_bridge() -> bool {
    shell().is_some()
}

/// The desktop shell's `process.platform` (`"darwin"`, `"win32"`, `"linux"`), when running inside
/// Electronite.
pub(super) fn platform() -> Option<String> {
    Reflect::get(&shell()?, &JsValue::from_str("platform"))
        .ok()?
        .as_string()
        .filter(|s| !s.is_empty())
}

pub(super) fn buffer_changed(line: &str) {
    if let Some((shell, function)) = method("bufferChanged") {
        let _ = function.call1(&shell, &JsValue::from_str(line));
    }
}

pub(super) async fn take_buffered() -> Vec<String> {
    let Some((shell, function)) = method("takeBuffered") else {
        return Vec::new();
    };
    let Ok(answer) = function.call0(&shell) else {
        return Vec::new();
    };
    let lines = match answer.dyn_into::<Promise>() {
        Ok(promise) => match JsFuture::from(promise).await {
            Ok(lines) => lines,
            Err(_) => return Vec::new(),
        },
        Err(value) => value,
    };
    if !Array::is_array(&lines) {
        return Vec::new();
    }
    Array::from(&lines)
        .iter()
        .filter_map(|line| line.as_string())
        .collect()
}

pub(super) fn set_can_close(clean: bool) {
    if let Some((shell, function)) = method("setCanClose") {
        let _ = function.call1(&shell, &JsValue::from_bool(clean));
    }
}

/// Registers `answer` with the shell. The closure lives as long as the page.
pub(super) fn on_close_requested(answer: impl Fn() -> Promise + 'static) {
    let Some((shell, function)) = method("onCloseRequested") else {
        return;
    };
    let closure = Closure::<dyn Fn() -> Promise>::new(answer);
    let _ = function.call1(&shell, closure.as_ref());
    closure.forget();
}

/// Opens `url`, an `http` or `https` address, in the system browser, or a new tab without the
/// shell.
pub(crate) fn open_external(url: &str) {
    if let Some((shell, function)) = method("openExternal") {
        let _ = function.call1(&shell, &JsValue::from_str(url));
        return;
    }
    if let Ok(window) = js::window() {
        let _ = window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
    }
}

/// Whether the shell offers a folder picker: without it there is no USB export (a browser gets
/// the Burrito zip download instead, APP-DESIGN §5.7).
pub(crate) fn has_choose_folder() -> bool {
    method("chooseFolder").is_some()
}

pub(crate) fn has_choose_file() -> bool {
    method("chooseFile").is_some()
}

/// The shell's folder or file picker: the path chosen, `None` when cancelled or absent.
async fn choose(name: &str) -> Option<String> {
    let (shell, function) = method(name)?;
    let answer = function.call0(&shell).ok()?;
    let answer = match answer.dyn_into::<Promise>() {
        Ok(promise) => JsFuture::from(promise).await.ok()?,
        Err(value) => value,
    };
    answer.as_string().filter(|path| !path.is_empty())
}

pub(crate) async fn choose_folder() -> Option<String> {
    choose("chooseFolder").await
}

pub(crate) async fn choose_file() -> Option<String> {
    choose("chooseFile").await
}

/// Whether the shell can print a PDF: without it there is no PDF export (`tC4:src/data/export/pdf.ts:120`).
pub(crate) fn has_print_pdf() -> bool {
    method("printPdf").is_some()
}

/// Asks the shell to print `url`, a `/print/<job>` page, to a PDF and save it. Without the
/// shell, a failure: the PDF item exists only with it. The contract says the promise never
/// rejects; a rejection, a throw or an answer it does not describe is a failure.
pub(crate) async fn print_pdf(url: &str) -> PdfAnswer {
    let Some((shell, function)) = method("printPdf") else {
        return PdfAnswer::Failed;
    };
    let Ok(answer) = function.call1(&shell, &JsValue::from_str(url)) else {
        return PdfAnswer::Failed;
    };
    let answer = match answer.dyn_into::<Promise>() {
        Ok(promise) => match JsFuture::from(promise).await {
            Ok(answer) => answer,
            Err(_) => return PdfAnswer::Failed,
        },
        Err(value) => value,
    };
    let field = |name: &str| Reflect::get(&answer, &JsValue::from_str(name)).ok();
    if field("ok").and_then(|ok| ok.as_bool()) == Some(true) {
        return match field("file").and_then(|file| file.as_string()) {
            Some(file) => PdfAnswer::Saved(file),
            None => PdfAnswer::Failed,
        };
    }
    match field("reason")
        .and_then(|reason| reason.as_string())
        .as_deref()
    {
        Some("cancelled") => PdfAnswer::Cancelled,
        _ => PdfAnswer::Failed,
    }
}

/// Whether the shell reports the end of each download (`onDownloadDone`).
pub(crate) fn has_download_done() -> bool {
    method("onDownloadDone").is_some()
}

/// Hands the shell's download reports to `listener` while the calling view lives, as tC4's
/// `ExportMenu` effect does: the remover the shell answers runs when the view goes. Without
/// the shell, nothing: no report ever comes.
pub(crate) fn on_download_done(listener: impl Fn(DownloadDone) + 'static) {
    let Some((shell, function)) = method("onDownloadDone") else {
        return;
    };
    let closure = Closure::<dyn Fn(JsValue)>::new(move |report: JsValue| {
        let field = |name: &str| {
            Reflect::get(&report, &JsValue::from_str(name))
                .ok()
                .and_then(|value| value.as_string())
        };
        listener(DownloadDone::of(
            field("state").as_deref(),
            field("filename").unwrap_or_default(),
        ));
    });
    let remover = function
        .call1(&shell, closure.as_ref())
        .ok()
        .and_then(|remover| remover.dyn_into::<Function>().ok());
    match remover {
        Some(remover) => {
            let kept = send_wrapper::SendWrapper::new((closure, remover));
            leptos::prelude::on_cleanup(move || {
                let (_closure, remover) = kept.take();
                let _ = remover.call0(&JsValue::NULL);
            });
        }
        // A shell that answers no remover keeps calling the listener, so it must outlive the view.
        None => closure.forget(),
    }
}

/// Gives the shell the title of a download's Save dialog. Without the shell, nothing.
pub(super) fn set_save_title(title: &str) {
    if let Some((shell, function)) = method("setSaveTitle") {
        let _ = function.call1(&shell, &JsValue::from_str(title));
    }
}

/// Whether the shell can send a Feedback report.
pub(crate) fn has_feedback_send() -> bool {
    method("feedbackSend").is_some()
}

/// The shell's answer to a Feedback report; `None` when there is no shell to send it.
pub(crate) async fn feedback_send(report: &ShellReport) -> Option<Result<(), FeedbackRefusal>> {
    let (shell, function) = method("feedbackSend")?;
    let body = Object::new();
    for (name, value) in [
        ("category", report.category),
        ("message", report.message.as_str()),
        ("name", report.name.as_str()),
        ("email", report.email.as_str()),
        ("version", report.version.as_str()),
        ("attachment", report.attachment.as_str()),
    ] {
        let _ = Reflect::set(&body, &JsValue::from_str(name), &JsValue::from_str(value));
    }
    let refused = Some(Err(FeedbackRefusal::Refused));
    let Ok(answer) = function.call1(&shell, &body) else {
        return refused;
    };
    let answer = match answer.dyn_into::<Promise>() {
        Ok(promise) => match JsFuture::from(promise).await {
            Ok(answer) => answer,
            Err(_) => return refused,
        },
        Err(value) => value,
    };
    let ok = Reflect::get(&answer, &JsValue::from_str("ok"))
        .ok()
        .and_then(|ok| ok.as_bool())
        .unwrap_or(false);
    if ok {
        return Some(Ok(()));
    }
    let reason = Reflect::get(&answer, &JsValue::from_str("reason"))
        .ok()
        .and_then(|reason| reason.as_string());
    Some(Err(reason
        .as_deref()
        .and_then(FeedbackRefusal::from_shell_reason)
        .unwrap_or(FeedbackRefusal::Refused)))
}

/// Whether the shell can hand over a downloaded installer (J31). Without it the app update's
/// Ready offers the download page.
pub(crate) fn has_install_update() -> bool {
    method("installUpdate").is_some()
}

/// Hands the verified installer to the shell: its four values are a claim the shell checks
/// against tc4's own `app/updateStatus`. Without the shell, or when the call throws or answers
/// something the contract does not describe, `failed`.
pub(crate) async fn install_update(ready: &tc_api::app_update::ReadyUpdate) -> InstallAnswer {
    let failed = InstallAnswer::Refused(crate::app::app_update::InstallRefusal::Failed);
    let Some((shell, function)) = method("installUpdate") else {
        return failed;
    };
    // The number is exact: tc4 refuses an asset over 1 GiB, far below 2^53 bytes.
    #[expect(
        clippy::cast_precision_loss,
        reason = "an installer's size is below 2^53"
    )]
    let size = ready.size as f64;
    let body = Object::new();
    for (name, value) in [
        ("path", JsValue::from_str(&ready.path)),
        ("sha256", JsValue::from_str(ready.sha256.as_str())),
        ("size", JsValue::from_f64(size)),
        ("version", JsValue::from_str(ready.version.as_str())),
    ] {
        let _ = Reflect::set(&body, &JsValue::from_str(name), &value);
    }
    let Ok(answer) = function.call1(&shell, &body) else {
        return failed;
    };
    let answer = match answer.dyn_into::<Promise>() {
        Ok(promise) => match JsFuture::from(promise).await {
            Ok(answer) => answer,
            Err(_) => return failed,
        },
        Err(value) => value,
    };
    let field = |name: &str| Reflect::get(&answer, &JsValue::from_str(name)).ok();
    let text = |name: &str| field(name).and_then(|value| value.as_string());
    InstallAnswer::of_shell(
        field("ok").and_then(|ok| ok.as_bool()),
        text("action").as_deref(),
        text("file"),
        text("reason").as_deref(),
    )
}

/// Registers `listener` for the macOS app menu's "Check for Updates…". The closure lives as long
/// as the page, as the close guard's does. Without the shell, or on a shell without the member,
/// nothing: the account menu's row is the way in there.
pub(super) fn on_check_for_updates(listener: impl Fn() + 'static) {
    let Some((shell, function)) = method("onCheckForUpdates") else {
        return;
    };
    let closure = Closure::<dyn Fn()>::new(listener);
    let _ = function.call1(&shell, closure.as_ref());
    closure.forget();
}
