//! Browser glue for downloading one missing pinned source pane (#1024; J3).
//!
//! State transitions live in [`crate::app::pane_download::PaneDl`]. This executes the API
//! calls, follows job progress, broadcasts `Aspect::Pins` and refreshes Home and Check on
//! completion so every screen shows the newly installed text without reopening the project.

use leptos::prelude::*;
use tc_api::event::{Aspect, ChangeParts, ChangeScope};
use tc_api::jobs::{Cancel, Phase};
use tc_api::resources::{FetchPane, PaneTarget};
use wasm_bindgen_futures::spawn_local;

use super::app_ctx::{Actions, NetEnd};
use super::js;
use super::sources::said;
use crate::app::internet::Pending;
use crate::app::jobs::JobEnd;
use crate::app::pane_download::{PaneDl, PaneDownloadSelection};
use crate::app::sources::SourcesForm;

impl Actions {
    /// Start downloading the pinned version of one missing source pane.
    /// Does nothing while this download or Get source texts' download is active.
    pub fn download_pane(&self, target: PaneTarget, label: String) {
        let Some(at) = self.project_scope() else {
            return;
        };
        let s = self.s();
        let other =
            s.src.with_untracked(SourcesForm::downloading) || s.fix_fetch_busy.get_untracked();
        let what = PaneDownloadSelection { at, target, label };
        let pressed = s
            .pane_dl
            .try_update(|dl| dl.press(what, js::random_request_id(), other))
            .flatten();
        if pressed.is_some() {
            self.internet_task(Pending::PaneDownload);
        }
    }

    /// Not now at the internet question: nothing was sent.
    pub(super) fn download_pane_dropped(&self) {
        self.s().pane_dl.try_update(PaneDl::not_sent);
    }

    /// Send the waiting `FetchPane` request and follow its job to completion.
    pub(super) fn download_pane_now(&self) {
        let Some((request, what)) = self.s().pane_dl.with_untracked(PaneDl::starting) else {
            return;
        };
        let this = self.clone();
        spawn_local(async move {
            let start = FetchPane {
                request,
                at: what.at.clone(),
                target: what.target.clone(),
            };
            let job = match this.run_net(Pending::PaneDownload, &start).await {
                NetEnd::Ok(job) => job,
                NetEnd::Asked => {
                    let next = js::random_request_id();
                    this.s()
                        .pane_dl
                        .try_update(|dl| dl.asked_again(request, next));
                    return;
                }
                NetEnd::Dropped => {
                    this.download_pane_dropped();
                    return;
                }
                NetEnd::Failed(error) => {
                    let reason = said(&error);
                    this.s()
                        .pane_dl
                        .try_update(|dl| dl.refused(request, reason));
                    return;
                }
                NetEnd::Transport(error) => {
                    let reason = error.to_string();
                    this.s()
                        .pane_dl
                        .try_update(|dl| dl.unanswered(request, reason));
                    return;
                }
            };
            this.s().pane_dl.try_update(|dl| dl.started(request, job));
            let ended = this
                .follow::<FetchPane>(
                    job,
                    |progress| {
                        if let Phase::Install { repo } = &progress.phase
                            && this.s().pane_dl.with_untracked(|dl| {
                                dl.needs_progress(job, repo, progress.done, progress.total)
                            })
                        {
                            this.s().pane_dl.try_update(|dl| {
                                dl.progress(job, repo.clone(), progress.done, progress.total);
                            });
                        }
                    },
                    || true,
                )
                .await;
            match ended {
                JobEnd::Done(()) => {
                    this.s().pane_dl.try_update(|dl| dl.finished(job));
                    this.runtime().cache().refresh(&tc_api::home::List {});
                    if let Some(now) = this.project_scope() {
                        let installed = ChangeScope::Parts(ChangeParts {
                            aspects: vec![Aspect::Pins],
                            ..ChangeParts::default()
                        });
                        this.runtime().cache().changed(&now, &installed);
                        this.refresh_item();
                        this.read_packages(now).await;
                    }
                }
                JobEnd::Cancelled | JobEnd::Lost | JobEnd::Left => {
                    this.s().pane_dl.try_update(|dl| dl.cancelled(job));
                }
                JobEnd::Failed(error) => {
                    let retry = js::random_request_id();
                    this.s()
                        .pane_dl
                        .try_update(|dl| dl.needs_internet_again(job, retry));
                    if let Some(error) = this.net_refusal(Pending::PaneDownload, error) {
                        let reason = said(&error);
                        this.s().pane_dl.try_update(|dl| dl.refused(retry, reason));
                    }
                }
            }
        });
    }

    /// Cancel the active inline pane download.
    pub fn cancel_pane_download(&self) {
        let Some(job) = self
            .s()
            .pane_dl
            .try_update(PaneDl::cancel_pressed)
            .flatten()
        else {
            return;
        };
        let this = self.clone();
        spawn_local(async move {
            let cancel = Cancel {
                request: js::random_request_id(),
                job,
            };
            if this.runtime().api().call(&cancel).await.is_err() {
                this.s().pane_dl.try_update(|dl| dl.cancel_not_sent(job));
            }
        });
    }
}
