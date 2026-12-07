//! The app update (J31): "Check for a new version of translationCore" as a value with
//! transitions, pure so a host test holds every row. The glue (`web/app_update.rs`) carries out
//! the effects and feeds back the answers; the dialog (`views/modals/app_update.rs`) draws the
//! state.
//!
//! Nothing here runs by itself. The dialog opens on the person's press (the account menu's row,
//! or the macOS app menu), reads what this run already holds with no network, and only then
//! asks the internet question; "Not now" closes everything with nothing sent. A download that
//! finished waits at Ready on every platform: only the press of "Close and install" (Windows,
//! macOS) or "Save to Downloads" (Linux) hands it to the shell (INV-UI-APP-UPDATE-FLOW).
//!
//! A check is followed by its number: the dialog can close while a check waits and open again,
//! which starts another, and only the answer of the check the dialog shows counts. A late answer
//! of an earlier check changes nothing, as a late event of another job changes nothing.
//!
//! A download is followed by its version and job only: `app/updateStatus` names no offer, so a
//! dialog opened again on a running download cannot draw one. The job is an `Option` because the
//! bar shows before `app/downloadUpdate` answers its id. An event of another job (a late frame of
//! a download that was replaced) changes nothing.

use tc_api::app_update::{
    AppUpdateOffer, AppUpdateStatus, AppUpdateView, InstallerKind, ReadyUpdate, ReleaseVersion,
};
use tc_api::ids::JobId;

use crate::app::latest::Attempt;
use crate::i18n::{Key, keys};

/// One check of GitHub, a new [`Attempt`] the glue begins at each opening of the dialog: only
/// the answer of the check the dialog shows counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckId(Attempt);

impl CheckId {
    pub const fn new(attempt: Attempt) -> Self {
        Self(attempt)
    }
}

/// Where the dialog is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AppUpdateFlow {
    #[default]
    Closed,
    /// `app/updateStatus` is on its way; `check` is the number a check started from here has.
    Opening { check: CheckId },
    /// `app/checkUpdate` is on its way, or waits for the internet question. The dialog can
    /// close meanwhile: a check only reads, and its late answer finds the dialog closed, or
    /// open on a newer check, whose number it does not have.
    Checking { check: CheckId },
    /// The running build is the newest it may be offered.
    Current { running: ReleaseVersion },
    Offer {
        running: ReleaseVersion,
        offer: AppUpdateOffer,
    },
    /// The status or the check failed; `message` is already the sentence to show.
    CheckFailed { message: String },
    Downloading {
        version: ReleaseVersion,
        job: Option<JobId>,
        done: u64,
        total: Option<u64>,
    },
    /// Cancel was pressed; `jobs/cancel` is on its way and the job has not ended yet.
    Cancelling {
        version: ReleaseVersion,
        job: JobId,
        done: u64,
        total: Option<u64>,
    },
    DownloadFailed {
        version: ReleaseVersion,
        message: String,
    },
    /// A verified installer waits for the person's press.
    Ready { ready: ReadyUpdate },
    /// The shell has the installer and runs the close flow, or copies the zip.
    Installing { ready: ReadyUpdate },
    InstallRefused {
        ready: ReadyUpdate,
        why: InstallRefusal,
    },
    /// Linux: the zip is in Downloads as `file`.
    Saved { ready: ReadyUpdate, file: String },
    /// The shell started the installer; the app quits.
    Quitting,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppUpdateEvent {
    /// The account menu's row, or the macOS app menu's "Check for Updates…" (the shell's
    /// listener). `other_modal_open`: another dialog is on screen, which the menu item never
    /// opens over. `check`: a fresh number, for the check this opening may start.
    Open {
        other_modal_open: bool,
        check: CheckId,
    },
    Status(AppUpdateStatus),
    StatusFailed(String),
    /// "Not now" on the check's internet question, or the check dropped after a second refusal
    /// (AD25).
    CheckDeclined {
        check: CheckId,
    },
    Checked {
        check: CheckId,
        view: AppUpdateView,
    },
    CheckRefused {
        check: CheckId,
        message: String,
    },
    /// "Not now" on the download's internet question, or the download dropped after a second
    /// refusal (AD25).
    DownloadDeclined,
    /// "Download and install", its retry after a failure, or "Download again" after the shell
    /// found the kept file gone or changed. Only with the shell's `installUpdate`.
    DownloadPressed,
    DownloadStarted(JobId),
    DownloadRefused(String),
    Progress {
        job: JobId,
        done: u64,
        total: Option<u64>,
    },
    JobReady {
        job: JobId,
        ready: ReadyUpdate,
    },
    JobFailed {
        job: JobId,
        message: String,
    },
    /// The job ended `NeedsInternet`: the switch went off under it, and the glue asked again.
    JobNeedsInternet {
        job: JobId,
    },
    JobCancelled {
        job: JobId,
    },
    /// `jobs/cancel` got no answer: the download goes on.
    CancelNotSent {
        job: JobId,
    },
    /// Cancel, or the ✕ while a download runs.
    CancelPressed,
    /// "Close and install" or "Save to Downloads".
    InstallPressed,
    /// The shell's answer to `installUpdate`, parsed at the bridge.
    InstallAnswered(InstallAnswer),
    /// "Not now", "Close", the ✕ or Escape.
    Close,
}

