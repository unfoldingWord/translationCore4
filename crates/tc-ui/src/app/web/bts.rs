//! Browser state and API actions for the BT Servant helps tab (J33, #1116).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use leptos::prelude::*;
use tc_api::ApiError;
use tc_api::bts::{
    Ask, BtsAskId, BtsEvent, BtsFailureKind, BtsPlace, BtsQuestion, BtsScope, BtsTurn,
    BtsTurnOutcome, BtsUnfinishedReason, Clear, Stop, ThreadNotice, ThreadQuery,
};
use tc_api::ids::{ProjectId, Scope};
use tc_api::refusal::{BtsRefusal, Refusal};
use wasm_bindgen_futures::spawn_local;

use super::app_ctx::{Actions, NetEnd};
use super::js;
use crate::app::bts::{
    AskEvent, AskFlow, BtsCommand, BtsThreadId, InterruptedAsk, LocalTurn,
    reconcile_server_restart, step,
};
use crate::app::internet::Pending;

#[derive(Clone)]
pub struct BtsState {
    pub flow: ArcRwSignal<AskFlow>,
    pub thread_id: ArcRwSignal<Option<BtsThreadId>>,
    pub persisted_turns: ArcRwSignal<Vec<BtsTurn>>,
    pub persisted_failures: ArcRwSignal<Vec<(usize, BtsFailureKind)>>,
    pub local_turns: ArcRwSignal<HashMap<BtsThreadId, Vec<LocalTurn>>>,
    pub notice: ArcRwSignal<Option<ThreadNotice>>,
    pub loading: ArcRwSignal<bool>,
    pub clear_confirm: ArcRwSignal<bool>,
    pub not_kept_notice: ArcRwSignal<bool>,
    turns_seq: Arc<AtomicU64>,
    flow_seq: Arc<AtomicU64>,
}

struct CompletedTurn {
    thread: BtsThreadId,
    turn: BtsTurn,
    reason: Option<BtsFailureKind>,
    kept: bool,
    notice: Option<ThreadNotice>,
}

impl Default for BtsState {
    fn default() -> Self {
        Self::new()
    }
}

