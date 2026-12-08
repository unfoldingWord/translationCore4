//! The update slot (J31): at most one download of the app's installer at a time, and the
//! installer it left ready. A typed state machine: one pure [`step`] takes a Download asked
//! for, a job's start and its end. The handler holds the lock (see `handlers.rs`).

use tc_api::app_update::{AppUpdateStatus, ReadyUpdate, ReleaseVersion};
use tc_api::ids::JobId;

/// One per job start. The job carries it, because a job cannot name its own id when it ends,
/// and an end that is not the current attempt's changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attempt(u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Slot {
    Idle,
    Downloading {
        version: ReleaseVersion,
        job: JobId,
        attempt: Attempt,
    },
    Ready(ReadyUpdate),
}

/// The slot and the next attempt's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SlotState {
    slot: Slot,
    next: u64,
}

impl Default for SlotState {
    fn default() -> Self {
        Self {
            slot: Slot::Idle,
            next: 1,
        }
    }
}

impl SlotState {
    #[cfg(test)]
    pub(crate) fn slot(&self) -> &Slot {
        &self.slot
    }

    /// What `app/updateStatus` answers.
    pub(crate) fn status(&self) -> AppUpdateStatus {
        match &self.slot {
            Slot::Idle => AppUpdateStatus::Idle,
            Slot::Downloading { version, job, .. } => AppUpdateStatus::Downloading {
                version: version.clone(),
                job: *job,
            },
            Slot::Ready(ready) => AppUpdateStatus::Ready(ready.clone()),
        }
    }
}

