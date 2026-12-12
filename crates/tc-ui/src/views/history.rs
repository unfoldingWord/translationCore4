//! History with *Restore this version* for the record a screen shows (owner ruling H5): outside
//! verse text a teammate's newer version wins with no question, and the person's own stays here.
//! The Check screen places it under a check's marks, the aligner under a verse's reference.

use leptos::prelude::*;
use tc_api::ShownToken;
use tc_api::conflicts::Versions;
use tc_api::ids::{ChangeRef, Scope};

use crate::app::web::use_runtime;
use crate::attrs::Attrs;
use crate::ds::{Action, Size, Tone, Weight};
use crate::i18n::{keys, t};
use crate::views::review::history_section;

/// What a screen gives its History: the record's token as shown (none hides History, as for a
/// record in conflict, which has its review instead), whether it is open, and what Restore does.
#[derive(Clone)]
pub struct RecordHistory {
    pub test_id: &'static str,
    pub at: Scope,
    pub shown: Signal<Option<ShownToken>>,
    pub open: ArcRwSignal<bool>,
    pub busy: Signal<bool>,
    /// The last Restore was not saved.
    pub failed: Signal<bool>,
    /// "History of {ref}"'s place.
    pub reference: Signal<String>,
    pub restore: Callback<ChangeRef>,
}

/// The History toggle and body as separate views, so a screen can place the toggle inside an
/// action bar while keeping the list below it inside the same `data-testid` container.
pub struct HistoryParts {
    pub test_id: &'static str,
    pub toggle: AnyView,
    pub body: AnyView,
}

impl HistoryParts {
    /// Wraps the bar produced by `top` (receiving `self.toggle`) and `self.body` in the
    /// standard History container with its `data-testid` and 8 px vertical gap.
    #[must_use]
    pub fn into_stack(self, top: impl FnOnce(AnyView) -> AnyView) -> AnyView {
        view! {
            <div data-testid=self.test_id style="display: flex; flex-direction: column; gap: 8px;">
                {top(self.toggle)}
                {self.body}
            </div>
        }
        .into_any()
    }
}

/// Builds the History toggle (with an optional leading icon) and its expandable version list.
#[must_use]
pub fn history_parts(h: RecordHistory, icon: Option<fn() -> AnyView>) -> HistoryParts {
    let RecordHistory {
        test_id,
        at,
        shown,
        open,
        busy,
        failed,
        reference,
        restore,
    } = h;
    let toggle_open = {
        let open = open.clone();
        Callback::new(move |_| open.update(|o| *o = !*o))
    };
    let toggle = {
        let open = open.clone();
        let present = Memo::new(move |_| shown.get().is_some());
        let style = if icon.is_some() {
            crate::css! { "padding": "6px 8px", "color": "var(--text-secondary)" }
        } else {
            crate::css! { "align-self": "flex-start", "padding": 0, "height": "auto" }
        };
        move || {
            present.get().then(|| {
                let open_label = open.clone();
                let open_aria = open.clone();
                let label = move || {
                    if open_label.get() {
                        t(keys::review::HISTORY_HIDE, &[])
                    } else {
                        t(keys::review::HISTORY, &[])
                    }
                };
                let expanded = Signal::derive(move || {
                    Some(if open_aria.get() { "true" } else { "false" }.to_owned())
                });
                view! {
                    <Action
                        weight=Weight::Text
                        tone=Tone::Accent
                        size=Size::Sm
                        on_click=toggle_open
                        style=style.clone()
                        attrs=Attrs::from([("data-testid", "history-toggle")])
                        live_attrs=vec![("aria-expanded", expanded)]
                    >
                        {icon.map(|make| make())}
                        {label}
                    </Action>
                }
            })
        }
    };
    let body = move || {
        let shown = shown.get()?;
        let list = open
            .get()
            .then(|| {
                let read = use_runtime()?.cache().read(Versions {
                    at: at.clone(),
                    shown,
                });
                // A record with its own History is a comment, a check or an alignment: none holds
                // the project's text.
                Some(history_section(
                    read,
                    reference.get(),
                    restore,
                    busy,
                    super::review::RecordText::Other,
                ))
            })
            .flatten();
        Some(view! {
            <>
                {move || failed.get().then(|| view! {
                    <p data-testid="history-not-restored" role="alert" style="margin: 0; font-size: var(--fs-meta); color: var(--tc-invalid);">
                        {t(keys::review::RESTORE_NOT_SAVED, &[])}
                    </p>
                })}
                {list}
            </>
        })
    };
    HistoryParts {
        test_id,
        toggle: view! { {toggle} }.into_any(),
        body: view! { {body} }.into_any(),
    }
}

/// The History toggle and, while it is open, every version of the record, newest first.
pub fn record_history(h: RecordHistory) -> AnyView {
    let present = {
        let shown = h.shown;
        Memo::new(move |_| shown.get().is_some())
    };
    let history = move || {
        present.get().then(|| {
            let parts = history_parts(h.clone(), None);
            view! {
                <div data-testid=parts.test_id style="display: flex; flex-direction: column; gap: 8px; margin: 14px 0;">
                    {parts.toggle}
                    {parts.body}
                </div>
            }
        })
    };
    view! { {history} }.into_any()
}