impl BtsState {
    pub fn new() -> Self {
        Self {
            flow: ArcRwSignal::new(AskFlow::default()),
            thread_id: ArcRwSignal::new(None),
            persisted_turns: ArcRwSignal::new(Vec::new()),
            persisted_failures: ArcRwSignal::new(Vec::new()),
            local_turns: ArcRwSignal::new(HashMap::new()),
            notice: ArcRwSignal::new(None),
            loading: ArcRwSignal::new(false),
            clear_confirm: ArcRwSignal::new(false),
            not_kept_notice: ArcRwSignal::new(false),
            turns_seq: Arc::new(AtomicU64::new(0)),
            flow_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    fn bump_flow(&self) {
        self.flow_seq.fetch_add(1, Ordering::Relaxed);
    }

    fn bump_turns(&self) {
        self.turns_seq.fetch_add(1, Ordering::Relaxed);
    }

    fn push_local_turn(
        &self,
        thread: BtsThreadId,
        turn: BtsTurn,
        failure: Option<BtsFailureKind>,
        replaces_asked: bool,
    ) {
        let same_thread = self
            .thread_id
            .with_untracked(|t| t.as_ref() == Some(&thread));
        let after_persisted = if same_thread {
            self.persisted_turns.with_untracked(Vec::len)
        } else {
            usize::MAX
        };
        self.local_turns.update(|map| {
            map.entry(thread).or_default().push(LocalTurn {
                after_persisted,
                turn,
                failure,
                replaces_asked,
            });
        });
    }

    pub fn on_event(&self, ev: &BtsEvent) {
        let ev_thread = event_thread(ev);
        if ev_thread
            .as_ref()
            .is_some_and(|t| self.thread_id.with_untracked(|cur| cur.as_ref() == Some(t)))
        {
            self.bump_flow();
            if matches!(
                ev,
                BtsEvent::Done { .. }
                    | BtsEvent::Stopped { .. }
                    | BtsEvent::Failed { .. }
                    | BtsEvent::Cleared { .. }
            ) {
                self.bump_turns();
            }
        }

        let mut completed_turn: Option<CompletedTurn> = None;

        self.flow.update(|flow| {
            let prev = std::mem::take(flow);
            let (next, _) = step(prev, AskEvent::Stream(ev.clone()));
            match (&next, ev) {
                (
                    AskFlow::Done {
                        thread,
                        place,
                        question,
                        answer,
                        kept,
                        ..
                    },
                    BtsEvent::Done { notice, .. },
                ) => {
                    completed_turn = Some(CompletedTurn {
                        thread: thread.clone(),
                        turn: BtsTurn {
                            place: *place,
                            question: question.clone(),
                            outcome: BtsTurnOutcome::Answered {
                                text: answer.clone(),
                            },
                        },
                        reason: None,
                        kept: *kept,
                        notice: *notice,
                    });
                }
                (
                    AskFlow::Stopped {
                        thread,
                        place,
                        question,
                        so_far,
                        kept,
                        ..
                    },
                    BtsEvent::Stopped { notice, .. },
                ) => {
                    completed_turn = Some(CompletedTurn {
                        thread: thread.clone(),
                        turn: BtsTurn {
                            place: *place,
                            question: question.clone(),
                            outcome: BtsTurnOutcome::Unfinished {
                                text: so_far.clone(),
                                why: BtsUnfinishedReason::Stopped,
                            },
                        },
                        reason: None,
                        kept: *kept,
                        notice: *notice,
                    });
                }
                (
                    AskFlow::Failed {
                        thread,
                        place,
                        question,
                        so_far,
                        reason,
                        kept,
                        ..
                    },
                    BtsEvent::Failed { notice, .. },
                ) => {
                    completed_turn = Some(CompletedTurn {
                        thread: thread.clone(),
                        turn: BtsTurn {
                            place: *place,
                            question: question.clone(),
                            outcome: BtsTurnOutcome::Unfinished {
                                text: so_far.clone(),
                                why: failure_to_unfinished(*reason),
                            },
                        },
                        reason: Some(*reason),
                        kept: *kept,
                        notice: *notice,
                    });
                }
                _ => {}
            }
            *flow = next;
        });

        if let Some(CompletedTurn {
            thread,
            turn,
            reason,
            kept,
            notice,
        }) = completed_turn
        {
            let is_current = self
                .thread_id
                .with_untracked(|t| t.as_ref() == Some(&thread));
            if kept {
                if is_current {
                    let mut idx = 0usize;
                    self.persisted_turns.update(|turns| {
                        idx = turns.len();
                        turns.push(turn);
                    });
                    if let Some(reason) = reason {
                        self.persisted_failures
                            .update(|list| list.push((idx, reason)));
                    }
                }
            } else {
                self.push_local_turn(thread, turn, reason, false);
                if is_current {
                    self.not_kept_notice.set(true);
                }
            }
            if is_current && let Some(notice) = notice {
                self.notice.set(Some(notice));
            }
        }

        if let BtsEvent::Cleared { project, scope } = ev {
            let cleared = BtsThreadId {
                project: project.clone(),
                scope: *scope,
            };
            self.local_turns.update(|map| {
                map.remove(&cleared);
            });
            if self
                .thread_id
                .with_untracked(|t| t.as_ref() == Some(&cleared))
            {
                self.persisted_turns.set(Vec::new());
                self.persisted_failures.set(Vec::new());
                self.notice.set(None);
                self.not_kept_notice.set(false);
            }
        }
    }
}

fn event_thread(ev: &BtsEvent) -> Option<BtsThreadId> {
    match ev {
        BtsEvent::NoticeAccepted => None,
        BtsEvent::Queued { project, scope, .. }
        | BtsEvent::Working { project, scope, .. }
        | BtsEvent::Piece { project, scope, .. }
        | BtsEvent::Done { project, scope, .. }
        | BtsEvent::Stopped { project, scope, .. }
        | BtsEvent::Failed { project, scope, .. }
        | BtsEvent::Cleared { project, scope } => Some(BtsThreadId {
            project: project.clone(),
            scope: *scope,
        }),
    }
}

fn failure_to_unfinished(reason: BtsFailureKind) -> BtsUnfinishedReason {
    match reason {
        BtsFailureKind::KeyRefused | BtsFailureKind::NotSetUp => BtsUnfinishedReason::Refused,
        BtsFailureKind::Offline => BtsUnfinishedReason::Offline,
        BtsFailureKind::Dropped => BtsUnfinishedReason::Dropped,
        BtsFailureKind::Busy | BtsFailureKind::Failed | BtsFailureKind::Unreadable => {
            BtsUnfinishedReason::Failed
        }
    }
}

impl Actions {
    pub fn bts_load_thread(&self, at: Scope, project: ProjectId, scope: BtsScope) {
        let next_thread = BtsThreadId {
            project: project.clone(),
            scope,
        };
        let bts = self.s().bts.clone();
        let changed = bts
            .thread_id
            .with_untracked(|t| t.as_ref() != Some(&next_thread));
        if changed {
            bts.thread_id.set(Some(next_thread.clone()));
            bts.persisted_turns.set(Vec::new());
            bts.persisted_failures.set(Vec::new());
            bts.notice.set(None);
            bts.not_kept_notice.set(false);
            bts.clear_confirm.set(false);
            let cmd = self.bts_step(AskEvent::ThreadChanged(next_thread.clone()));
            self.run_bts_command(at.clone(), cmd);
        }
        let turns_seq_before = bts.turns_seq.load(Ordering::Relaxed);
        let flow_seq_before = bts.flow_seq.load(Ordering::Relaxed);
        bts.loading.set(true);
        let this = self.clone();
        spawn_local(async move {
            let res = this
                .runtime()
                .api()
                .call(&ThreadQuery {
                    at: at.clone(),
                    scope,
                })
                .await;
            let bts = &this.s().bts;
            bts.loading.set(false);
            let Ok(view) = res else {
                return;
            };
            this.s().server.bts.set(view.status);
            if bts
                .thread_id
                .with_untracked(|t| t.as_ref() != Some(&next_thread))
            {
                return;
            }
            let active_for_thread = view.active.filter(|active| {
                active.project == next_thread.project && active.scope == next_thread.scope
            });
            let mut had_persisted_asked = false;
            if bts.turns_seq.load(Ordering::Relaxed) == turns_seq_before {
                let mut loaded_turns = view.turns;
                if let Some(active) = active_for_thread.as_ref()
                    && loaded_turns.last().is_some_and(|t| {
                        matches!(t.outcome, BtsTurnOutcome::Asked)
                            && t.place == active.place
                            && t.question == active.question
                    })
                {
                    loaded_turns.pop();
                    had_persisted_asked = true;
                }
                let len = loaded_turns.len();
                bts.persisted_turns.set(loaded_turns);
                bts.persisted_failures
                    .update(|list| list.retain(|(i, _)| *i < len));
                bts.notice.set(view.notice);
            }
            if bts.flow_seq.load(Ordering::Relaxed) == flow_seq_before
                && let Some(active) = active_for_thread
            {
                bts.flow.update(|flow| {
                    let same_ask = match flow {
                        AskFlow::Waiting { ask: Some(id), .. }
                        | AskFlow::Streaming { ask: id, .. } => *id == active.ask,
                        _ => false,
                    };
                    if !same_ask {
                        let draft = std::mem::take(flow).draft().to_owned();
                        *flow = if active.so_far.is_empty() {
                            AskFlow::Waiting {
                                draft,
                                ask: Some(active.ask),
                                thread: next_thread.clone(),
                                place: active.place,
                                question: active.question,
                                queued: active.queued,
                                from_box: false,
                                kept: Some(had_persisted_asked),
                            }
                        } else {
                            AskFlow::Streaming {
                                draft,
                                ask: active.ask,
                                thread: next_thread.clone(),
                                place: active.place,
                                question: active.question,
                                so_far: active.so_far,
                                kept: Some(had_persisted_asked),
                            }
                        };
                    }
                });
            }
        });
    }

    pub fn bts_edit_draft(&self, text: String) {
        let _ = self.bts_step(AskEvent::EditDraft(text));
    }

    pub fn bts_send(&self, at: Scope, project: ProjectId, place: BtsPlace) {
        let internet_on = self.s().server.internet.get_untracked();
        let told = self.s().server.bts.get_untracked().told;
        let thread = BtsThreadId {
            project,
            scope: place.scope(),
        };
        let cmd = self.bts_step(AskEvent::Send {
            thread,
            place,
            internet_on,
            told,
        });
        self.run_bts_command(at, cmd);
    }

    pub fn bts_ask_again(&self, at: Scope, project: ProjectId, place: BtsPlace, question: String) {
        let internet_on = self.s().server.internet.get_untracked();
        let told = self.s().server.bts.get_untracked().told;
        let thread = BtsThreadId {
            project,
            scope: place.scope(),
        };
        let cmd = self.bts_step(AskEvent::AskAgain {
            thread,
            place,
            question,
            internet_on,
            told,
        });
        self.run_bts_command(at, cmd);
    }

    pub fn bts_consent_yes(&self) {
        let Some(project) = self.s().project.get_untracked() else {
            return;
        };
        let cmd = self.bts_step(AskEvent::ConsentYes);
        self.run_bts_command(project.at, cmd);
    }

    pub fn bts_consent_not_now(&self) {
        let _ = self.bts_step(AskEvent::ConsentNotNow);
    }

    pub(super) fn bts_internet_confirmed(&self) {
        self.bts_consent_yes();
    }

    pub fn bts_stop(&self) {
        let cmd = self.bts_step(AskEvent::Stop);
        if let BtsCommand::Stop(ask) = cmd {
            self.send_bts_stop(ask);
        }
    }

    pub fn bts_open_clear(&self) {
        self.s().bts.clear_confirm.set(true);
    }

    pub fn bts_cancel_clear(&self) {
        self.s().bts.clear_confirm.set(false);
    }

    pub fn bts_confirm_clear(&self, at: Scope, project: ProjectId, scope: BtsScope) {
        let bts = &self.s().bts;
        bts.clear_confirm.set(false);
        let this = self.clone();
        spawn_local(async move {
            let req = Clear {
                at,
                request: js::random_request_id(),
                scope,
            };
            if let Ok(view) = this.runtime().api().call(&req).await
                && view.cleared
            {
                let thread = BtsThreadId { project, scope };
                let _ = this.bts_step(AskEvent::Cleared(thread.clone()));
                let bts = &this.s().bts;
                bts.bump_turns();
                bts.local_turns.update(|map| {
                    map.remove(&thread);
                });
                if bts
                    .thread_id
                    .with_untracked(|t| t.as_ref() == Some(&thread))
                {
                    bts.persisted_turns.set(Vec::new());
                    bts.persisted_failures.set(Vec::new());
                    bts.notice.set(None);
                    bts.not_kept_notice.set(false);
                }
            }
        });
    }

    /// Cancels an active BT Servant ask when leaving a book, story, or project.
    pub(super) fn bts_stop_for_navigation(&self) {
        let cmd = self.bts_step(AskEvent::StoryChanged);
        if let BtsCommand::Stop(ask) = cmd {
            self.send_bts_stop(ask);
        }
    }

    /// Reconciles any in-flight BT Servant ask after the server restarts while the page stays
    /// open: the old server's terminal event will never arrive, so the composer returns to `Idle`
    /// and any accepted ask is kept locally (or upgraded over its persisted `Asked` turn).
    pub(super) fn bts_reconcile_after_restart(&self) {
        let bts = &self.s().bts;
        bts.bump_flow();
        let mut interrupted: Option<InterruptedAsk> = None;
        bts.flow.update(|flow| {
            let prev = std::mem::take(flow);
            let (next, out) = reconcile_server_restart(prev);
            *flow = next;
            interrupted = out;
        });
        if let Some(interrupted) = interrupted {
            if interrupted.kept == Some(true) && interrupted.so_far.is_empty() {
                return;
            }
            let outcome = if interrupted.so_far.is_empty() {
                BtsTurnOutcome::Asked
            } else {
                BtsTurnOutcome::Unfinished {
                    text: interrupted.so_far,
                    why: BtsUnfinishedReason::Dropped,
                }
            };
            bts.push_local_turn(
                interrupted.thread,
                BtsTurn {
                    place: interrupted.place,
                    question: interrupted.question,
                    outcome,
                },
                None,
                interrupted.kept != Some(false),
            );
        }
    }

    fn bts_step(&self, event: AskEvent) -> BtsCommand {
        let mut out = BtsCommand::None;
        let bts = &self.s().bts;
        bts.bump_flow();
        bts.flow.update(|flow| {
            let prev = std::mem::take(flow);
            let (next, cmd) = step(prev, event);
            *flow = next;
            out = cmd;
        });
        out
    }

    fn run_bts_command(&self, at: Scope, cmd: BtsCommand) {
        match cmd {
            BtsCommand::None => {}
            BtsCommand::AskInternet => self.internet_task(Pending::BtServant),
            BtsCommand::SendAsk {
                thread,
                place,
                question,
                told,
            } => self.send_bts_ask(at, thread, place, question, told),
            BtsCommand::Stop(ask) => self.send_bts_stop(ask),
        }
    }

    fn send_bts_ask(
        &self,
        at: Scope,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        told: bool,
    ) {
        let Ok(parsed) = BtsQuestion::parse(&question) else {
            return;
        };
        let instance_before = self.s().server.instance.get_untracked();
        let this = self.clone();
        spawn_local(async move {
            let req = Ask {
                at,
                request: js::random_request_id(),
                place,
                question: parsed,
                told,
            };
            let end = this.run_net(Pending::BtServant, &req).await;
            if this.s().server.instance.get_untracked() != instance_before {
                return;
            }
            match end {
                NetEnd::Ok(started) => {
                    if !started.kept {
                        this.s().bts.not_kept_notice.set(true);
                    }
                    if let Some(notice) = started.notice {
                        this.s().bts.notice.set(Some(notice));
                    }
                    let _ = this.bts_step(AskEvent::AskAccepted {
                        ask: started.ask,
                        kept: started.kept,
                    });
                }
                NetEnd::Asked => {
                    let _ = this.bts_step(AskEvent::NeedsInternet);
                }
                NetEnd::Failed(ApiError::Refused(Refusal::Bts(refusal))) => match refusal {
                    BtsRefusal::NeedsNotice => {
                        let _ = this.bts_step(AskEvent::NeedsNotice);
                    }
                    BtsRefusal::NotSetUp => {
                        let _ = this.bts_step(AskEvent::AskRejected {
                            reason: BtsFailureKind::NotSetUp,
                        });
                        this.push_rejected_turn(thread, place, question, BtsFailureKind::NotSetUp);
                    }
                    BtsRefusal::Busy => {
                        let _ = this.bts_step(AskEvent::AskRejected {
                            reason: BtsFailureKind::Busy,
                        });
                        this.push_rejected_turn(thread, place, question, BtsFailureKind::Busy);
                    }
                    BtsRefusal::StoriesDisabled | BtsRefusal::WrongProjectKind => {
                        let _ = this.bts_step(AskEvent::AskRejected {
                            reason: BtsFailureKind::Failed,
                        });
                        this.push_rejected_turn(thread, place, question, BtsFailureKind::Failed);
                    }
                    BtsRefusal::ClearFailed { .. } => {}
                },
                NetEnd::Failed(_) | NetEnd::Transport(_) | NetEnd::Dropped => {
                    let _ = this.bts_step(AskEvent::AskRejected {
                        reason: BtsFailureKind::Failed,
                    });
                    this.push_rejected_turn(thread, place, question, BtsFailureKind::Failed);
                }
            }
        });
    }

    fn push_rejected_turn(
        &self,
        thread: BtsThreadId,
        place: BtsPlace,
        question: String,
        reason: BtsFailureKind,
    ) {
        self.s().bts.push_local_turn(
            thread,
            BtsTurn {
                place,
                question,
                outcome: BtsTurnOutcome::Asked,
            },
            Some(reason),
            false,
        );
    }

    fn send_bts_stop(&self, ask: Option<BtsAskId>) {
        let this = self.clone();
        spawn_local(async move {
            let _ = this
                .runtime()
                .api()
                .call(&Stop {
                    request: js::random_request_id(),
                    ask,
                })
                .await;
        });
    }
}
