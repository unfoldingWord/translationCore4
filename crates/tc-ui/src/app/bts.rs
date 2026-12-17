//! Pure state machine and view model for the BT Servant helps tab (J33, #1116).

use tc_api::bts::{
    BtsAskId, BtsEvent, BtsFailureKind, BtsPlace, BtsQuestion, BtsScope, BtsTurn, BtsTurnOutcome,
    BtsUnfinishedReason,
};
use tc_api::ids::ProjectId;

use crate::i18n::{Key, keys, t};

/// Which consent dialog must be shown before sending a question to BT Servant.
/// Two dialogs for one question are impossible because this is a single enum value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentNeed {
    None,
    InternetQuestion,
    FirstNotice,
}

/// Computes what consent (if any) is needed before sending a question.
#[must_use]
pub fn consent_need(internet_on: bool, told: bool) -> ConsentNeed {
    if !internet_on {
        ConsentNeed::InternetQuestion
    } else if !told {
        ConsentNeed::FirstNotice
    } else {
        ConsentNeed::None
    }
}

/// Identifies one conversation thread on this computer (per book, or one for stories).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BtsThreadId {
    pub project: ProjectId,
    pub scope: BtsScope,
}

impl BtsThreadId {
    #[must_use]
    pub fn matches(&self, project: &ProjectId, scope: BtsScope) -> bool {
        &self.project == project && self.scope == scope
    }
}

/// A question waiting for its consent dialog to be confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAsk {
    pub thread: BtsThreadId,
    pub place: BtsPlace,
    pub question: String,
    pub from_box: bool,
}

/// Pure lifecycle state machine for asking BT Servant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskFlow {
    Idle {
        draft: String,
    },
    AskingConsent {
        draft: String,
        need: ConsentNeed,
        pending: PendingAsk,
    },
    Waiting {
        draft: String,
        ask: Option<BtsAskId>,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        queued: bool,
        from_box: bool,
        kept: Option<bool>,
    },
    Streaming {
        draft: String,
        ask: BtsAskId,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        so_far: String,
        kept: Option<bool>,
    },
    Done {
        draft: String,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        answer: String,
        kept: bool,
    },
    Stopped {
        draft: String,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        so_far: String,
        kept: bool,
    },
    Failed {
        draft: String,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        so_far: String,
        reason: BtsFailureKind,
        kept: bool,
    },
}

impl Default for AskFlow {
    fn default() -> Self {
        Self::Idle {
            draft: String::new(),
        }
    }
}

impl AskFlow {
    #[must_use]
    pub fn draft(&self) -> &str {
        match self {
            Self::Idle { draft }
            | Self::AskingConsent { draft, .. }
            | Self::Waiting { draft, .. }
            | Self::Streaming { draft, .. }
            | Self::Done { draft, .. }
            | Self::Stopped { draft, .. }
            | Self::Failed { draft, .. } => draft,
        }
    }

    #[must_use]
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::AskingConsent { .. } | Self::Waiting { .. } | Self::Streaming { .. }
        )
    }

    #[must_use]
    pub fn is_in_flight(&self) -> bool {
        matches!(self, Self::Waiting { .. } | Self::Streaming { .. })
    }

    fn with_draft(self, next: String) -> Self {
        match self {
            Self::Idle { .. } => Self::Idle { draft: next },
            Self::AskingConsent { need, pending, .. } => Self::AskingConsent {
                draft: next,
                need,
                pending,
            },
            Self::Waiting {
                ask,
                thread,
                place,
                question,
                queued,
                from_box,
                kept,
                ..
            } => Self::Waiting {
                draft: next,
                ask,
                thread,
                place,
                question,
                queued,
                from_box,
                kept,
            },
            Self::Streaming {
                ask,
                thread,
                place,
                question,
                so_far,
                kept,
                ..
            } => Self::Streaming {
                draft: next,
                ask,
                thread,
                place,
                question,
                so_far,
                kept,
            },
            Self::Done {
                thread,
                place,
                question,
                answer,
                kept,
                ..
            } => Self::Done {
                draft: next,
                thread,
                place,
                question,
                answer,
                kept,
            },
            Self::Stopped {
                thread,
                place,
                question,
                so_far,
                kept,
                ..
            } => Self::Stopped {
                draft: next,
                thread,
                place,
                question,
                so_far,
                kept,
            },
            Self::Failed {
                thread,
                place,
                question,
                so_far,
                reason,
                kept,
                ..
            } => Self::Failed {
                draft: next,
                thread,
                place,
                question,
                so_far,
                reason,
                kept,
            },
        }
    }
}

/// Events driving [`step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskEvent {
    EditDraft(String),
    Send {
        thread: BtsThreadId,
        place: BtsPlace,
        internet_on: bool,
        told: bool,
    },
    AskAgain {
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        internet_on: bool,
        told: bool,
    },
    ConsentYes,
    ConsentNotNow,
    AskAccepted {
        ask: BtsAskId,
        kept: bool,
    },
    AskRejected {
        reason: BtsFailureKind,
    },
    NeedsInternet,
    NeedsNotice,
    Stream(BtsEvent),
    Stop,
    PlaceChanged(BtsPlace),
    ThreadChanged(BtsThreadId),
    StoryChanged,
    ServerRestarted,
    Cleared(BtsThreadId),
}

/// Side effect requested by [`step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtsCommand {
    None,
    AskInternet,
    SendAsk {
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        told: bool,
    },
    Stop(Option<BtsAskId>),
}

/// Question and partial answer interrupted when the server restarts before a terminal event arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterruptedAsk {
    pub thread: BtsThreadId,
    pub place: BtsPlace,
    pub question: String,
    pub so_far: String,
    pub kept: Option<bool>,
}

