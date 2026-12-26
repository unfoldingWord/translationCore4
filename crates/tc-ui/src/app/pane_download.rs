//! Inline download of one missing pinned source version from a source pane (#1024; J3).
//!
//! Pure state machine: one download runs at a time across the whole computer (matching J3 /
//! `#982`). The selection (`at`, `target`, `label`) is fixed when Download is pressed
//! (`INV-DOWNLOAD-NAMES-WHAT-IT-FETCHED`), so switching panes or projects never changes what
//! the progress line names or what Cancel stops.

use tc_api::ids::{JobId, RequestId, Scope};
use tc_api::resources::PaneTarget;

/// What one inline pane download fetches, fixed at the press of Download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneDownloadSelection {
    pub at: Scope,
    pub target: PaneTarget,
    /// Human-readable label shown in progress, cancel, and error messages (e.g. `ULT v91`).
    pub label: String,
}

impl PaneDownloadSelection {
    /// Whether this selection belongs to the given open and pane target.
    #[must_use]
    pub fn matches(&self, at: &Scope, target: &PaneTarget) -> bool {
        self.at == *at && self.target == *target
    }
}

/// Where the inline pane download stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PaneDl {
    #[default]
    Idle,
    /// Download was pressed; waiting for the internet prompt or the server's job id.
    Starting {
        request: RequestId,
        what: PaneDownloadSelection,
    },
    /// The server started `job`.
    Running {
        what: PaneDownloadSelection,
        job: JobId,
        /// The repository reported by `Phase::Install`, once known.
        repo: Option<String>,
        /// Cancel was requested; keep the line visible without offering Cancel twice.
        stopping: bool,
    },
    /// The person cancelled the download.
    Cancelled { what: PaneDownloadSelection },
    /// The download failed with a reason to show on the pane.
    Failed {
        what: PaneDownloadSelection,
        reason: String,
    },
    /// The server's answer to the start was lost; retrying the same pane reuses `request`.
    Unanswered {
        request: RequestId,
        what: PaneDownloadSelection,
        reason: String,
    },
}

impl PaneDl {
    /// Whether a download is currently starting or running.
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Starting { .. } | Self::Running { .. })
    }

    /// The running job, if Cancel can still stop it.
    #[must_use]
    pub fn cancellable_job(&self) -> Option<JobId> {
        match self {
            Self::Running {
                job,
                stopping: false,
                ..
            } => Some(*job),
            _ => None,
        }
    }

    /// The active selection when a download is starting or running.
    #[must_use]
    pub fn active(&self) -> Option<&PaneDownloadSelection> {
        match self {
            Self::Starting { what, .. } | Self::Running { what, .. } => Some(what),
            Self::Idle | Self::Cancelled { .. } | Self::Failed { .. } | Self::Unanswered { .. } => {
                None
            }
        }
    }

    /// The pending request waiting to be sent once the internet is on.
    #[must_use]
    pub fn starting(&self) -> Option<(RequestId, PaneDownloadSelection)> {
        match self {
            Self::Starting { request, what } => Some((*request, what.clone())),
            _ => None,
        }
    }

    /// Press Download on `what`. Returns `None` if another download (here or in Get source
    /// texts) is already active.
    pub fn press(
        &mut self,
        what: PaneDownloadSelection,
        fresh: RequestId,
        other_download_active: bool,
    ) -> Option<(RequestId, PaneDownloadSelection)> {
        if other_download_active || self.is_active() {
            return None;
        }
        let request = match self {
            Self::Unanswered {
                request,
                what: lost,
                ..
            } if *lost == what => *request,
            _ => fresh,
        };
        *self = Self::Starting {
            request,
            what: what.clone(),
        };
        Some((request, what))
    }

    /// Not now at the internet prompt: nothing was sent.
    pub fn not_sent(&mut self) {
        if matches!(self, Self::Starting { .. }) {
            *self = Self::Idle;
        }
    }

    /// The server refused with `NeedsInternet`, so the prompt opened again; the next send
    /// uses `next`.
    pub fn asked_again(&mut self, request: RequestId, next: RequestId) {
        if let Self::Starting { request: sent, .. } = self
            && *sent == request
        {
            *sent = next;
        }
    }

    /// The server started `job` for `request`.
    pub fn started(&mut self, request: RequestId, job: JobId) {
        if let Self::Starting {
            request: sent,
            what,
        } = self
            && *sent == request
        {
            *self = Self::Running {
                what: what.clone(),
                job,
                repo: None,
                stopping: false,
            };
        }
    }

    /// Progress update naming the repository being fetched.
    pub fn progress(&mut self, job: JobId, repo: String) {
        if let Self::Running {
            job: running,
            repo: current,
            ..
        } = self
            && *running == job
        {
            *current = Some(repo);
        }
    }

    /// Mark Cancel as pressed for the running job so it cannot be pressed twice.
    pub fn cancel_pressed(&mut self) -> Option<JobId> {
        if let Self::Running { job, stopping, .. } = self
            && !*stopping
        {
            *stopping = true;
            return Some(*job);
        }
        None
    }

    /// The cancel request failed to reach the server: offer Cancel again.
    pub fn cancel_not_sent(&mut self, job: JobId) {
        if let Self::Running {
            job: running,
            stopping,
            ..
        } = self
            && *running == job
        {
            *stopping = false;
        }
    }

    /// The download finished successfully.
    pub fn finished(&mut self, job: JobId) {
        if matches!(self, Self::Running { job: running, .. } if *running == job) {
            *self = Self::Idle;
        }
    }

    /// The download was cancelled or lost.
    pub fn cancelled(&mut self, job: JobId) {
        if let Self::Running {
            job: running, what, ..
        } = self
            && *running == job
        {
            *self = Self::Cancelled { what: what.clone() };
        }
    }

    /// The start call itself was refused before a job began.
    pub fn refused(&mut self, request: RequestId, reason: String) {
        if let Self::Starting {
            request: sent,
            what,
        } = self
            && *sent == request
        {
            *self = Self::Failed {
                what: what.clone(),
                reason,
            };
        }
    }

    /// The running job failed.
    pub fn failed(&mut self, job: JobId, reason: String) {
        if let Self::Running {
            job: running, what, ..
        } = self
            && *running == job
        {
            *self = Self::Failed {
                what: what.clone(),
                reason,
            };
        }
    }

    /// The running job failed with `NeedsInternet`; keep the selection waiting to be re-sent
    /// if the person turns internet back on.
    pub fn needs_internet_again(&mut self, job: JobId, next: RequestId) {
        if let Self::Running {
            job: running, what, ..
        } = self
            && *running == job
        {
            *self = Self::Starting {
                request: next,
                what: what.clone(),
            };
        }
    }

    /// The start request did not receive an answer.
    pub fn unanswered(&mut self, request: RequestId, reason: String) {
        if let Self::Starting {
            request: sent,
            what,
        } = self
            && *sent == request
        {
            *self = Self::Unanswered {
                request,
                what: what.clone(),
                reason,
            };
        }
    }
}

/// Format a pane's display name and optional pinned version (`ULT v91`, or `ULT`).
#[must_use]
pub fn pane_label(name: &str, version: Option<&str>) -> String {
    match version.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => format!("{name} {v}"),
        None => name.to_owned(),
    }
}
