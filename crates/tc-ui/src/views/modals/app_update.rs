//! The app update's dialog (J31): "Update translationCore", drawn from
//! `crate::app::app_update::AppUpdateFlow`. One dialog for every step: asking GitHub, the
//! newest version, the offer, the download with its progress and Cancel, the installer ready,
//! the zip saved to Downloads, and each failure in one sentence. It decides nothing: every
//! press is an event of the flow.

use std::sync::Arc;

use leptos::prelude::*;
use tc_api::app_update::{AppUpdateOffer, InstallerKind, ReadyUpdate, ReleaseVersion};

use crate::app::app_update::{
    AppUpdateEvent, AppUpdateFlow, InstallRefusal, install_label, ready_text,
};
use crate::app::internet::InternetFlow;
use crate::app::web::{Actions, AppCtx, use_app};
use crate::ds::{
    Attrs, Button, ButtonVariant, Callout, CalloutTone, ProgressBar, Spinner, Stack, Text, TextRole,
};
use crate::i18n::{Key, keys, t};

/// The dialog, while the flow is not closed.
#[component]
pub fn AppUpdateDialog() -> impl IntoView {
    let Some(AppCtx { s, actions }) = use_app() else {
        return ().into_any();
    };
    let flow = s.app_update.clone();
    let open = {
        let flow = flow.clone();
        Memo::new(move |_| flow.with(AppUpdateFlow::is_open))
    };
    // The internet question shows over this dialog: until it is answered, nothing is asked of
    // GitHub, and the dialog must not say it is.
    let question = {
        let internet = s.layers.internet.clone();
        Memo::new(move |_| internet.with(InternetFlow::is_open))
    };
    (move || open.get().then(|| dialog(&flow, question, &actions))).into_any()
}

/// A version's sentence.
fn said(key: Key, version: &ReleaseVersion) -> String {
    t(key, &[("version", &version.as_str())])
}

fn installer_name(installer: InstallerKind) -> &'static str {
    match installer {
        InstallerKind::WindowsExe => "windowsExe",
        InstallerKind::MacosPkg => "macosPkg",
        InstallerKind::LinuxZip => "linuxZip",
    }
}

fn refusal_name(why: InstallRefusal) -> &'static str {
    match why {
        InstallRefusal::Refused => "refused",
        InstallRefusal::Mismatch => "mismatch",
        InstallRefusal::Unsaved => "unsaved",
        InstallRefusal::Failed => "failed",
        InstallRefusal::Busy => "busy",
    }
}

/// The state's name in `data-state`, for the journeys.
fn state_name(flow: &AppUpdateFlow) -> &'static str {
    match flow {
        AppUpdateFlow::Closed => "closed",
        AppUpdateFlow::Opening { .. } => "opening",
        AppUpdateFlow::Checking { .. } => "checking",
        AppUpdateFlow::Current { .. } => "current",
        AppUpdateFlow::Offer { .. } => "offer",
        AppUpdateFlow::CheckFailed { .. } => "checkFailed",
        AppUpdateFlow::Downloading { .. } => "downloading",
        AppUpdateFlow::Cancelling { .. } => "cancelling",
        AppUpdateFlow::DownloadFailed { .. } => "downloadFailed",
        AppUpdateFlow::Ready { .. } => "ready",
        AppUpdateFlow::Installing { .. } => "installing",
        AppUpdateFlow::InstallRefused { .. } => "installRefused",
        AppUpdateFlow::Saved { .. } => "saved",
        AppUpdateFlow::Quitting => "quitting",
    }
}