fn restore_question_to_draft(draft: String, question: &str, from_box: bool) -> String {
    if !from_box {
        return draft;
    }
    if draft.trim().is_empty() {
        question.to_owned()
    } else if draft.contains(question) {
        draft
    } else {
        format!("{question}\n{draft}")
    }
}

fn restore_pending_draft(draft: String, pending: &PendingAsk) -> String {
    restore_question_to_draft(draft, &pending.question, pending.from_box)
}

/// Reconciles any in-flight BT Servant ask when the server restarts while the page stays open,
/// freeing the composer to `Idle` and returning any server-accepted ask for thread reconciliation.
#[must_use]
pub fn reconcile_server_restart(flow: AskFlow) -> (AskFlow, Option<InterruptedAsk>) {
    match flow {
        AskFlow::AskingConsent { draft, pending, .. } => (
            AskFlow::Idle {
                draft: restore_pending_draft(draft, &pending),
            },
            None,
        ),
        AskFlow::Waiting {
            draft,
            ask: None,
            question,
            from_box,
            ..
        } => (
            AskFlow::Idle {
                draft: restore_question_to_draft(draft, &question, from_box),
            },
            None,
        ),
        AskFlow::Waiting {
            draft,
            ask: Some(_),
            thread,
            place,
            question,
            kept,
            ..
        } => (
            AskFlow::Idle { draft },
            Some(InterruptedAsk {
                thread,
                place,
                question,
                so_far: String::new(),
                kept,
            }),
        ),
        AskFlow::Streaming {
            draft,
            thread,
            place,
            question,
            so_far,
            kept,
            ..
        } => (
            AskFlow::Idle { draft },
            Some(InterruptedAsk {
                thread,
                place,
                question,
                so_far,
                kept,
            }),
        ),
        other => (other, None),
    }
}

fn begin_ask(
    draft: String,
    thread: BtsThreadId,
    place: BtsPlace,
    question: String,
    from_box: bool,
    internet_on: bool,
    told: bool,
) -> (AskFlow, BtsCommand) {
    match consent_need(internet_on, told) {
        ConsentNeed::None => {
            let next_draft = if from_box { String::new() } else { draft };
            (
                AskFlow::Waiting {
                    draft: next_draft,
                    ask: None,
                    thread: thread.clone(),
                    place,
                    question: question.clone(),
                    queued: false,
                    from_box,
                    kept: None,
                },
                BtsCommand::SendAsk {
                    thread,
                    place,
                    question,
                    told: true,
                },
            )
        }
        need @ ConsentNeed::InternetQuestion => (
            AskFlow::AskingConsent {
                draft,
                need,
                pending: PendingAsk {
                    thread,
                    place,
                    question,
                    from_box,
                },
            },
            BtsCommand::AskInternet,
        ),
        need @ ConsentNeed::FirstNotice => (
            AskFlow::AskingConsent {
                draft,
                need,
                pending: PendingAsk {
                    thread,
                    place,
                    question,
                    from_box,
                },
            },
            BtsCommand::None,
        ),
    }
}