/// The shell's answer to `installUpdate` (docs/contracts/SHELL.md v3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallAnswer {
    /// Windows or macOS: the installer started and the app quits.
    Quitting,
    /// Linux: the zip was copied to `file` in Downloads.
    Saved {
        file: String,
    },
    Refused(InstallRefusal),
}

/// Why the shell installed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallRefusal {
    /// tc4's own status does not name this file, or the file is not where and what it should be.
    Refused,
    /// The file's size or SHA-256 changed since tc4 checked it.
    Mismatch,
    /// Some work is not saved: the close flow refused.
    Unsaved,
    /// The installer could not be started, or the copy failed.
    Failed,
    /// The shell is closing or restarting, or another install is under way.
    Busy,
}

impl InstallRefusal {
    /// The sentence the dialog shows.
    pub fn key(self) -> Key {
        match self {
            Self::Refused => keys::app_update::install::REFUSED,
            Self::Mismatch => keys::app_update::install::MISMATCH,
            Self::Unsaved => keys::app_update::install::UNSAVED,
            Self::Failed => keys::app_update::install::FAILED,
            Self::Busy => keys::app_update::install::BUSY,
        }
    }
}

impl InstallAnswer {
    /// The answer from the fields the shell sent back. The contract says the promise never
    /// rejects; anything it does not describe (a throw, an unknown reason, a `saved` with no
    /// file) is `Failed`, which keeps the app running and points to the download page.
    pub fn of_shell(
        ok: Option<bool>,
        action: Option<&str>,
        file: Option<String>,
        reason: Option<&str>,
    ) -> Self {
        match (ok, action) {
            (Some(true), Some("quitting")) => Self::Quitting,
            (Some(true), Some("saved")) => match file.filter(|f| !f.is_empty()) {
                Some(file) => Self::Saved { file },
                None => Self::Refused(InstallRefusal::Failed),
            },
            (Some(true), _) => Self::Refused(InstallRefusal::Failed),
            _ => Self::Refused(match reason {
                Some("refused") => InstallRefusal::Refused,
                Some("mismatch") => InstallRefusal::Mismatch,
                Some("unsaved") => InstallRefusal::Unsaved,
                Some("busy") => InstallRefusal::Busy,
                _ => InstallRefusal::Failed,
            }),
        }
    }
}

/// What the glue does after a transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// `app/updateStatus`, which never touches the network.
    ReadStatus,
    /// The internet question if the switch is off, then `app/checkUpdate`, whose answer comes
    /// back with this number.
    AskThenCheck(CheckId),
    /// The internet question if the switch is off, then `app/downloadUpdate` of this version.
    AskThenDownload(ReleaseVersion),
    /// Follow the job to its end.
    Follow(JobId),
    /// `jobs/cancel`.
    CancelJob(JobId),
    /// The shell's `installUpdate` with this file.
    Install(ReadyUpdate),
}

/// What the shell around the page can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellCaps {
    /// The bridge has `installUpdate`. Without it (a browser), nothing is downloaded: the offer,
    /// every retry and Ready offer the download page.
    pub can_install: bool,
}

/// What the install button says for this installer.
pub fn install_label(installer: InstallerKind) -> Key {
    match installer {
        InstallerKind::WindowsExe | InstallerKind::MacosPkg => keys::app_update::CLOSE_AND_INSTALL,
        InstallerKind::LinuxZip => keys::app_update::SAVE_TO_DOWNLOADS,
    }
}

/// What Ready says for this installer.
pub fn ready_text(installer: InstallerKind) -> Key {
    match installer {
        InstallerKind::WindowsExe => keys::app_update::ready::WINDOWS,
        InstallerKind::MacosPkg => keys::app_update::ready::MAC,
        InstallerKind::LinuxZip => keys::app_update::ready::LINUX,
    }
}

