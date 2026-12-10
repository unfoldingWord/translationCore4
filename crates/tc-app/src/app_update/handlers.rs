//! The app update's endpoints (J31).

use tc_api::ApiError;
use tc_api::account::WebUrl;
use tc_api::app_update::{
    AppUpdateOffer, AppUpdateStatus, AppUpdateView, CheckUpdate, DownloadUpdate, UpdateStatusQuery,
};
use tc_api::ids::JobId;
use tc_api::jobs::{JobKind, Phase};
use tc_api::refusal::AppUpdateRefusal;

use super::asset::select_asset;
use super::job::{Download, EndGuard, run};
use super::offer::offer;
use super::slot::{SlotAnswer, SlotEvent, step};
use super::{Call, OWNER, REPO, api_error, refused, running};
use crate::app::{App, lock};
use crate::dispatch::Handle;
use crate::jobs::JobSpec;

impl Handle<UpdateStatusQuery> for App {
    /// Reads the slot only: it never touches the network, so it answers with the internet off.
    async fn handle(&self, _req: UpdateStatusQuery) -> Result<AppUpdateStatus, ApiError> {
        Ok(lock(&self.inner.updates.slot).status())
    }
}

impl Handle<CheckUpdate> for App {
    async fn handle(&self, _req: CheckUpdate) -> Result<AppUpdateView, ApiError> {
        let updates = &self.inner.updates;
        let running = running(&self.inner.config.build.version)?;
        let client = updates.client()?;
        let releases = client
            .releases(OWNER, REPO)
            .await
            .map_err(|e| api_error(e, Call::Listing))?;
        let Some((version, release)) = offer(&running, &releases) else {
            return Ok(AppUpdateView {
                running,
                offer: None,
            });
        };
        let chosen = select_asset(release, &version, updates.platform).map_err(refused)?;
        let page = client.release_page(OWNER, REPO, &release.tag);
        let notes = WebUrl::parse(page.as_str()).map_err(|_| refused(AppUpdateRefusal::Server))?;
        Ok(AppUpdateView {
            running,
            offer: Some(AppUpdateOffer {
                version,
                notes,
                installer: chosen.installer,
                file_name: chosen.asset.name.clone(),
                size: chosen.asset.size,
            }),
        })
    }
}

impl Handle<DownloadUpdate> for App {
    async fn handle(&self, req: DownloadUpdate) -> Result<JobId, ApiError> {
        let updates = &self.inner.updates;
        let running = running(&self.inner.config.build.version)?;
        let client = updates.client()?.clone();
        let spec = || JobSpec::new(JobKind::AppUpdate, Phase::AppUpdate);
        // The ask, the job's start and `Started` happen under one hold of the lock, so the
        // job's end, which takes the same lock, always comes after `Started`. Starting a job
        // only registers and spawns it: nothing here awaits.
        let mut slot = lock(&updates.slot);
        let (asked, answer) = step(
            &slot,
            SlotEvent::Asked {
                version: req.version.clone(),
            },
        );
        *slot = asked;
        let Some(answer) = answer else {
            // `step` answers every `Asked` (the slot's table test holds each row); were it not
            // to, this request is a bug, reported.
            drop(slot);
            return Err(self.internal("the update slot gave no answer", Default::default()));
        };
        match answer {
            SlotAnswer::Follow(job) => Ok(job),
            SlotAnswer::Start { attempt, kept } => {
                let download = Download {
                    client,
                    running,
                    version: req.version.clone(),
                    platform: updates.platform,
                    folder: updates.folder.clone(),
                    kept,
                };
                let guard = EndGuard::new(self.clone(), attempt);
                let job = self
                    .jobs()
                    .start_typed::<DownloadUpdate, _, _>(spec(), move |ctx| {
                        run(download, ctx, guard)
                    });
                let (started, _) = step(
                    &slot,
                    SlotEvent::Started {
                        version: req.version,
                        job,
                        attempt,
                    },
                );
                *slot = started;
                Ok(job)
            }
        }
    }
}