/// Pure transition function for [`AskFlow`].
#[must_use]
pub fn step(flow: AskFlow, event: AskEvent) -> (AskFlow, BtsCommand) {
    match event {
        AskEvent::EditDraft(next) => (flow.with_draft(next), BtsCommand::None),
        AskEvent::Send {
            thread,
            place,
            internet_on,
            told,
        } => {
            if flow.is_busy() {
                return (flow, BtsCommand::None);
            }
            let draft = flow.draft().to_owned();
            if BtsQuestion::parse(&draft).is_err() {
                return (AskFlow::Idle { draft }, BtsCommand::None);
            }
            let question = draft.clone();
            begin_ask(draft, thread, place, question, true, internet_on, told)
        }
        AskEvent::AskAgain {
            thread,
            place,
            question,
            internet_on,
            told,
        } => {
            if flow.is_busy() || BtsQuestion::parse(&question).is_err() {
                return (flow, BtsCommand::None);
            }
            let draft = flow.draft().to_owned();
            begin_ask(draft, thread, place, question, false, internet_on, told)
        }
        AskEvent::ConsentYes => match flow {
            AskFlow::AskingConsent { draft, pending, .. } => {
                let next_draft = if pending.from_box && draft == pending.question {
                    String::new()
                } else {
                    draft
                };
                (
                    AskFlow::Waiting {
                        draft: next_draft,
                        ask: None,
                        thread: pending.thread.clone(),
                        place: pending.place,
                        question: pending.question.clone(),
                        queued: false,
                        from_box: pending.from_box,
                        kept: None,
                    },
                    BtsCommand::SendAsk {
                        thread: pending.thread,
                        place: pending.place,
                        question: pending.question,
                        told: true,
                    },
                )
            }
            other => (other, BtsCommand::None),
        },
        AskEvent::ConsentNotNow => match flow {
            AskFlow::AskingConsent { draft, pending, .. } => (
                AskFlow::Idle {
                    draft: restore_pending_draft(draft, &pending),
                },
                BtsCommand::None,
            ),
            other => (other, BtsCommand::None),
        },
        AskEvent::AskAccepted { ask, kept } => match flow {
            AskFlow::Waiting {
                draft,
                ask: None,
                thread,
                place,
                question,
                queued,
                from_box,
                ..
            } => (
                AskFlow::Waiting {
                    draft,
                    ask: Some(ask),
                    thread,
                    place,
                    question,
                    queued,
                    from_box,
                    kept: Some(kept),
                },
                BtsCommand::None,
            ),
            AskFlow::Streaming {
                draft,
                ask: cur,
                thread,
                place,
                question,
                so_far,
                ..
            } if cur == ask => (
                AskFlow::Streaming {
                    draft,
                    ask: cur,
                    thread,
                    place,
                    question,
                    so_far,
                    kept: Some(kept),
                },
                BtsCommand::None,
            ),
            other => (other, BtsCommand::None),
        },
        AskEvent::AskRejected { reason } => match flow {
            AskFlow::Waiting {
                draft,
                thread,
                place,
                question,
                ..
            } => (
                AskFlow::Failed {
                    draft,
                    thread,
                    place,
                    question,
                    so_far: String::new(),
                    reason,
                    kept: false,
                },
                BtsCommand::None,
            ),
            other => (other, BtsCommand::None),
        },
        AskEvent::NeedsInternet => match flow {
            AskFlow::Waiting {
                draft,
                thread,
                place,
                question,
                from_box,
                ..
            } => {
                let next_draft = if from_box && draft.is_empty() {
                    question.clone()
                } else {
                    draft
                };
                (
                    AskFlow::AskingConsent {
                        draft: next_draft,
                        need: ConsentNeed::InternetQuestion,
                        pending: PendingAsk {
                            thread,
                            place,
                            question,
                            from_box,
                        },
                    },
                    BtsCommand::AskInternet,
                )
            }
            other => (other, BtsCommand::None),
        },
        AskEvent::NeedsNotice => match flow {
            AskFlow::Waiting {
                draft,
                thread,
                place,
                question,
                from_box,
                ..
            } => {
                let next_draft = if from_box && draft.is_empty() {
                    question.clone()
                } else {
                    draft
                };
                (
                    AskFlow::AskingConsent {
                        draft: next_draft,
                        need: ConsentNeed::FirstNotice,
                        pending: PendingAsk {
                            thread,
                            place,
                            question,
                            from_box,
                        },
                    },
                    BtsCommand::None,
                )
            }
            other => (other, BtsCommand::None),
        },
        AskEvent::Stream(ev) => (apply_stream(flow, ev), BtsCommand::None),
        AskEvent::Stop => match &flow {
            AskFlow::Waiting { ask, .. } => {
                let ask = *ask;
                (flow, BtsCommand::Stop(ask))
            }
            AskFlow::Streaming { ask, .. } => {
                let ask = *ask;
                (flow, BtsCommand::Stop(Some(ask)))
            }
            _ => (flow, BtsCommand::None),
        },
        AskEvent::PlaceChanged(_) => (flow, BtsCommand::None),
        AskEvent::ThreadChanged(next) => match &flow {
            AskFlow::AskingConsent { draft, pending, .. } if pending.thread != next => (
                AskFlow::Idle {
                    draft: restore_pending_draft(draft.clone(), pending),
                },
                BtsCommand::None,
            ),
            AskFlow::Waiting { ask, thread, .. } if thread != &next => {
                let ask = *ask;
                (flow, BtsCommand::Stop(ask))
            }
            AskFlow::Streaming { ask, thread, .. } if thread != &next => {
                let ask = *ask;
                (flow, BtsCommand::Stop(Some(ask)))
            }
            _ => (flow, BtsCommand::None),
        },
        AskEvent::StoryChanged => match &flow {
            AskFlow::AskingConsent { draft, pending, .. } => (
                AskFlow::Idle {
                    draft: restore_pending_draft(draft.clone(), pending),
                },
                BtsCommand::None,
            ),
            AskFlow::Waiting { ask, .. } => {
                let ask = *ask;
                (flow, BtsCommand::Stop(ask))
            }
            AskFlow::Streaming { ask, .. } => {
                let ask = *ask;
                (flow, BtsCommand::Stop(Some(ask)))
            }
            _ => (flow, BtsCommand::None),
        },
        AskEvent::ServerRestarted => (reconcile_server_restart(flow).0, BtsCommand::None),
        AskEvent::Cleared(cleared) => (clear_thread(flow, &cleared), BtsCommand::None),
    }
}

fn clear_thread(flow: AskFlow, cleared: &BtsThreadId) -> AskFlow {
    match flow {
        AskFlow::Done { draft, thread, .. }
        | AskFlow::Stopped { draft, thread, .. }
        | AskFlow::Failed { draft, thread, .. }
            if &thread == cleared =>
        {
            AskFlow::Idle { draft }
        }
        other => other,
    }
}

