//! Shared view for a source pane whose pinned version is not on this computer (#1024; J3).
//!
//! Used by Translate, Understand, Check, and OBS Story Draft so every screen names the
//! missing version and offers the same inline Download, progress, Cancel, and error feedback.

use leptos::prelude::*;
use tc_api::resources::PaneTarget;

use crate::app::pane_download::{PaneDl, pane_label};
use crate::app::sources::Dl;
use crate::app::web::{Actions, AppState};
use crate::attrs::Attrs;
use crate::ds::{Button, ButtonVariant, Size};
use crate::i18n::{keys, t};

/// Renders the missing-pin sentence and its inline Download / progress + Cancel / feedback
/// controls using tC4's design-system buttons.
pub fn missing_source_pane(
    s: &AppState,
    actions: &Actions,
    target: PaneTarget,
    name: String,
    version: Option<String>,
) -> AnyView {
    let label = pane_label(&name, version.as_deref());
    let heading = t(keys::source::NOT_INSTALLED_NAMED, &[("name", &label)]);
    let row = crate::css! {
        "display": "flex",
        "flex-wrap": "wrap",
        "align-items": "center",
        "gap": 8,
        "margin-top": 6,
    };
    let text_style = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "color": "var(--uw-haze)",
        "font-style": "italic",
        "margin": 0,
        "overflow-wrap": "anywhere",
    };
    let status_style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--text-secondary)",
        "margin": "4px 0 0",
        "overflow-wrap": "anywhere",
    };
    let err_style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--tc-invalid)",
        "margin": "4px 0 0",
        "overflow-wrap": "anywhere",
    };
    let pane_dl = s.pane_dl.clone();
    let src = s.src.clone();
    let fix_fetch_busy = s.fix_fetch_busy.clone();
    let project = s.project.clone();
    let actions = actions.clone();
    let controls = move || {
        let dl = pane_dl.get();
        let src_dl = src.with(|src| src.dl().clone());
        let fix_busy = fix_fetch_busy.get();
        let current = project.with(|p| p.as_ref().map(|p| p.at.clone()));
        let here_matches = |what: &crate::app::pane_download::PaneDownloadSelection| {
            current.as_ref().is_some_and(|at| what.matches(at, &target))
        };
        if dl.is_active() {
            let line = match &dl {
                PaneDl::Running {
                    repo: Some(repo), ..
                } => t(keys::sources::PROGRESS, &[("repo", repo)]),
                PaneDl::Starting { what, .. }
                | PaneDl::Running {
                    what, repo: None, ..
                } => t(keys::source::DOWNLOADING_NAMED, &[("name", &what.label)]),
                _ => String::new(),
            };
            let show_cancel = dl.cancellable_job().is_some();
            let cancel_actions = actions.clone();
            return view! {
                <div style=row.to_style()>
                    <span data-testid="pane-download-progress" style=status_style.to_style()>{line}</span>
                    {show_cancel.then(|| view! {
                        <Button
                            size=Size::Sm
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "pane-download-cancel")])
                            on_click=Callback::new(move |_| cancel_actions.cancel_pane_download())
                        >
                            {t(keys::wizard::CANCEL, &[])}
                        </Button>
                    })}
                </div>
            }
            .into_any();
        }
        if matches!(src_dl, Dl::Starting { .. } | Dl::Running { .. }) {
            let line = match &src_dl {
                Dl::Running {
                    repo: Some(repo), ..
                } => t(keys::sources::PROGRESS, &[("repo", repo)]),
                _ => t(keys::sources::DOWNLOADING, &[]),
            };
            let show_cancel = matches!(src_dl, Dl::Running { .. });
            let cancel_actions = actions.clone();
            return view! {
                <div style=row.to_style()>
                    <span data-testid="pane-download-progress" style=status_style.to_style()>{line}</span>
                    {show_cancel.then(|| view! {
                        <Button
                            size=Size::Sm
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "pane-download-cancel")])
                            on_click=Callback::new(move |_| cancel_actions.cancel_download())
                        >
                            {t(keys::wizard::CANCEL, &[])}
                        </Button>
                    })}
                </div>
            }
            .into_any();
        }
        let feedback = match &dl {
            PaneDl::Failed { what, reason } | PaneDl::Unanswered { what, reason, .. }
                if here_matches(what) =>
            {
                Some(
                    view! {
                        <p data-testid="pane-download-error" role="alert" style=err_style.to_style()>
                            {t(keys::source::DOWNLOAD_FAILED, &[("name", &what.label), ("reason", reason)])}
                        </p>
                    }
                    .into_any(),
                )
            }
            PaneDl::Cancelled { what } if here_matches(what) => Some(
                view! {
                    <p data-testid="pane-download-cancelled" style=status_style.to_style()>
                        {t(keys::source::DOWNLOAD_CANCELLED, &[("name", &what.label)])}
                    </p>
                }
                .into_any(),
            ),
            _ => None,
        };
        let dl_actions = actions.clone();
        let target_for_click = target.clone();
        let label_for_click = label.clone();
        let button = (!fix_busy).then(|| {
            view! {
                <Button
                    size=Size::Sm
                    variant=ButtonVariant::Secondary
                    attrs=Attrs::from([("data-testid", "pane-download-go")])
                    on_click=Callback::new(move |_| {
                        dl_actions.download_pane(target_for_click.clone(), label_for_click.clone());
                    })
                >
                    {t(keys::sync_result::DOWNLOAD, &[])}
                </Button>
            }
        });
        view! {
            <div style="display: flex; flex-direction: column; gap: 4px;">
                {button.map(|btn| view! { <div style=row.to_style()>{btn}</div> })}
                {feedback}
            </div>
        }
        .into_any()
    };
    view! {
        <div data-testid="missing-source-pane" style="min-width: 0;">
            <p data-testid="missing-source-name" style=text_style.to_style()>{heading}</p>
            {controls}
        </div>
    }
    .into_any()
}
