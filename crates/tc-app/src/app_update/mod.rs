//! "Check for a new version" of the app itself (J31): the version rule ([`offer`]), the
//! installer this computer takes ([`asset`]), the one download at a time ([`slot`]), the
//! endpoints ([`handlers`]) and the download job ([`job`]).
//!
//! The releases are GitHub's, read through `tc_door43::github::GithubClient`, the client for
//! the app's own releases, behind the app's internet switch. A downloaded installer is checked
//! against the size and SHA-256 GitHub lists before it is kept in `<app-data>/updates/`,
//! which each new download empties first; the app's start removes only the part files of a
//! download cut short there. The app never runs an installer: the shell does, on the person's
//! press.

mod asset;
mod handlers;
mod job;
mod offer;
mod slot;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tc_api::ApiError;
use tc_api::app_update::{ReleaseVersion, UPDATES_FOLDER};
use tc_api::endpoint::NetKind;
use tc_api::refusal::{AppUpdateRefusal, Refusal};
use tc_door43::github::{GithubBases, GithubClient, GithubError};
use tc_door43::{InternetSwitch, system_proxy_finder};

use crate::config::HostOs;

/// The repository whose releases are the app's.
const OWNER: &str = "unfoldingWord";
const REPO: &str = "translationCore4";

/// What the app keeps for its own update.
pub(crate) struct AppUpdates {
    /// `Err` holds why the client could not be made (a test base that is not loopback http).
    client: Result<GithubClient, String>,
    /// `<app-data>/updates`.
    folder: PathBuf,
    /// `None`: releases ship no installer for this computer.
    platform: Option<asset::Platform>,
    slot: Mutex<slot::SlotState>,
}

impl AppUpdates {
    pub(crate) fn new(
        bases: GithubBases,
        internet: InternetSwitch,
        app_data: &Path,
        os: HostOs,
    ) -> Self {
        let finder = if bases.is_loopback() {
            None
        } else {
            system_proxy_finder()
        };
        let folder = app_data.join(UPDATES_FOLDER);
        job::remove_part_files(&folder);
        Self {
            client: GithubClient::new(bases, internet, finder).map_err(|e| e.to_string()),
            folder,
            platform: asset::platform(os, asset::Arch::of_build()),
            slot: Mutex::new(slot::SlotState::default()),
        }
    }

    /// The production bases always make a client; only a test base that is not loopback
    /// http or https fails, and is answered as a server GitHub's client cannot use.
    fn client(&self) -> Result<&GithubClient, ApiError> {
        self.client
            .as_ref()
            .map_err(|_| refused(AppUpdateRefusal::Server))
    }
}

fn refused(refusal: AppUpdateRefusal) -> ApiError {
    ApiError::Refused(Refusal::AppUpdate(refusal))
}

/// The running build's version: `VersionUnknown` when it is not a release version, so
/// nothing can be compared.
fn running(version: &str) -> Result<ReleaseVersion, ApiError> {
    ReleaseVersion::parse(version).map_err(|_| refused(AppUpdateRefusal::VersionUnknown))
}

/// Which call a GitHub error came from: a listing too large is GitHub's fault; an asset too
/// large is not the installer the listing named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    Listing,
    Download,
}

/// The answer a GitHub error gives (spec §7.5). A cancel is the job's to end, so it is mapped
/// by the job before this; a call without a watch is never cancelled.
fn api_error(error: GithubError, call: Call) -> ApiError {
    let refusal = match error {
        GithubError::Offline => return ApiError::NeedsInternet(NetKind::AppUpdate),
        GithubError::Unreachable { .. } => AppUpdateRefusal::Unreachable,
        GithubError::RateLimited => AppUpdateRefusal::RateLimited,
        GithubError::Status { .. } | GithubError::Unreadable { .. } | GithubError::Setup { .. } => {
            AppUpdateRefusal::Server
        }
        GithubError::TooLarge { .. } => match call {
            Call::Listing => AppUpdateRefusal::Server,
            Call::Download => AppUpdateRefusal::Mismatch,
        },
        GithubError::Mismatch => AppUpdateRefusal::Mismatch,
        GithubError::Cancelled | GithubError::Interrupted { .. } => AppUpdateRefusal::Interrupted,
        GithubError::Disk { reason } => AppUpdateRefusal::Disk { reason },
    };
    refused(refusal)
}