fn dialog(flow: &ArcRwSignal<AppUpdateFlow>, question: Memo<bool>, actions: &Actions) -> AnyView {
    // The state without its byte count: a frame of the download moves the bar only.
    let stage = {
        let flow = flow.clone();
        Memo::new(move |_| flow.with(AppUpdateFlow::without_progress))
    };
    let progress = {
        let flow = flow.clone();
        Memo::new(move |_| flow.with(AppUpdateFlow::progress))
    };
    let can_install = crate::app::web::bridge::has_install_update();
    let children: ChildrenFn = {
        let actions = actions.clone();
        Arc::new(move || {
            let actions = actions.clone();
            (move || body(&stage.get(), progress, question, &actions, can_install)).into_any()
        })
    };
    let footer: ChildrenFn = {
        let actions = actions.clone();
        Arc::new(move || {
            let actions = actions.clone();
            (move || buttons(&stage.get(), &actions, can_install)).into_any()
        })
    };
    let close = actions.clone();
    crate::ds::Modal(crate::ds::ModalProps {
        title: Some((move || move || t(keys::app_update::TITLE, &[])).into()),
        width: Some(460.into()),
        close_label: Some(Signal::derive(|| t(keys::common::CLOSE, &[]))),
        on_close: Some(Callback::new(move |()| {
            close.app_update(AppUpdateEvent::Close)
        })),
        closable: Signal::derive(move || stage.with(AppUpdateFlow::closable)),
        footer: Some(footer),
        footer_shown: Some(Signal::derive(move || {
            !matches!(
                stage.get(),
                AppUpdateFlow::Opening { .. } | AppUpdateFlow::Quitting
            )
        })),
        attrs: Attrs::from([("data-testid", "app-update-dialog")]),
        live_attrs: vec![(
            "data-state",
            Signal::derive(move || Some(state_name(&stage.get()).to_owned())),
        )],
        children: Some(children),
        ..Default::default()
    })
    .into_any()
}

fn line(testid: &'static str, text: String) -> AnyView {
    view! { <Text role=TextRole::Body attrs=Attrs::from([("data-testid", testid)])>{text}</Text> }
        .into_any()
}

fn waiting(testid: &'static str, key: Key) -> AnyView {
    view! {
        <Stack direction=crate::ds::Direction::Row gap=10 align=crate::ds::Align::Center attrs=Attrs::from([("data-testid", testid)])>
            <Spinner />
            <Text role=TextRole::Body>{move || t(key, &[])}</Text>
        </Stack>
    }
    .into_any()
}

fn failure(message: String, reason: Option<&'static str>) -> AnyView {
    let mut attrs = Attrs::from([("data-testid", "app-update-error")]);
    if let Some(reason) = reason {
        attrs.set("data-reason", reason);
    }
    view! {
        <Callout tone=CalloutTone::Warn attrs=attrs>
            <span role="alert">{message}</span>
        </Callout>
    }
    .into_any()
}

fn offer_body(running: &ReleaseVersion, offer: &AppUpdateOffer, actions: &Actions) -> AnyView {
    let available = t(
        keys::app_update::AVAILABLE,
        &[
            ("version", &offer.version.as_str()),
            ("current", &running.as_str()),
        ],
    );
    let preview = offer
        .version
        .is_prerelease()
        .then(|| line("app-update-preview", t(keys::app_update::PREVIEW, &[])));
    let notes = offer.notes.clone();
    let actions = actions.clone();
    let version = offer.version.as_str().to_owned();
    view! {
        <div data-testid="app-update-offer" data-version=version style="display: contents;">
            {line("app-update-available", available)}
            {preview}
            {line("app-update-keeps-work", t(keys::app_update::KEEPS_WORK, &[]))}
            {link(
                "app-update-notes",
                keys::app_update::NOTES,
                move || actions.app_update_notes(notes.clone()),
            )}
        </div>
    }
    .into_any()
}

/// A link under the body's text: "Read what is new", "Open the download page".
fn link(testid: &'static str, label: Key, run: impl Fn() + Send + Sync + 'static) -> AnyView {
    view! {
        <div>
            <Button
                variant=ButtonVariant::Ghost
                attrs=Attrs::from([("data-testid", testid)])
                on_click=Callback::new(move |_| run())
            >
                {move || t(label, &[])}
            </Button>
        </div>
    }
    .into_any()
}

fn page_link(actions: &Actions) -> AnyView {
    let actions = actions.clone();
    link(
        "app-update-download-page",
        keys::app_update::DOWNLOAD_PAGE,
        move || actions.app_update_download_page(),
    )
}