fn apply_stream(flow: AskFlow, ev: BtsEvent) -> AskFlow {
    match ev {
        BtsEvent::NoticeAccepted => flow,
        BtsEvent::Cleared { project, scope } => clear_thread(flow, &BtsThreadId { project, scope }),
        BtsEvent::Queued {
            ask,
            project,
            scope,
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                from_box,
                kept,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Waiting {
                    draft,
                    ask: Some(ask),
                    thread,
                    place,
                    question,
                    queued: true,
                    from_box,
                    kept,
                }
            }
            other => other,
        },
        BtsEvent::Working {
            ask,
            project,
            scope,
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                from_box,
                kept,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Waiting {
                    draft,
                    ask: Some(ask),
                    thread,
                    place,
                    question,
                    queued: false,
                    from_box,
                    kept,
                }
            }
            other => other,
        },
        BtsEvent::Piece {
            ask,
            project,
            scope,
            text,
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                kept,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Streaming {
                    draft,
                    ask,
                    thread,
                    place,
                    question,
                    so_far: text,
                    kept,
                }
            }
            AskFlow::Streaming {
                draft,
                ask: cur,
                thread,
                place,
                question,
                mut so_far,
                kept,
            } if cur == ask && thread.matches(&project, scope) => {
                so_far.push_str(&text);
                AskFlow::Streaming {
                    draft,
                    ask: cur,
                    thread,
                    place,
                    question,
                    so_far,
                    kept,
                }
            }
            other => other,
        },
        BtsEvent::Done {
            ask,
            project,
            scope,
            answer,
            kept,
            ..
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Done {
                    draft,
                    thread,
                    place,
                    question,
                    answer,
                    kept,
                }
            }
            AskFlow::Streaming {
                draft,
                ask: cur,
                thread,
                place,
                question,
                ..
            } if cur == ask && thread.matches(&project, scope) => AskFlow::Done {
                draft,
                thread,
                place,
                question,
                answer,
                kept,
            },
            other => other,
        },
        BtsEvent::Stopped {
            ask,
            project,
            scope,
            so_far,
            kept,
            ..
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Stopped {
                    draft,
                    thread,
                    place,
                    question,
                    so_far,
                    kept,
                }
            }
            AskFlow::Streaming {
                draft,
                ask: cur,
                thread,
                place,
                question,
                ..
            } if cur == ask && thread.matches(&project, scope) => AskFlow::Stopped {
                draft,
                thread,
                place,
                question,
                so_far,
                kept,
            },
            other => other,
        },
        BtsEvent::Failed {
            ask,
            project,
            scope,
            so_far,
            reason,
            kept,
            ..
        } => match flow {
            AskFlow::Waiting {
                draft,
                ask: expected,
                thread,
                place,
                question,
                ..
            } if thread.matches(&project, scope) && expected.is_none_or(|id| id == ask) => {
                AskFlow::Failed {
                    draft,
                    thread,
                    place,
                    question,
                    so_far,
                    reason,
                    kept,
                }
            }
            AskFlow::Streaming {
                draft,
                ask: cur,
                thread,
                place,
                question,
                ..
            } if cur == ask && thread.matches(&project, scope) => AskFlow::Failed {
                draft,
                thread,
                place,
                question,
                so_far,
                reason,
                kept,
            },
            other => other,
        },
    }
}

/// A turn that exists only in browser memory for a thread (disk persistence failed with
/// `kept == false`, a local rejection, or a server restart mid-ask).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTurn {
    pub after_persisted: usize,
    pub turn: BtsTurn,
    pub failure: Option<BtsFailureKind>,
    pub replaces_asked: bool,
}

/// Merges disk-persisted turns with browser-only turns in chronological order, upgrading any
/// matching persisted `Asked` turn when `replaces_asked` is set and keeping failure indices aligned.
#[must_use]
pub fn merge_thread_turns(
    persisted: &[BtsTurn],
    persisted_failures: &[(usize, BtsFailureKind)],
    local: &[LocalTurn],
) -> (Vec<BtsTurn>, Vec<(usize, BtsFailureKind)>) {
    let mut replaced_by: Vec<Option<usize>> = vec![None; persisted.len()];
    let mut consumed_local: Vec<bool> = vec![false; local.len()];

    for (loc_idx, loc) in local.iter().enumerate() {
        if !loc.replaces_asked {
            continue;
        }
        if let Some((p_idx, _)) = persisted.iter().enumerate().rev().find(|(p_idx, p_turn)| {
            replaced_by.get(*p_idx).is_some_and(Option::is_none)
                && matches!(
                    p_turn.outcome,
                    BtsTurnOutcome::Asked | BtsTurnOutcome::Unfinished { .. }
                )
                && p_turn.place == loc.turn.place
                && p_turn.question == loc.turn.question
        }) {
            let prefer_local = match (persisted.get(p_idx).map(|t| &t.outcome), &loc.turn.outcome) {
                (
                    Some(BtsTurnOutcome::Unfinished { text: p_text, .. }),
                    BtsTurnOutcome::Unfinished { text: l_text, .. },
                ) => l_text.len() > p_text.len(),
                (Some(BtsTurnOutcome::Unfinished { .. }), BtsTurnOutcome::Asked) => false,
                _ => true,
            };
            if prefer_local && let Some(slot) = replaced_by.get_mut(p_idx) {
                *slot = Some(loc_idx);
            }
            if let Some(flag) = consumed_local.get_mut(loc_idx) {
                *flag = true;
            }
        }
    }

    let mut turns = Vec::with_capacity(persisted.len() + local.len());
    let mut failures = Vec::new();
    for (p_idx, p_turn) in persisted.iter().enumerate() {
        for (loc_idx, loc) in local.iter().enumerate() {
            if consumed_local.get(loc_idx).copied().unwrap_or(false) || loc.after_persisted != p_idx
            {
                continue;
            }
            let out_idx = turns.len();
            turns.push(loc.turn.clone());
            if let Some(reason) = loc.failure {
                failures.push((out_idx, reason));
            }
        }
        let out_idx = turns.len();
        if let Some(loc_idx) = replaced_by.get(p_idx).copied().flatten()
            && let Some(loc) = local.get(loc_idx)
        {
            turns.push(loc.turn.clone());
            if let Some(reason) = loc.failure {
                failures.push((out_idx, reason));
            }
        } else {
            turns.push(p_turn.clone());
            if let Some((_, reason)) = persisted_failures.iter().rev().find(|(i, _)| *i == p_idx) {
                failures.push((out_idx, *reason));
            }
        }
    }

    for (loc_idx, loc) in local.iter().enumerate() {
        if consumed_local.get(loc_idx).copied().unwrap_or(false)
            || loc.after_persisted < persisted.len()
        {
            continue;
        }
        let out_idx = turns.len();
        turns.push(loc.turn.clone());
        if let Some(reason) = loc.failure {
            failures.push((out_idx, reason));
        }
    }

    (turns, failures)
}

/// How a single question-and-answer item is rendered in the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtsItemState {
    Waiting { queued: bool },
    Streaming { so_far: String },
    Answered { text: String },
    Incomplete { so_far: String, message_key: Key },
}