/// What the handler does with a Download: the answer to [`SlotEvent::Asked`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SlotAnswer {
    /// Start a download job with this attempt, then send [`SlotEvent::Started`]. `kept` is
    /// the installer of the asked version this run already downloaded and checked: the job
    /// checks the file again and answers it while it is still that file, and otherwise
    /// downloads anew (another program may have removed or changed it since).
    Start {
        attempt: Attempt,
        kept: Option<ReadyUpdate>,
    },
    /// A download is running: answer its job. A second request never starts a second one.
    Follow(JobId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SlotEvent {
    /// `app/downloadUpdate` of `version`.
    Asked { version: ReleaseVersion },
    Started {
        version: ReleaseVersion,
        job: JobId,
        attempt: Attempt,
    },
    Ended {
        attempt: Attempt,
        ready: Option<ReadyUpdate>,
    },
}

/// One transition: the next state, and for [`SlotEvent::Asked`] (only) what the handler does.
pub(crate) fn step(state: &SlotState, event: SlotEvent) -> (SlotState, Option<SlotAnswer>) {
    let at = |slot: Slot| SlotState {
        slot,
        next: state.next,
    };
    match (&state.slot, event) {
        (Slot::Downloading { job, .. }, SlotEvent::Asked { .. }) => {
            (state.clone(), Some(SlotAnswer::Follow(*job)))
        }
        // The ready installer stays until `Started`; a new attempt is numbered now.
        (Slot::Idle | Slot::Ready(_), SlotEvent::Asked { version }) => {
            let kept = match &state.slot {
                Slot::Ready(ready) if ready.version == version => Some(ready.clone()),
                _ => None,
            };
            (
                SlotState {
                    slot: state.slot.clone(),
                    next: state.next.saturating_add(1),
                },
                Some(SlotAnswer::Start {
                    attempt: Attempt(state.next),
                    kept,
                }),
            )
        }
        (
            Slot::Idle | Slot::Ready(_),
            SlotEvent::Started {
                version,
                job,
                attempt,
            },
        ) => (
            at(Slot::Downloading {
                version,
                job,
                attempt,
            }),
            None,
        ),
        (Slot::Downloading { .. }, SlotEvent::Started { .. }) => {
            // `Start` is answered only from Idle or Ready, under the lock the start is sent
            // under, so this cannot come; were it to, the running download stays the one.
            (state.clone(), None)
        }
        (
            Slot::Downloading { attempt, .. },
            SlotEvent::Ended {
                attempt: ended,
                ready,
            },
        ) if *attempt == ended => (at(ready.map_or(Slot::Idle, Slot::Ready)), None),
        (_, SlotEvent::Ended { .. }) => (state.clone(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tc_api::app_update::{InstallerKind, Sha256Hex};

    fn v(text: &str) -> ReleaseVersion {
        ReleaseVersion::parse(text).unwrap()
    }

    fn ready(version: &str) -> ReadyUpdate {
        let file_name = format!("translationCore4-{version}-linux-x64.zip");
        ReadyUpdate {
            version: v(version),
            path: format!("/app-data/updates/{file_name}"),
            file_name,
            size: 10,
            sha256: Sha256Hex::of_bytes(&[1; 32]),
            installer: InstallerKind::LinuxZip,
        }
    }

    fn at(slot: Slot) -> SlotState {
        SlotState { slot, next: 5 }
    }

    fn downloading(version: &str, job: u64, attempt: u64) -> Slot {
        Slot::Downloading {
            version: v(version),
            job: JobId::new(job),
            attempt: Attempt(attempt),
        }
    }

    fn asked(version: &str) -> SlotEvent {
        SlotEvent::Asked {
            version: v(version),
        }
    }

    /// INV-APP-UPDATE-SLOT: every row of the slot's table (spec §7.2), through the one
    /// transition function.
    #[test]
    fn the_update_slot_follows_its_table() {
        // Idle, Asked: Start with the next attempt, nothing kept.
        let (next, answer) = step(&at(Slot::Idle), asked("4.2.0"));
        assert_eq!(
            answer,
            Some(SlotAnswer::Start {
                attempt: Attempt(5),
                kept: None
            })
        );
        assert_eq!(
            next,
            SlotState {
                slot: Slot::Idle,
                next: 6
            }
        );
        // Downloading, Asked (any version): Follow.
        for version in ["4.2.0", "4.3.0"] {
            let state = at(downloading("4.2.0", 3, 4));
            let (next, answer) = step(&state, asked(version));
            assert_eq!(answer, Some(SlotAnswer::Follow(JobId::new(3))));
            assert_eq!(next, state);
        }
        // Ready of the same version: Start, carrying the kept installer for the job to check
        // again; build metadata is not a difference. The ready one stays until Started.
        let state = at(Slot::Ready(ready("4.2.0")));
        let (next, answer) = step(&state, asked("4.2.0+b"));
        assert_eq!(
            answer,
            Some(SlotAnswer::Start {
                attempt: Attempt(5),
                kept: Some(ready("4.2.0"))
            })
        );
        assert_eq!(next.slot, Slot::Ready(ready("4.2.0")));
        assert_eq!(next.next, 6);
        // Ready of another version: Start with nothing kept, and the ready one stays until
        // Started.
        let (next, answer) = step(&state, asked("4.3.0"));
        assert_eq!(
            answer,
            Some(SlotAnswer::Start {
                attempt: Attempt(5),
                kept: None
            })
        );
        assert_eq!(next.slot, Slot::Ready(ready("4.2.0")));
        // Idle or Ready, Started: Downloading.
        for from in [Slot::Idle, Slot::Ready(ready("4.2.0"))] {
            let started = SlotEvent::Started {
                version: v("4.3.0"),
                job: JobId::new(9),
                attempt: Attempt(5),
            };
            assert_eq!(
                step(&at(from), started),
                (at(downloading("4.3.0", 9, 5)), None)
            );
        }
        // Downloading, Started: unchanged.
        let state = at(downloading("4.2.0", 3, 4));
        let started = SlotEvent::Started {
            version: v("4.3.0"),
            job: JobId::new(9),
            attempt: Attempt(5),
        };
        assert_eq!(step(&state, started), (state.clone(), None));
        // Downloading, its own end: Ready on success, Idle otherwise.
        let done = SlotEvent::Ended {
            attempt: Attempt(4),
            ready: Some(ready("4.2.0")),
        };
        assert_eq!(step(&state, done), (at(Slot::Ready(ready("4.2.0"))), None));
        let failed = SlotEvent::Ended {
            attempt: Attempt(4),
            ready: None,
        };
        assert_eq!(step(&state, failed), (at(Slot::Idle), None));
        // Any slot, another attempt's end: unchanged.
        for slot in [
            Slot::Idle,
            downloading("4.2.0", 3, 4),
            Slot::Ready(ready("4.2.0")),
        ] {
            let state = at(slot);
            for ready in [None, Some(ready("4.9.0"))] {
                let other = SlotEvent::Ended {
                    attempt: Attempt(2),
                    ready,
                };
                assert_eq!(step(&state, other), (state.clone(), None));
            }
        }
    }

    /// INV-APP-UPDATE-SLOT: the end of an earlier attempt, after a new one started, leaves the
    /// new download running.
    #[test]
    fn an_old_attempts_end_changes_nothing() {
        let start = |state: &SlotState| {
            let (state, answer) = step(state, asked("4.2.0"));
            let Some(SlotAnswer::Start { attempt, .. }) = answer else {
                panic!("{answer:?}")
            };
            (state, attempt)
        };
        let (state, first) = start(&SlotState::default());
        let (state, _) = step(
            &state,
            SlotEvent::Started {
                version: v("4.2.0"),
                job: JobId::new(1),
                attempt: first,
            },
        );
        let (state, _) = step(
            &state,
            SlotEvent::Ended {
                attempt: first,
                ready: None,
            },
        );
        let (state, second) = start(&state);
        assert_ne!(first, second);
        let (state, _) = step(
            &state,
            SlotEvent::Started {
                version: v("4.2.0"),
                job: JobId::new(2),
                attempt: second,
            },
        );
        let (late, _) = step(
            &state,
            SlotEvent::Ended {
                attempt: first,
                ready: Some(ready("4.2.0")),
            },
        );
        assert_eq!(late.slot(), &downloading("4.2.0", 2, second.0));
        assert_eq!(
            late.status(),
            AppUpdateStatus::Downloading {
                version: v("4.2.0"),
                job: JobId::new(2)
            }
        );
    }
}