fn ready_line(ready: &ReadyUpdate) -> AnyView {
    let text = said(ready_text(ready.installer), &ready.version);
    view! {
        <Text
            role=TextRole::Body
            attrs=Attrs::from([
                ("data-testid", "app-update-ready"),
                ("data-installer", installer_name(ready.installer)),
            ])
        >
            {text}
        </Text>
    }
    .into_any()
}

fn progress_bar(progress: Memo<Option<(u64, Option<u64>)>>) -> AnyView {
    let percent = Signal::derive(move || match progress.get() {
        Some((done, Some(total))) if total > 0 => {
            #[expect(clippy::cast_precision_loss, reason = "bytes far below 2^52")]
            let share = done as f64 / total as f64;
            (share * 100.0).clamp(0.0, 100.0)
        }
        _ => 0.0,
    });
    let done = move || progress.get().map_or(0, |(done, _)| done).to_string();
    let total = move || {
        progress
            .get()
            .and_then(|(_, total)| total)
            .map(|total| total.to_string())
    };
    let label = t(keys::app_update::TITLE, &[]);
    view! {
        <div data-testid="app-update-progress" data-done=done data-total=total>
            <ProgressBar value=percent label=Some(label) style=crate::css! { "width": "100%" } />
        </div>
    }
    .into_any()
}

fn body(
    flow: &AppUpdateFlow,
    progress: Memo<Option<(u64, Option<u64>)>>,
    question: Memo<bool>,
    actions: &Actions,
    can_install: bool,
) -> AnyView {
    // With the shell these failures already fill the footer with two buttons; a third one
    // does not fit the dialog's width, so the download page is a link under the message.
    let page = || can_install.then(|| page_link(actions));
    match flow {
        AppUpdateFlow::Closed => ().into_any(),
        // Opening reads only this run's status; Checking waits for the internet question
        // while it is open. Only a check on its way says GitHub is asked.
        AppUpdateFlow::Checking { .. } if !question.get() => {
            waiting("app-update-checking", keys::app_update::CHECKING)
        }
        AppUpdateFlow::Opening { .. } | AppUpdateFlow::Checking { .. } => {
            waiting("app-update-waiting", keys::app_update::WAITING)
        }
        AppUpdateFlow::Current { running } => line(
            "app-update-current",
            said(keys::app_update::CURRENT, running),
        ),
        AppUpdateFlow::Offer { running, offer } => offer_body(running, offer, actions),
        AppUpdateFlow::CheckFailed { message } => failure(message.clone(), None),
        AppUpdateFlow::DownloadFailed { message, .. } => view! {
            {failure(message.clone(), None)}
            {page()}
        }
        .into_any(),
        AppUpdateFlow::Downloading { version, .. } | AppUpdateFlow::Cancelling { version, .. } => {
            view! {
                {line("app-update-downloading", said(keys::app_update::DOWNLOADING, version))}
                {progress_bar(progress)}
            }
            .into_any()
        }
        AppUpdateFlow::Ready { ready } => ready_line(ready),
        AppUpdateFlow::Installing { ready } => match ready.installer {
            InstallerKind::WindowsExe | InstallerKind::MacosPkg => {
                waiting("app-update-closing", keys::app_update::CLOSING)
            }
            InstallerKind::LinuxZip => ready_line(ready),
        },
        AppUpdateFlow::InstallRefused { ready, why } => view! {
            {ready_line(ready)}
            {failure(t(why.key(), &[]), Some(refusal_name(*why)))}
            {(*why == InstallRefusal::Failed).then(page).flatten()}
        }
        .into_any(),
        AppUpdateFlow::Saved { ready, file } => {
            let text = t(
                keys::app_update::SAVED,
                &[
                    ("version", &ready.version.as_str()),
                    ("file", &file.as_str()),
                ],
            );
            line("app-update-saved", text)
        }
        AppUpdateFlow::Quitting => waiting("app-update-closing", keys::app_update::CLOSING),
    }
}

/// One button of the footer.
fn button(
    testid: &'static str,
    variant: ButtonVariant,
    label: Key,
    disabled: bool,
    run: impl Fn() + Send + Sync + 'static,
) -> AnyView {
    view! {
        <Button
            variant=variant
            disabled=disabled
            aria_busy=disabled
            attrs=Attrs::from([("data-testid", testid)])
            on_click=Callback::new(move |_| run())
        >
            {move || t(label, &[])}
        </Button>
    }
    .into_any()
}