/// One item in the rendered conversation thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtsDisplayItem {
    pub place: BtsPlace,
    pub question: String,
    pub state: BtsItemState,
}

/// Consecutive turns for the same verse or frame grouped under one heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtsPlaceGroup {
    pub place: BtsPlace,
    pub items: Vec<BtsDisplayItem>,
}

/// Projects persisted turns + live in-flight flow (for `current_thread`) into grouped display items.
#[must_use]
pub fn build_display_groups(
    turns: &[BtsTurn],
    live_failures: &[(usize, BtsFailureKind)],
    flow: &AskFlow,
    current_thread: Option<&BtsThreadId>,
) -> Vec<BtsPlaceGroup> {
    let mut items: Vec<BtsDisplayItem> = turns
        .iter()
        .enumerate()
        .map(|(idx, turn)| {
            let live_reason = live_failures
                .iter()
                .rev()
                .find(|(i, _)| *i == idx)
                .map(|(_, r)| *r);
            let state = match &turn.outcome {
                BtsTurnOutcome::Asked => BtsItemState::Incomplete {
                    so_far: String::new(),
                    message_key: live_reason.map_or(keys::bts::msg::NO_ANSWER, failure_message_key),
                },
                BtsTurnOutcome::Answered { text } => BtsItemState::Answered { text: text.clone() },
                BtsTurnOutcome::Unfinished { text, why } => BtsItemState::Incomplete {
                    so_far: text.clone(),
                    message_key: live_reason
                        .map_or_else(|| unfinished_message_key(*why), failure_message_key),
                },
            };
            BtsDisplayItem {
                place: turn.place,
                question: turn.question.clone(),
                state,
            }
        })
        .collect();

    if let Some(current) = current_thread {
        match flow {
            AskFlow::Waiting {
                thread,
                place,
                question,
                queued,
                ..
            } if thread == current => {
                items.push(BtsDisplayItem {
                    place: *place,
                    question: question.clone(),
                    state: BtsItemState::Waiting { queued: *queued },
                });
            }
            AskFlow::Streaming {
                thread,
                place,
                question,
                so_far,
                ..
            } if thread == current => {
                items.push(BtsDisplayItem {
                    place: *place,
                    question: question.clone(),
                    state: BtsItemState::Streaming {
                        so_far: so_far.clone(),
                    },
                });
            }
            _ => {}
        }
    }

    let mut groups: Vec<BtsPlaceGroup> = Vec::new();
    for item in items {
        if let Some(last) = groups.last_mut()
            && last.place == item.place
        {
            last.items.push(item);
        } else {
            groups.push(BtsPlaceGroup {
                place: item.place,
                items: vec![item],
            });
        }
    }
    groups
}

#[must_use]
pub fn place_heading(place: BtsPlace) -> String {
    match place {
        BtsPlace::Verse { chapter, verse, .. } => format!("{chapter}:{verse}"),
        BtsPlace::Frame { story, frame } => t(
            keys::review::place::FRAME,
            &[("story", &story.get()), ("frame", &frame)],
        ),
    }
}

#[must_use]
pub fn place_placeholder(place: BtsPlace) -> String {
    match place {
        BtsPlace::Verse { chapter, verse, .. } => t(
            keys::bts::placeholder::VERSE,
            &[("chapter", &chapter), ("verse", &verse)],
        ),
        BtsPlace::Frame { story, frame } => t(
            keys::bts::placeholder::FRAME,
            &[("story", &story.get()), ("frame", &frame)],
        ),
    }
}

#[must_use]
pub const fn failure_message_key(reason: BtsFailureKind) -> Key {
    match reason {
        BtsFailureKind::KeyRefused => keys::bts::msg::KEY_REFUSED,
        BtsFailureKind::Busy => keys::bts::msg::BUSY,
        BtsFailureKind::Failed => keys::bts::msg::FAILED,
        BtsFailureKind::Dropped => keys::bts::msg::DROPPED,
        BtsFailureKind::Offline => keys::bts::msg::OFFLINE,
        BtsFailureKind::Unreadable => keys::bts::msg::UNREADABLE,
        BtsFailureKind::NotSetUp => keys::bts::msg::NOT_SET_UP,
    }
}

