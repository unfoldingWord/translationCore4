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
use crate::ds::{Button, ButtonVariant, Progress, Size, Tone};
use crate::i18n::{keys, t};

#[derive(Clone, PartialEq, Eq)]
enum PaneFeedback {
    Failed { label: String, reason: String },
    Cancelled { label: String },
}

#[derive(Clone, PartialEq, Eq)]
enum PaneControlsView {
    PaneActive {
        line: String,
        can_cancel: bool,
    },
    PackageActive {
        line: String,
        can_cancel: bool,
    },
    Idle {
        show_download: bool,
        feedback: Option<PaneFeedback>,
    },
}

/// Renders progress, Cancel, and the design-system progress bar for the active inline pane
/// download, reading `received`/`size` only in the bar's own signal so Cancel stays mounted.
fn pane_active_view(
    pane_dl: ArcRwSignal<PaneDl>,
    actions: Actions,
    row_style: String,
    status_style: String,
    line: String,
    can_cancel: bool,
) -> AnyView {
    let percent = Signal::derive(move || pane_dl.with(PaneDl::percent));
    let bar_label = line.clone();
    view! {
        <div style="display: flex; flex-direction: column; gap: 6px; margin-top: 6px;">
            <div style=row_style>
                <span data-testid="pane-download-progress" style=status_style>{line}</span>
                {can_cancel.then(|| view! {
                    <Button
                        size=Size::Sm
                        variant=ButtonVariant::Secondary
                        attrs=Attrs::from([("data-testid", "pane-download-cancel")])
                        on_click=Callback::new(move |_| actions.cancel_pane_download())
                    >
                        {t(keys::wizard::CANCEL, &[])}
                    </Button>
                })}
            </div>
            <Progress
                value=percent
                tone=Tone::Valid
                height=5.0
                label=bar_label
                style=crate::css! { "width": "100%", "max-width": 260 }
                attrs=Attrs::from([("data-testid", "pane-download-bar")])
            />
        </div>
    }
    .into_any()
}

fn pane_active_label(dl: &PaneDl) -> String {
    match dl {
        PaneDl::Running {
            repo: Some(repo), ..
        } => t(keys::sources::PROGRESS, &[("repo", repo)]),
        PaneDl::Starting { what, .. }
        | PaneDl::Running {
            what, repo: None, ..
        } => t(keys::source::DOWNLOADING_NAMED, &[("name", &what.label)]),
        _ => String::new(),
    }
}

/// Shows progress, Cancel, and the progress bar for an active inline pane download even when
/// the person switches to an installed source tab.
pub fn active_pane_download(s: &AppState, actions: &Actions) -> AnyView {
    let state = {
        let pane_dl = s.pane_dl.clone();
        // Project away byte counts (`received`/`size`) so streaming progress never remounts Cancel.
        Memo::new(move |_| {
            pane_dl.with(|dl| {
                dl.is_active()
                    .then(|| (pane_active_label(dl), dl.cancellable_job().is_some()))
            })
        })
    };
    let row_style = crate::css! {
        "display": "flex",
        "flex-wrap": "wrap",
        "align-items": "center",
        "gap": 8,
    }
    .to_style();
    let status_style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--text-secondary)",
        "margin": "4px 0 0",
        "overflow-wrap": "anywhere",
    }
    .to_style();
    let pane_dl = s.pane_dl.clone();
    let actions = actions.clone();
    (move || {
        state.get().map(|(line, can_cancel)| {
            pane_active_view(
                pane_dl.clone(),
                actions.clone(),
                row_style.clone(),
                status_style.clone(),
                line,
                can_cancel,
            )
        })
    })
    .into_any()
}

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
    let view_state = {
        let (pane_dl, src, fix_fetch_busy, project, target) = (
            s.pane_dl.clone(),
            s.src.clone(),
            s.fix_fetch_busy.clone(),
            s.project.clone(),
            target.clone(),
        );
        // Project away byte counts (`received`/`size`) so streaming progress updates never
        // unmount or recreate the Cancel button while the person clicks it.
        Memo::new(move |_| {
            let dl = pane_dl.get();
            if dl.is_active() {
                return PaneControlsView::PaneActive {
                    line: pane_active_label(&dl),
                    can_cancel: dl.cancellable_job().is_some(),
                };
            }
            let src_dl = src.with(|src| src.dl().clone());
            if matches!(src_dl, Dl::Starting { .. } | Dl::Running { .. }) {
                let line = match &src_dl {
                    Dl::Running {
                        repo: Some(repo), ..
                    } => t(keys::sources::PROGRESS, &[("repo", repo)]),
                    _ => t(keys::sources::DOWNLOADING, &[]),
                };
                return PaneControlsView::PackageActive {
                    line,
                    can_cancel: matches!(src_dl, Dl::Running { .. }),
                };
            }
            let current = project.with(|p| p.as_ref().map(|p| p.at.clone()));
            let here_matches = |what: &crate::app::pane_download::PaneDownloadSelection| {
                current.as_ref().is_some_and(|at| what.matches(at, &target))
            };
            let feedback = match &dl {
                PaneDl::Failed { what, reason } | PaneDl::Unanswered { what, reason, .. }
                    if here_matches(what) =>
                {
                    Some(PaneFeedback::Failed {
                        label: what.label.clone(),
                        reason: reason.clone(),
                    })
                }
                PaneDl::Cancelled { what } if here_matches(what) => Some(PaneFeedback::Cancelled {
                    label: what.label.clone(),
                }),
                _ => None,
            };
            PaneControlsView::Idle {
                show_download: !fix_fetch_busy.get(),
                feedback,
            }
        })
    };
    let row_flat = row
        .clone()
        .merge(&crate::css! { "margin-top": 0 })
        .to_style();
    let pane_dl_for_bar = s.pane_dl.clone();
    let actions = actions.clone();
    let controls = move || match view_state.get() {
        PaneControlsView::PaneActive { line, can_cancel } => pane_active_view(
            pane_dl_for_bar.clone(),
            actions.clone(),
            row_flat.clone(),
            status_style.to_style(),
            line,
            can_cancel,
        ),
        PaneControlsView::PackageActive { line, can_cancel } => {
            let cancel_actions = actions.clone();
            view! {
                <div style=row.to_style()>
                    <span data-testid="pane-download-progress" style=status_style.to_style()>{line}</span>
                    {can_cancel.then(|| view! {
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
            .into_any()
        }
        PaneControlsView::Idle {
            show_download,
            feedback,
        } => {
            let feedback = feedback.map(|fb| match fb {
                PaneFeedback::Failed { label, reason } => view! {
                    <p data-testid="pane-download-error" role="alert" style=err_style.to_style()>
                        {t(keys::source::DOWNLOAD_FAILED, &[("name", &label), ("reason", &reason)])}
                    </p>
                }
                .into_any(),
                PaneFeedback::Cancelled { label } => view! {
                    <p data-testid="pane-download-cancelled" style=status_style.to_style()>
                        {t(keys::source::DOWNLOAD_CANCELLED, &[("name", &label)])}
                    </p>
                }
                .into_any(),
            });
            let dl_actions = actions.clone();
            let target_for_click = target.clone();
            let label_for_click = label.clone();
            let button = show_download.then(|| {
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
        }
    };
    view! {
        <div data-testid="missing-source-pane" style="min-width: 0;">
            <p data-testid="missing-source-name" style=text_style.to_style()>{heading}</p>
            {controls}
        </div>
    }
    .into_any()
}