fn buttons(flow: &AppUpdateFlow, actions: &Actions, can_install: bool) -> AnyView {
    let send = |event: AppUpdateEvent| {
        let actions = actions.clone();
        move || actions.app_update(event.clone())
    };
    let close = |testid, label| {
        button(
            testid,
            ButtonVariant::Secondary,
            label,
            false,
            send(AppUpdateEvent::Close),
        )
    };
    let page = || {
        let actions = actions.clone();
        button(
            "app-update-download-page",
            ButtonVariant::Secondary,
            keys::app_update::DOWNLOAD_PAGE,
            false,
            move || actions.app_update_download_page(),
        )
    };
    // Without the shell a downloaded installer could not be installed or saved: the download
    // page stands in for every button that downloads (the flow ignores the press too).
    let download = |testid, label| {
        if can_install {
            button(
                testid,
                ButtonVariant::Primary,
                label,
                false,
                send(AppUpdateEvent::DownloadPressed),
            )
        } else {
            page()
        }
    };
    let install = |ready: &ReadyUpdate, busy: bool| {
        if can_install {
            button(
                "app-update-install",
                ButtonVariant::Primary,
                install_label(ready.installer),
                busy,
                send(AppUpdateEvent::InstallPressed),
            )
        } else {
            page()
        }
    };
    match flow {
        AppUpdateFlow::Closed | AppUpdateFlow::Opening { .. } | AppUpdateFlow::Quitting => {
            ().into_any()
        }
        AppUpdateFlow::Checking { .. } => close("app-update-not-now", keys::app_update::NOT_NOW),
        AppUpdateFlow::Current { .. } | AppUpdateFlow::Saved { .. } => {
            close("app-update-close", keys::app_update::CLOSE)
        }
        AppUpdateFlow::Offer { .. } => view! {
            {close("app-update-not-now", keys::app_update::NOT_NOW)}
            {download("app-update-download", keys::app_update::INSTALL)}
        }
        .into_any(),
        AppUpdateFlow::CheckFailed { .. } => view! {
            {page()}
            {close("app-update-close", keys::app_update::CLOSE)}
        }
        .into_any(),
        AppUpdateFlow::DownloadFailed { .. } if !can_install => view! {
            {page()}
            {close("app-update-close", keys::app_update::CLOSE)}
        }
        .into_any(),
        AppUpdateFlow::DownloadFailed { .. } => view! {
            {close("app-update-close", keys::app_update::CLOSE)}
            {download("app-update-download", keys::app_update::INSTALL)}
        }
        .into_any(),
        AppUpdateFlow::Downloading { job, .. } => button(
            "app-update-cancel",
            ButtonVariant::Secondary,
            keys::app_update::CANCEL,
            job.is_none(),
            send(AppUpdateEvent::CancelPressed),
        ),
        AppUpdateFlow::Cancelling { .. } => button(
            "app-update-cancel",
            ButtonVariant::Secondary,
            keys::app_update::CANCEL,
            true,
            || {},
        ),
        AppUpdateFlow::Ready { ready } => view! {
            {close("app-update-not-now", keys::app_update::NOT_NOW)}
            {install(ready, false)}
        }
        .into_any(),
        AppUpdateFlow::Installing { ready } => install(ready, true),
        // The kept file is gone or changed: installing it again cannot help, a new download
        // can (the server checks the file and downloads it anew).
        AppUpdateFlow::InstallRefused {
            why: InstallRefusal::Refused | InstallRefusal::Mismatch,
            ..
        } => view! {
            {close("app-update-not-now", keys::app_update::NOT_NOW)}
            {download("app-update-download-again", keys::app_update::DOWNLOAD_AGAIN)}
        }
        .into_any(),
        AppUpdateFlow::InstallRefused { ready, .. } => view! {
            {close("app-update-not-now", keys::app_update::NOT_NOW)}
            {install(ready, false)}
        }
        .into_any(),
    }
}