#[must_use]
pub const fn unfinished_message_key(why: BtsUnfinishedReason) -> Key {
    match why {
        BtsUnfinishedReason::Stopped => keys::bts::msg::STOPPED,
        BtsUnfinishedReason::Dropped => keys::bts::msg::DROPPED,
        BtsUnfinishedReason::Offline => keys::bts::msg::OFFLINE,
        BtsUnfinishedReason::Refused => keys::bts::msg::KEY_REFUSED,
        BtsUnfinishedReason::Failed => keys::bts::msg::FAILED,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use tc_core::BookId;

    fn titus_thread() -> BtsThreadId {
        BtsThreadId {
            project: ProjectId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            scope: BtsScope::Book {
                book: BookId::Titus,
            },
        }
    }

    fn jonah_thread() -> BtsThreadId {
        BtsThreadId {
            project: ProjectId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            scope: BtsScope::Book {
                book: BookId::Jonah,
            },
        }
    }

    fn v(verse: u16) -> BtsPlace {
        BtsPlace::verse(BookId::Titus, 1, verse).unwrap()
    }

    #[test]
    fn consent_need_covers_all_combinations() {
        assert_eq!(consent_need(false, false), ConsentNeed::InternetQuestion);
        assert_eq!(consent_need(false, true), ConsentNeed::InternetQuestion);
        assert_eq!(consent_need(true, false), ConsentNeed::FirstNotice);
        assert_eq!(consent_need(true, true), ConsentNeed::None);
    }

    #[test]
    fn inv_bts_answer_under_its_place() {
        let titus = titus_thread();
        let jonah = jonah_thread();
        let mut flow = AskFlow::Idle {
            draft: "Why does Paul say this?".to_owned(),
        };
        let (next, cmd) = step(
            flow,
            AskEvent::Send {
                thread: titus.clone(),
                place: v(3),
                internet_on: true,
                told: true,
            },
        );
        flow = next;
        assert!(matches!(cmd, BtsCommand::SendAsk { .. }));

        let (next, _) = step(
            flow,
            AskEvent::AskAccepted {
                ask: BtsAskId::new(1),
                kept: true,
            },
        );
        flow = next;
        let (next, _) = step(
            flow,
            AskEvent::Stream(BtsEvent::Piece {
                ask: BtsAskId::new(1),
                project: titus.project.clone(),
                scope: titus.scope,
                text: "Because ".to_owned(),
            }),
        );
        flow = next;

        // Moving focus to verse 7 must not move the streaming answer away from verse 3,
        // while the placeholder follows verse 7.
        let (next, cmd) = step(flow, AskEvent::PlaceChanged(v(7)));
        flow = next;
        assert_eq!(cmd, BtsCommand::None);
        assert_eq!(place_placeholder(v(7)), "Ask about verse 1:7");

        let groups = build_display_groups(&[], &[], &flow, Some(&titus));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.first().unwrap().place, v(3));

        // Switching to Jonah hides Titus's active ask from Jonah's thread.
        let jonah_groups = build_display_groups(&[], &[], &flow, Some(&jonah));
        assert!(jonah_groups.is_empty());
    }

    #[test]
    fn send_edit_needs_internet_not_now_keeps_both_questions() {
        let titus = titus_thread();
        let (flow, _) = step(
            AskFlow::Idle {
                draft: "Question A".to_owned(),
            },
            AskEvent::Send {
                thread: titus,
                place: v(1),
                internet_on: true,
                told: true,
            },
        );
        let (flow, _) = step(flow, AskEvent::EditDraft("Draft B".to_owned()));
        let (flow, _) = step(flow, AskEvent::NeedsInternet);
        let (flow, _) = step(flow, AskEvent::ConsentNotNow);
        assert!(flow.draft().contains("Question A"));
        assert!(flow.draft().contains("Draft B"));
    }

    #[test]
    fn send_edit_needs_notice_not_now_keeps_both_questions() {
        let titus = titus_thread();
        let (flow, _) = step(
            AskFlow::Idle {
                draft: "Question A".to_owned(),
            },
            AskEvent::Send {
                thread: titus,
                place: v(1),
                internet_on: true,
                told: true,
            },
        );
        let (flow, _) = step(flow, AskEvent::EditDraft("Draft B".to_owned()));
        let (flow, _) = step(flow, AskEvent::NeedsNotice);
        let (flow, _) = step(flow, AskEvent::ConsentNotNow);
        assert!(flow.draft().contains("Question A"));
        assert!(flow.draft().contains("Draft B"));
    }

    #[test]
    fn merge_thread_turns_preserves_unkept_and_rejected_turns_in_order() {
        let unkept = LocalTurn {
            after_persisted: 1,
            turn: BtsTurn {
                place: v(1),
                question: "Unkept Q?".to_owned(),
                outcome: BtsTurnOutcome::Answered {
                    text: "Unkept A".to_owned(),
                },
            },
            failure: None,
            replaces_asked: false,
        };
        let rejected = LocalTurn {
            after_persisted: 2,
            turn: BtsTurn {
                place: v(2),
                question: "Rejected Q?".to_owned(),
                outcome: BtsTurnOutcome::Asked,
            },
            failure: Some(BtsFailureKind::Busy),
            replaces_asked: false,
        };
        let p0 = BtsTurn {
            place: v(1),
            question: "P0?".to_owned(),
            outcome: BtsTurnOutcome::Answered {
                text: "A0".to_owned(),
            },
        };
        let p1 = BtsTurn {
            place: v(2),
            question: "P1?".to_owned(),
            outcome: BtsTurnOutcome::Answered {
                text: "A1".to_owned(),
            },
        };

        let (merged, failures) = merge_thread_turns(
            &[p0.clone(), p1.clone()],
            &[(0, BtsFailureKind::Failed)],
            &[unkept, rejected],
        );
        let questions: Vec<&str> = merged.iter().map(|t| t.question.as_str()).collect();
        assert_eq!(questions, vec!["P0?", "Unkept Q?", "P1?", "Rejected Q?"]);
        assert_eq!(
            failures,
            vec![(0, BtsFailureKind::Failed), (3, BtsFailureKind::Busy)]
        );

        let (empty_reload, empty_failures) = merge_thread_turns(
            &[],
            &[],
            &[LocalTurn {
                after_persisted: 0,
                turn: p0.clone(),
                failure: None,
                replaces_asked: false,
            }],
        );
        assert_eq!(empty_reload.len(), 1);
        assert!(empty_failures.is_empty());

        // A background-thread unkept turn (after_persisted: usize::MAX) before a foreground
        // turn (after_persisted: 1) must not block the foreground turn from its slot.
        let bg = LocalTurn {
            after_persisted: usize::MAX,
            turn: BtsTurn {
                place: v(1),
                question: "Bg?".to_owned(),
                outcome: BtsTurnOutcome::Answered {
                    text: "Bg A".to_owned(),
                },
            },
            failure: None,
            replaces_asked: false,
        };
        let fg = LocalTurn {
            after_persisted: 1,
            turn: BtsTurn {
                place: v(1),
                question: "Fg?".to_owned(),
                outcome: BtsTurnOutcome::Asked,
            },
            failure: Some(BtsFailureKind::Offline),
            replaces_asked: false,
        };
        let (reordered, reordered_failures) = merge_thread_turns(&[p0, p1], &[], &[bg, fg]);
        let r_questions: Vec<&str> = reordered.iter().map(|t| t.question.as_str()).collect();
        assert_eq!(r_questions, vec!["P0?", "Fg?", "P1?", "Bg?"]);
        assert_eq!(reordered_failures, vec![(1, BtsFailureKind::Offline)]);
    }

    #[test]
    fn server_restarted_reconciles_waiting_and_streaming_without_losing_questions() {
        let titus = titus_thread();

        let (w_none, _) = step(
            AskFlow::Idle {
                draft: "Not accepted yet?".to_owned(),
            },
            AskEvent::Send {
                thread: titus.clone(),
                place: v(1),
                internet_on: true,
                told: true,
            },
        );
        let (next, interrupted) = reconcile_server_restart(w_none);
        assert!(interrupted.is_none());
        assert!(!next.is_busy());
        assert_eq!(next.draft(), "Not accepted yet?");

        let (w_sent, _) = step(
            AskFlow::Idle {
                draft: "Streaming Q?".to_owned(),
            },
            AskEvent::Send {
                thread: titus.clone(),
                place: v(1),
                internet_on: true,
                told: true,
            },
        );
        let (w_acc, _) = step(
            w_sent,
            AskEvent::AskAccepted {
                ask: BtsAskId::new(7),
                kept: true,
            },
        );
        let (streaming, _) = step(
            w_acc,
            AskEvent::Stream(BtsEvent::Piece {
                ask: BtsAskId::new(7),
                project: titus.project.clone(),
                scope: titus.scope,
                text: "Partial ".to_owned(),
            }),
        );
        let (after_stream, interrupted) = reconcile_server_restart(streaming);
        assert!(!after_stream.is_busy());
        let interrupted = interrupted.unwrap();
        assert_eq!(interrupted.question, "Streaming Q?");
        assert_eq!(interrupted.so_far, "Partial ");
        assert_eq!(interrupted.kept, Some(true));

        let (after_next_send, cmd) = step(
            AskFlow::Idle {
                draft: "Next Q?".to_owned(),
            },
            AskEvent::Send {
                thread: titus,
                place: v(1),
                internet_on: true,
                told: true,
            },
        );
        assert!(after_next_send.is_in_flight());
        assert!(matches!(cmd, BtsCommand::SendAsk { .. }));
    }

    #[test]
    fn merge_thread_turns_upgrades_persisted_asked_without_duplicating() {
        let persisted_asked = BtsTurn {
            place: v(1),
            question: "Interrupted Q?".to_owned(),
            outcome: BtsTurnOutcome::Asked,
        };
        let upgraded_local = LocalTurn {
            after_persisted: usize::MAX,
            turn: BtsTurn {
                place: v(1),
                question: "Interrupted Q?".to_owned(),
                outcome: BtsTurnOutcome::Unfinished {
                    text: "Partial before crash".to_owned(),
                    why: BtsUnfinishedReason::Dropped,
                },
            },
            failure: None,
            replaces_asked: true,
        };

        let (merged, _) = merge_thread_turns(
            &[persisted_asked],
            &[],
            std::slice::from_ref(&upgraded_local),
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(
            merged.first().unwrap().outcome,
            BtsTurnOutcome::Unfinished {
                text: "Partial before crash".to_owned(),
                why: BtsUnfinishedReason::Dropped,
            }
        );

        let (when_not_on_disk, _) =
            merge_thread_turns(&[], &[], std::slice::from_ref(&upgraded_local));
        assert_eq!(when_not_on_disk.len(), 1);

        let persisted_unfinished = BtsTurn {
            place: v(1),
            question: "Interrupted Q?".to_owned(),
            outcome: BtsTurnOutcome::Unfinished {
                text: "Partial before crash".to_owned(),
                why: BtsUnfinishedReason::Stopped,
            },
        };
        let (deduped, _) = merge_thread_turns(&[persisted_unfinished], &[], &[upgraded_local]);
        assert_eq!(deduped.len(), 1);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, reason = "test code")]
mod props {
    use super::*;
    use proptest::prelude::*;
    use tc_core::BookId;

    #[derive(Debug, Clone)]
    enum GenOp {
        Edit(String),
        Send { internet_on: bool, told: bool },
        AskAgain { internet_on: bool, told: bool },
        ConsentYes,
        ConsentNotNow,
        Accept(u64),
        Reject(BtsFailureKind),
        NeedsInternet,
        NeedsNotice,
        Piece(u64, String),
        Done(u64, String),
        Stopped(u64, String),
        Stop,
        PlaceChanged(u16),
        SwitchThread(bool),
    }

    fn op_strategy() -> impl Strategy<Value = GenOp> {
        prop_oneof![
            "[a-zA-Z0-9 ?]{1,40}".prop_map(GenOp::Edit),
            (any::<bool>(), any::<bool>()).prop_map(|(i, t)| GenOp::Send {
                internet_on: i,
                told: t
            }),
            (any::<bool>(), any::<bool>()).prop_map(|(i, t)| GenOp::AskAgain {
                internet_on: i,
                told: t
            }),
            Just(GenOp::ConsentYes),
            Just(GenOp::ConsentNotNow),
            (1u64..=3).prop_map(GenOp::Accept),
            prop_oneof![
                Just(BtsFailureKind::Busy),
                Just(BtsFailureKind::Failed),
                Just(BtsFailureKind::Offline),
            ]
            .prop_map(GenOp::Reject),
            Just(GenOp::NeedsInternet),
            Just(GenOp::NeedsNotice),
            (1u64..=3, "[a-z ]{1,12}").prop_map(|(id, s)| GenOp::Piece(id, s)),
            (1u64..=3, "[a-z ]{1,12}").prop_map(|(id, s)| GenOp::Done(id, s)),
            (1u64..=3, "[a-z ]{1,12}").prop_map(|(id, s)| GenOp::Stopped(id, s)),
            Just(GenOp::Stop),
            (1u16..=16).prop_map(GenOp::PlaceChanged),
            any::<bool>().prop_map(GenOp::SwitchThread),
        ]
    }

    fn run_op(
        flow: AskFlow,
        op: GenOp,
        titus: &BtsThreadId,
        jonah: &BtsThreadId,
    ) -> (AskFlow, BtsCommand) {
        let place = BtsPlace::verse(BookId::Titus, 1, 3).unwrap();
        match op {
            GenOp::Edit(s) => step(flow, AskEvent::EditDraft(s)),
            GenOp::Send { internet_on, told } => step(
                flow,
                AskEvent::Send {
                    thread: titus.clone(),
                    place,
                    internet_on,
                    told,
                },
            ),
            GenOp::AskAgain { internet_on, told } => step(
                flow,
                AskEvent::AskAgain {
                    thread: titus.clone(),
                    place,
                    question: "Retry question?".to_owned(),
                    internet_on,
                    told,
                },
            ),
            GenOp::ConsentYes => step(flow, AskEvent::ConsentYes),
            GenOp::ConsentNotNow => step(flow, AskEvent::ConsentNotNow),
            GenOp::Accept(id) => step(
                flow,
                AskEvent::AskAccepted {
                    ask: BtsAskId::new(id),
                    kept: true,
                },
            ),
            GenOp::Reject(reason) => step(flow, AskEvent::AskRejected { reason }),
            GenOp::NeedsInternet => step(flow, AskEvent::NeedsInternet),
            GenOp::NeedsNotice => step(flow, AskEvent::NeedsNotice),
            GenOp::Piece(id, text) => step(
                flow,
                AskEvent::Stream(BtsEvent::Piece {
                    ask: BtsAskId::new(id),
                    project: titus.project.clone(),
                    scope: titus.scope,
                    text,
                }),
            ),
            GenOp::Done(id, answer) => step(
                flow,
                AskEvent::Stream(BtsEvent::Done {
                    ask: BtsAskId::new(id),
                    project: titus.project.clone(),
                    scope: titus.scope,
                    answer,
                    kept: true,
                    notice: None,
                }),
            ),
            GenOp::Stopped(id, so_far) => step(
                flow,
                AskEvent::Stream(BtsEvent::Stopped {
                    ask: BtsAskId::new(id),
                    project: titus.project.clone(),
                    scope: titus.scope,
                    so_far,
                    kept: true,
                    notice: None,
                }),
            ),
            GenOp::Stop => step(flow, AskEvent::Stop),
            GenOp::PlaceChanged(v) => step(
                flow,
                AskEvent::PlaceChanged(BtsPlace::verse(BookId::Titus, 1, v).unwrap()),
            ),
            GenOp::SwitchThread(to_jonah) => step(
                flow,
                AskEvent::ThreadChanged(if to_jonah {
                    jonah.clone()
                } else {
                    titus.clone()
                }),
            ),
        }
    }

    proptest! {
        #[test]
        fn inv_bts_question_is_kept(ops in prop::collection::vec(op_strategy(), 1..40)) {
            let titus = BtsThreadId {
                project: ProjectId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
                scope: BtsScope::Book { book: BookId::Titus },
            };
            let jonah = BtsThreadId {
                project: titus.project.clone(),
                scope: BtsScope::Book { book: BookId::Jonah },
            };
            let typed = "Keep my typed question".to_owned();
            let mut flow = AskFlow::Idle { draft: typed.clone() };
            let mut handed_to_thread = false;
            for op in ops {
                // Allow EditDraft while Waiting from the box (to exercise renewed consent),
                // but never overwrite the tracked unsubmitted draft itself.
                if matches!(op, GenOp::Edit(_))
                    && !matches!(&flow, AskFlow::Waiting { from_box: true, .. })
                {
                    continue;
                }
                if flow.is_in_flight()
                    && matches!(
                        op,
                        GenOp::Accept(_)
                            | GenOp::Reject(_)
                            | GenOp::Piece(..)
                            | GenOp::Done(..)
                            | GenOp::Stopped(..)
                    )
                {
                    handed_to_thread = true;
                }
                let (next, _) = run_op(flow, op, &titus, &jonah);
                flow = next;
                if !handed_to_thread && matches!(flow, AskFlow::Idle { .. }) {
                    prop_assert!(
                        flow.draft().contains(typed.as_str()),
                        "unsubmitted question lost from draft: {:?}",
                        flow.draft()
                    );
                }
            }
        }

        #[test]
        fn inv_bts_one_ask_at_a_time(ops in prop::collection::vec(op_strategy(), 1..40)) {
            let titus = BtsThreadId {
                project: ProjectId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
                scope: BtsScope::Book { book: BookId::Titus },
            };
            let jonah = BtsThreadId {
                project: titus.project.clone(),
                scope: BtsScope::Book { book: BookId::Jonah },
            };
            let mut flow = AskFlow::Idle { draft: "Question?".to_owned() };
            for op in ops {
                let was_in_flight = flow.is_in_flight();
                let (next, cmd) = run_op(flow, op, &titus, &jonah);
                if was_in_flight {
                    prop_assert!(
                        !matches!(cmd, BtsCommand::SendAsk { .. }),
                        "second SendAsk emitted while ask already in flight"
                    );
                }
                flow = next;
            }
        }
    }
}