impl AppUpdateFlow {
    /// Whether the dialog shows.
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Whether the ✕, Escape and the scrim do anything: not while a request whose answer the
    /// dialog waits for is out, nor while the shell closes the app. A check is the exception:
    /// GitHub may not answer for a minute, and a check's late answer changes nothing.
    pub fn closable(&self) -> bool {
        !matches!(
            self,
            Self::Closed
                | Self::Opening { .. }
                | Self::Downloading { job: None, .. }
                | Self::Cancelling { .. }
                | Self::Installing { .. }
                | Self::Quitting
        )
    }

    /// Whether the dialog still waits for the check `check`. Only then may that check send its
    /// listing, take its answer, or ask the internet question again: a check the dialog closed
    /// or replaced meanwhile is dropped, whatever comes back for it.
    pub fn awaits_check(&self, check: CheckId) -> bool {
        matches!(self, Self::Checking { check: c } if *c == check)
    }

    /// The job the dialog follows, if any: only its events count.
    pub fn followed_job(&self) -> Option<JobId> {
        match self {
            Self::Downloading { job, .. } => *job,
            Self::Cancelling { job, .. } => Some(*job),
            _ => None,
        }
    }

    /// The bytes downloaded and the listed size, while a download shows.
    pub fn progress(&self) -> Option<(u64, Option<u64>)> {
        match self {
            Self::Downloading { done, total, .. } | Self::Cancelling { done, total, .. } => {
                Some((*done, *total))
            }
            _ => None,
        }
    }

    /// The state with its byte count left out, so a view drawn from it is not drawn again on
    /// every frame of a download.
    pub fn without_progress(&self) -> Self {
        match self {
            Self::Downloading { version, job, .. } => Self::Downloading {
                version: version.clone(),
                job: *job,
                done: 0,
                total: None,
            },
            Self::Cancelling { version, job, .. } => Self::Cancelling {
                version: version.clone(),
                job: *job,
                done: 0,
                total: None,
            },
            other => other.clone(),
        }
    }
}

