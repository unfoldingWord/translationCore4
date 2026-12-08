//! The app update's glue (J31): carries out what `crate::app::app_update::step` decides and
//! feeds back what came of it. It holds no decision of its own.
//!
//! The check and the download go through the internet question (`Pending::AppUpdateCheck`,
//! `Pending::AppUpdateDownload`), and through `run_net` (the check through `net_end`, once it
//! knows the dialog still waits for it), so a `NeedsInternet` answer asks once more and then
//! drops (AD25). A job that ends refused goes through `net_refusal`, the one place
//! a `NeedsInternet` becomes the question (INV-NET-REFUSALS-HANDLED-ONCE).

use leptos::prelude::*;
use tc_api::account::WebUrl;
use tc_api::app_update::{
    CheckUpdate, DOWNLOAD_PAGE, DownloadUpdate, ReadyUpdate, ReleaseVersion, UpdateStatusQuery,
};
use tc_api::ids::JobId;
use tc_api::jobs::Cancel;
use wasm_bindgen_futures::spawn_local;

use super::app_ctx::Actions;
use super::sources::{said, said_call};
use super::{bridge, js};
use crate::app::app_update::{AppUpdateEvent, AppUpdateFlow, CheckId, Effect, ShellCaps, step};
use crate::app::internet::{LinkKind, Pending};
use crate::app::jobs::JobEnd;
use crate::app::latest::Latest;
use crate::app::net::NetEnd;
use crate::i18n::{keys, t};

thread_local! {
    static CHECKS: Latest = const { Latest::new() };
}

/// A number no check of this page has had.
fn next_check() -> CheckId {
    CHECKS.with(|checks| CheckId::new(checks.begin()))
}

impl Actions {
    /// The account menu's "Check for a new version of translationCore": the menu cannot be
    /// reached behind a dialog.
    pub fn open_app_update(&self) {
        self.app_update(AppUpdateEvent::Open {
            other_modal_open: false,
            check: next_check(),
        });
    }

    /// One event of the app update: the next state, then its effects.
    pub fn app_update(&self, event: AppUpdateEvent) {
        let shell = ShellCaps {
            can_install: bridge::has_install_update(),
        };
        let effects = self
            .s()
            .app_update
            .try_update(|flow| {
                let (next, effects) = step(flow, event, shell);
                *flow = next;
                effects
            })
            .unwrap_or_default();
        for effect in effects {
            self.app_update_effect(effect);
        }
    }

    fn app_update_effect(&self, effect: Effect) {
        match effect {
            Effect::ReadStatus => {
                let this = self.clone();
                spawn_local(async move {
                    let event = match this.runtime().api().call(&UpdateStatusQuery {}).await {
                        Ok(status) => AppUpdateEvent::Status(status),
                        Err(error) => AppUpdateEvent::StatusFailed(said_call(&error)),
                    };
                    this.app_update(event);
                });
            }
            Effect::AskThenCheck(check) => self.internet_task(Pending::AppUpdateCheck(check)),
            Effect::AskThenDownload(version) => {
                self.internet_task(Pending::AppUpdateDownload(version));
            }
            Effect::Follow(job) => self.follow_app_update(job),
            Effect::CancelJob(job) => {
                let this = self.clone();
                spawn_local(async move {
                    let cancel = Cancel {
                        request: js::random_request_id(),
                        job,
                    };
                    if this.runtime().api().call(&cancel).await.is_err() {
                        this.app_update(AppUpdateEvent::CancelNotSent { job });
                    }
                });
            }
            Effect::Install(ready) => self.install_app_update(ready),
        }
    }

    /// The question's yes, or the switch was on: `app/checkUpdate` of the check `check`, whose
    /// answer goes back with its number. A check the dialog no longer waits for (closed, or
    /// replaced by a newer one) is dropped: it sends nothing, and its refusal does not ask the
    /// question again.
    pub(super) fn app_update_check_now(&self, check: CheckId) {
        if !self.awaits_check(check) {
            return;
        }
        let this = self.clone();
        spawn_local(async move {
            let reply = this.runtime().api().call(&CheckUpdate {}).await;
            if !this.awaits_check(check) {
                return;
            }
            let refused = |message| AppUpdateEvent::CheckRefused { check, message };
            let event = match this.net_end(Pending::AppUpdateCheck(check), reply) {
                NetEnd::Ok(view) => AppUpdateEvent::Checked { check, view },
                // The question took over again; its answer resumes or drops the step.
                NetEnd::Asked => return,
                NetEnd::Failed(error) => refused(said(&error)),
                NetEnd::Transport(error) => refused(error.to_string()),
                NetEnd::Dropped => refused(t(keys::app_update::error::UNREACHABLE, &[])),
            };
            this.app_update(event);
        });
    }