/// One transition (INV-UI-APP-UPDATE-FLOW): the next state and what the glue does. Every event
/// not named for a state leaves it as it is and does nothing.
pub fn step(
    flow: &AppUpdateFlow,
    event: AppUpdateEvent,
    shell: ShellCaps,
) -> (AppUpdateFlow, Vec<Effect>) {
    use AppUpdateEvent as E;
    use AppUpdateFlow as F;
    let same = || (flow.clone(), Vec::new());
    let to = |next: AppUpdateFlow| (next, Vec::new());
    match (flow, event) {
        (
            F::Closed,
            E::Open {
                other_modal_open,
                check,
            },
        ) => {
            if other_modal_open {
                same()
            } else {
                (F::Opening { check }, vec![Effect::ReadStatus])
            }
        }

        (F::Opening { check }, E::Status(AppUpdateStatus::Idle)) => (
            F::Checking { check: *check },
            vec![Effect::AskThenCheck(*check)],
        ),
        (F::Opening { .. }, E::Status(AppUpdateStatus::Downloading { version, job })) => (
            F::Downloading {
                version,
                job: Some(job),
                done: 0,
                total: None,
            },
            vec![Effect::Follow(job)],
        ),
        // Every platform waits for the press: nothing installs or saves on its own.
        (F::Opening { .. }, E::Status(AppUpdateStatus::Ready(ready))) => to(F::Ready { ready }),
        (F::Opening { .. }, E::StatusFailed(message)) => to(F::CheckFailed { message }),

        // Only the answer of the check the dialog shows: a late one of an earlier check, closed
        // while it waited, changes nothing.
        (F::Checking { .. }, E::CheckDeclined { check }) if flow.awaits_check(check) => {
            to(F::Closed)
        }
        (F::Checking { .. }, E::Checked { check, view }) if flow.awaits_check(check) => {
            match view.offer {
                None => to(F::Current {
                    running: view.running,
                }),
                Some(offer) => to(F::Offer {
                    running: view.running,
                    offer,
                }),
            }
        }
        (F::Checking { .. }, E::CheckRefused { check, message }) if flow.awaits_check(check) => {
            to(F::CheckFailed { message })
        }

        // Without the shell nothing could install or save the file: the dialog offers the
        // download page in place of the download, and no press downloads one.
        (_, E::DownloadPressed) if !shell.can_install => same(),
        (F::Offer { offer, .. }, E::DownloadPressed) => (
            F::Downloading {
                version: offer.version.clone(),
                job: None,
                done: 0,
                total: Some(offer.size),
            },
            vec![Effect::AskThenDownload(offer.version.clone())],
        ),
        // The shell found the kept file gone or changed: the server checks it again and
        // downloads it anew (INV-APP-UPDATE-VERIFIED).
        (
            F::InstallRefused {
                ready,
                why: InstallRefusal::Refused | InstallRefusal::Mismatch,
            },
            E::DownloadPressed,
        ) => (
            F::Downloading {
                version: ready.version.clone(),
                job: None,
                done: 0,
                total: Some(ready.size),
            },
            vec![Effect::AskThenDownload(ready.version.clone())],
        ),
        (F::DownloadFailed { version, .. }, E::DownloadPressed) => (
            F::Downloading {
                version: version.clone(),
                job: None,
                done: 0,
                total: None,
            },
            vec![Effect::AskThenDownload(version.clone())],
        ),

        // With a job: it ended `NeedsInternet`, and the question asked again was dropped
        // before the end reached the dialog.
        (F::Downloading { .. }, E::DownloadDeclined) => to(F::Closed),
        (
            F::Downloading {
                version,
                job: None,
                done,
                total,
            },
            E::DownloadStarted(job),
        ) => (
            F::Downloading {
                version: version.clone(),
                job: Some(job),
                done: *done,
                total: *total,
            },
            vec![Effect::Follow(job)],
        ),
        (
            F::Downloading {
                version, job: None, ..
            },
            E::DownloadRefused(message),
        ) => to(F::DownloadFailed {
            version: version.clone(),
            message,
        }),
        (
            F::Downloading {
                version,
                job: Some(j),
                ..
            },
            E::Progress { job, done, total },
        ) if *j == job => to(F::Downloading {
            version: version.clone(),
            job: Some(job),
            done,
            total,
        }),
        (F::Downloading { job: Some(j), .. }, E::JobReady { job, ready }) if *j == job => {
            to(F::Ready { ready })
        }
        (
            F::Downloading {
                version,
                job: Some(j),
                ..
            },
            E::JobFailed { job, message },
        ) if *j == job => to(F::DownloadFailed {
            version: version.clone(),
            message,
        }),
        // The glue's `net_refusal` asked again; its yes sends `app/downloadUpdate` anew, which
        // starts from zero.
        (
            F::Downloading {
                version,
                job: Some(j),
                total,
                ..
            },
            E::JobNeedsInternet { job },
        ) if *j == job => to(F::Downloading {
            version: version.clone(),
            job: None,
            done: 0,
            total: *total,
        }),
        // A cancel the dialog did not send (the server ending its jobs) ends it as Cancel does.
        (F::Downloading { job: Some(j), .. }, E::JobCancelled { job }) if *j == job => {
            to(F::Closed)
        }
        (
            F::Downloading {
                version,
                job: Some(job),
                done,
                total,
            },
            E::CancelPressed | E::Close,
        ) => (
            F::Cancelling {
                version: version.clone(),
                job: *job,
                done: *done,
                total: *total,
            },
            vec![Effect::CancelJob(*job)],
        ),

        // The dialog closes with no message once the cancel landed.
        (
            F::Cancelling { job: j, .. },
            E::JobCancelled { job } | E::JobFailed { job, .. } | E::JobNeedsInternet { job },
        ) if *j == job => to(F::Closed),
        // The job finished before the cancel reached it.
        (F::Cancelling { job: j, .. }, E::JobReady { job, ready }) if *j == job => {
            to(F::Ready { ready })
        }
        (
            F::Cancelling {
                version,
                job: j,
                total,
                ..
            },
            E::Progress { job, done, .. },
        ) if *j == job => to(F::Cancelling {
            version: version.clone(),
            job,
            done,
            total: *total,
        }),
        (
            F::Cancelling {
                version,
                job: j,
                done,
                total,
            },
            E::CancelNotSent { job },
        ) if *j == job => to(F::Downloading {
            version: version.clone(),
            job: Some(job),
            done: *done,
            total: *total,
        }),

        (F::Ready { ready } | F::InstallRefused { ready, .. }, E::InstallPressed)
            if shell.can_install =>
        {
            (
                F::Installing {
                    ready: ready.clone(),
                },
                vec![Effect::Install(ready.clone())],
            )
        }
        (F::Installing { ready }, E::InstallAnswered(answer)) => match answer {
            InstallAnswer::Quitting => to(F::Quitting),
            InstallAnswer::Saved { file } => to(F::Saved {
                ready: ready.clone(),
                file,
            }),
            InstallAnswer::Refused(why) => to(F::InstallRefused {
                ready: ready.clone(),
                why,
            }),
        },

        (
            F::Checking { .. }
            | F::CheckFailed { .. }
            | F::Current { .. }
            | F::Offer { .. }
            | F::Ready { .. }
            | F::InstallRefused { .. }
            | F::DownloadFailed { .. }
            | F::Saved { .. },
            E::Close,
        ) => to(F::Closed),

        _ => same(),
    }
}