    fn awaits_check(&self, check: CheckId) -> bool {
        self.s()
            .app_update
            .with_untracked(|flow| flow.awaits_check(check))
    }

    /// The question's yes, or the switch was on: `app/downloadUpdate` of the offered version,
    /// a new request each time, so a retry starts a new download.
    pub(super) fn app_update_download_now(&self, version: ReleaseVersion) {
        let this = self.clone();
        spawn_local(async move {
            let request = DownloadUpdate {
                request: js::random_request_id(),
                version: version.clone(),
            };
            let pending = Pending::AppUpdateDownload(version);
            let event = match this.run_net(pending, &request).await {
                NetEnd::Ok(job) => AppUpdateEvent::DownloadStarted(job),
                NetEnd::Asked => return,
                NetEnd::Failed(error) => AppUpdateEvent::DownloadRefused(said(&error)),
                NetEnd::Transport(error) => AppUpdateEvent::DownloadRefused(error.to_string()),
                NetEnd::Dropped => {
                    AppUpdateEvent::DownloadRefused(t(keys::app_update::error::INTERRUPTED, &[]))
                }
            };
            this.app_update(event);
        });
    }

    /// Follows the download until it ends, as long as the dialog follows this job.
    fn follow_app_update(&self, job: JobId) {
        let this = self.clone();
        spawn_local(async move {
            let wanted = {
                let flow = this.s().app_update.clone();
                move || flow.with_untracked(AppUpdateFlow::followed_job) == Some(job)
            };
            let report = |progress: &tc_api::jobs::Progress| {
                this.app_update(AppUpdateEvent::Progress {
                    job,
                    done: progress.done,
                    total: progress.total,
                });
            };
            let end = this.follow::<DownloadUpdate>(job, report, wanted).await;
            let event = match end {
                JobEnd::Done(ready) => AppUpdateEvent::JobReady { job, ready },
                JobEnd::Failed(error) => {
                    // Only a download the dialog still shows asks the question again; a job
                    // that ends while its cancel is on its way just closes the dialog.
                    let version = this.s().app_update.with_untracked(|flow| match flow {
                        AppUpdateFlow::Downloading {
                            version,
                            job: Some(followed),
                            ..
                        } if *followed == job => Some(version.clone()),
                        _ => None,
                    });
                    let refused = match version {
                        Some(version) => {
                            this.net_refusal(Pending::AppUpdateDownload(version), error)
                        }
                        None => Some(error),
                    };
                    match refused {
                        // The question took over (or dropped the step, which closed the
                        // dialog): the dialog waits for a new download.
                        None => AppUpdateEvent::JobNeedsInternet { job },
                        Some(error) => AppUpdateEvent::JobFailed {
                            job,
                            message: said(&error),
                        },
                    }
                }
                JobEnd::Cancelled => AppUpdateEvent::JobCancelled { job },
                // A new server run: its download and its file are gone.
                JobEnd::Lost => AppUpdateEvent::JobFailed {
                    job,
                    message: t(keys::app_update::error::INTERRUPTED, &[]),
                },
                JobEnd::Left => return,
            };
            this.app_update(event);
        });
    }

    fn install_app_update(&self, ready: ReadyUpdate) {
        let this = self.clone();
        spawn_local(async move {
            let answer = bridge::install_update(&ready).await;
            this.app_update(AppUpdateEvent::InstallAnswered(answer));
        });
    }

    /// "Read what is new": the release's page in the system browser.
    pub fn app_update_notes(&self, notes: WebUrl) {
        self.open_door43_page(LinkKind::Help, notes);
    }

    /// "Open the download page".
    pub fn app_update_download_page(&self) {
        if let Ok(url) = WebUrl::parse(DOWNLOAD_PAGE) {
            self.open_door43_page(LinkKind::Help, url);
        }
    }

    /// The macOS app menu's "Check for Updates…" opens the same dialog, never over another one.
    pub(super) fn listen_for_app_menu_updates(&self) {
        let this = self.clone();
        bridge::on_check_for_updates(move || {
            this.app_update(AppUpdateEvent::Open {
                other_modal_open: crate::ds::modal_open(),
                check: next_check(),
            });
        });
    }
}
