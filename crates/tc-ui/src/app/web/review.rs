//! The conflict review's actions (unit B11): tC4's `openConflictReview`, `openProjectConflicts`,
//! `showConflict`, `closeConflictReview` and `keepVersion`. The decisions are in
//! [`crate::app::review`].

use leptos::prelude::*;
use tc_api::conflicts::{
    BulkConflict, ConflictEntry, KeepChoice, Resolve, ResolveBulk, ReviewTab, Version,
};
use tc_api::endpoint::{Endpoint, Write};
use tc_api::ids::{ChangeRef, ConflictRef, RecordRef, RequestId, Scope};
use tc_api::shown::PersonLabel;
use tc_api::write::Ack;
use tc_api::{ApiError, NotSaved};
use wasm_bindgen_futures::spawn_local;

use super::app_ctx::Actions;
use super::js;
use super::question::{self, Question};
use crate::app::client::CallError;
use crate::app::review::{
    AfterKeep, KeepReply, Press, ReviewState, SeenTokens, VersionEdit, keep_reply, picks_of,
    place_label,
};
use crate::app::shell::Editing;

thread_local! {
    /// Whether to discard an unkept inline edit in Review conflicts (#1014): Stay, or Leave.
    static REVIEW_EDIT_LEAVE: Question = const { Question::new() };
}

fn kept(ack: Ack) -> KeepReply {
    KeepReply::Kept {
        disk_warning: ack.disk_warning,
    }
}

impl Actions {
    fn update_review(&self, patch: impl FnOnce(&mut ReviewState)) {
        self.s().review.try_update(|r| {
            if let Some(r) = r {
                patch(r);
            }
        });
    }

    fn review_busy(&self) -> bool {
        self.s()
            .review
            .with_untracked(|r| r.as_ref().is_some_and(|r| r.keep.busy()))
    }

    pub(super) fn review_edit_dirty(&self) -> bool {
        self.s()
            .review
            .with_untracked(|r| r.as_ref().is_some_and(ReviewState::has_unsaved_edit))
    }

    /// Before leaving an unkept inline edit in Review conflicts (#1014): Stay keeps the typed
    /// text and writes nothing; Leave without keeping lets the caller discard it.
    pub(super) async fn review_edit_may_go(&self) -> bool {
        if !self.review_edit_dirty() {
            return true;
        }
        let answer = REVIEW_EDIT_LEAVE.with(Question::open);
        self.s().review_leave_ask.try_set(true);
        let go = question::answered(answer).await;
        self.s()
            .review_leave_ask
            .try_set(REVIEW_EDIT_LEAVE.with(Question::is_open));
        go
    }

    pub fn answer_review_edit_leave(&self, discard: bool) {
        REVIEW_EDIT_LEAVE.with(|a| a.answer(discard));
    }

    fn after_review_edit(&self, go: impl FnOnce(&Self) + 'static) {
        if !self.review_edit_dirty() {
            go(self);
            return;
        }
        let this = self.clone();
        spawn_local(async move {
            if this.review_edit_may_go().await {
                go(&this);
            }
        });
    }

    /// tC4 `openConflictReview`: the review of `tab` at `conflict`, or at its first. Never over
    /// an open editing card: its text lives in the card (tC4 bench P1); the entries are off
    /// while one is open.
    pub fn open_review(&self, tab: ReviewTab, conflict: Option<ConflictRef>) {
        let s = self.s();
        if s.editing.with_untracked(Editing::is_open) || s.project.with_untracked(Option::is_none) {
            return;
        }
        self.after_review_edit(move |this| {
            this.s()
                .review
                .try_set(Some(ReviewState::at(tab, conflict)));
        });
    }

    /// A Home card's chip and the sync toast's Review (tC4 `openProjectConflicts`): the project
    /// opens in Translate at `book`, the book of its first conflict, then the review. The toast
    /// closes once the review is open, so a failed open keeps its links (#724).
    pub fn open_project_conflicts(
        &self,
        project: tc_api::ids::ProjectRef,
        book: Option<tc_core::BookId>,
        tab: ReviewTab,
    ) {
        self.open_for_review(project, book, tab);
    }

    /// Back (tC4 `closeConflictReview`): the conflicts that are open stay listed, and nothing
    /// is written. Asks first if an edited version card has unkept changes (#1014).
    pub fn close_review(&self) {
        if self.review_busy() {
            return;
        }
        self.after_review_edit(|this| {
            this.s().review.try_set(None);
        });
    }

    /// Previous, Next (tC4 `showConflict`). Asks first if an edited version card has unkept
    /// changes (#1014).
    pub fn show_conflict(&self, conflict: ConflictRef, position: usize) {
        if self.review_busy() {
            return;
        }
        self.after_review_edit(move |this| {
            this.update_review(|r| {
                r.show(conflict, position);
                r.keep.dismiss();
            });
        });
    }

    pub fn choose_review_tab(&self, tab: ReviewTab) {
        if self.review_busy() {
            return;
        }
        self.after_review_edit(move |this| {
            this.update_review(|r| r.choose_tab(tab));
        });
    }

    /// A click on a version: the others fade.
    pub fn select_version(&self, change: ChangeRef) {
        if self.review_busy() {
            return;
        }
        self.update_review(|r| r.select(change));
    }

    pub fn cancel_selection(&self) {
        self.update_review(ReviewState::clear_pick);
    }

    /// Opens the inline editor on `version` (#1014); asks first if another card has unkept edits.
    pub fn start_edit_version(&self, entry: ConflictEntry, version: Version) {
        if self.review_busy() {
            return;
        }
        let Some(initial) = version.editable.clone() else {
            return;
        };
        let already = self
            .s()
            .review
            .with_untracked(|r| r.as_ref().is_some_and(|r| r.is_editing(&version.change)));
        if already {
            return;
        }
        let edit = VersionEdit {
            conflict: entry.conflict,
            record: entry.record,
            version,
            reference: place_label(&entry.place),
            tokens: SeenTokens::AtOpen(entry.review),
            text: initial.clone(),
            initial,
        };
        self.after_review_edit(move |this| {
            this.update_review(|r| {
                r.start_edit(edit);
                r.keep.dismiss();
            });
        });
    }

    pub fn set_edit_text(&self, text: String) {
        self.update_review(|r| r.set_edit_text(text));
    }

    /// Explicit Cancel inside the editing card (#1014): puts the card back and writes nothing.
    pub fn cancel_edit_version(&self) {
        if self.review_busy() {
            return;
        }
        self.update_review(|r| {
            r.clear_pick();
            r.keep.dismiss();
        });
    }

    pub fn toggle_history(&self, record: RecordRef) {
        self.update_review(|r| {
            r.history = if r.history.as_ref() == Some(&record) {
                None
            } else {
                Some(record)
            };
        });
    }

    /// One path for every press of the review (INV-ONE-RESOLVE-PER-PRESS): the press goes
    /// through [`crate::app::review::KeepPhase`], which gives it a request only while none
    /// is in flight and the same request again after a lost reply, whose first reply the
    /// server gives again (A-27). `build` makes the request; `reply` reads its answer.
    fn send<E: Write + Endpoint + 'static>(
        &self,
        press: Press,
        position: Option<usize>,
        build: impl FnOnce(Scope, RequestId) -> E,
        reply: impl FnOnce(E::Ok) -> KeepReply + 'static,
    ) {
        let s = self.s();
        let Some(project) = s.project.get_untracked() else {
            return;
        };
        let mut request = None;
        self.update_review(|r| {
            request = r.keep.press(&press, js::random_request_id);
            if let (Some(_), Some(position)) = (request, position) {
                r.position = position;
            }
        });
        let Some(request) = request else {
            return;
        };
        let req = build(project.at, request);
        let this = self.clone();
        spawn_local(async move {
            let answer = this.runtime().api().call(&req).await;
            let kept_it = answer.is_ok();
            let look_again = matches!(
                &answer,
                Err(CallError::Api(ApiError::NotSaved(NotSaved::LookAgain)))
            );
            let reply = keep_reply(answer.into(), reply);
            let after = if kept_it {
                AfterKeep::ClearPick
            } else if look_again {
                AfterKeep::MarkEditStale
            } else {
                AfterKeep::LeavePick
            };
            this.update_review(|r| r.answer(request, reply, after));
        });
    }

    /// A choice on `entry` (tC4 `keepVersion` for *Keep this version*): one resolution over
    /// every version the entry showed. The review stays at its place and shows the conflict
    /// now there.
    fn choose(&self, entry: &ConflictEntry, position: usize, choice: KeepChoice) {
        let (conflict, review) = (entry.conflict.clone(), entry.review.clone());
        self.send(
            Press::Keep {
                conflict: conflict.clone(),
                choice: choice.clone(),
            },
            Some(position),
            move |at, request| Resolve {
                at,
                request,
                conflict,
                review,
                choice,
            },
            kept,
        );
    }

    /// Keep this version: the version clicked.
    pub fn keep_version(&self, entry: ConflictEntry, position: usize) {
        let Some(change) = self
            .s()
            .review
            .with_untracked(|r| r.as_ref().and_then(|r| r.selected().cloned()))
        else {
            return;
        };
        self.choose(&entry, position, KeepChoice::Candidate { change });
    }

    /// Keep this version from an inline edited card (#1014). Uses the review tokens captured
    /// when editing started until a `LookAgain` refusal marks them stale, so a sync arriving
    /// while typing is never silently overwritten.
    pub fn keep_edited_version(&self, current: Option<(ConflictEntry, usize)>) {
        if self.review_busy() {
            return;
        }
        let Some(edit) = self
            .s()
            .review
            .with_untracked(|r| r.as_ref().and_then(|r| r.editing().cloned()))
        else {
            return;
        };
        let choice = edit.keep_choice_for(current.as_ref().map(|(e, _)| e));
        let (conflict, review, position) = match &edit.tokens {
            SeenTokens::AtOpen(tokens) => (
                edit.conflict.clone(),
                tokens.clone(),
                current
                    .as_ref()
                    .filter(|(e, _)| e.record == edit.record)
                    .map(|(_, p)| *p),
            ),
            SeenTokens::NeedsRefresh(stale_tokens) => match current {
                Some((entry, pos)) if entry.record == edit.record => {
                    (entry.conflict, entry.review, Some(pos))
                }
                _ => (edit.conflict.clone(), stale_tokens.clone(), None),
            },
        };
        self.send(
            Press::Keep {
                conflict: conflict.clone(),
                choice: choice.clone(),
            },
            position,
            move |at, request| Resolve {
                at,
                request,
                conflict,
                review,
                choice,
            },
            kept,
        );
    }

    /// *Keep Maria's passage*: her side's versions, every record of the passage.
    pub fn keep_passage(&self, entry: ConflictEntry, position: usize, person: &PersonLabel) {
        let picks = picks_of(&entry, person);
        if picks.is_empty() {
            return;
        }
        self.choose(&entry, position, KeepChoice::Passage { picks });
    }

    /// *Keep the joined verses*, with the version clicked as the span picked, if any.
    pub fn keep_joined(&self, entry: ConflictEntry, position: usize) {
        let picks = self.picked();
        self.choose(&entry, position, KeepChoice::Joined { picks });
    }

    /// *Keep the verses separate*, with the version clicked as the text picked, if any.
    pub fn keep_separate(&self, entry: ConflictEntry, position: usize) {
        let picks = self.picked();
        self.choose(&entry, position, KeepChoice::Separate { picks });
    }

    fn picked(&self) -> Vec<ChangeRef> {
        self.s()
            .review
            .with_untracked(|r| r.as_ref().and_then(|r| r.selected().cloned()))
            .into_iter()
            .collect()
    }

    /// *Restore this version* (#78): the old version kept over every version of its record;
    /// the others stay in History.
    pub fn restore_version(&self, entry: ConflictEntry, position: usize, from: ChangeRef) {
        if self.review_busy() {
            return;
        }
        self.after_review_edit(move |this| {
            this.update_review(ReviewState::clear_editing);
            this.choose(&entry, position, KeepChoice::Restore { from });
        });
    }

    /// *Keep all of Maria's* over every conflict the tab lists: the reply says how many
    /// were left for a choice of their own.
    pub fn keep_all(&self, person: &PersonLabel, entries: Vec<ConflictEntry>) {
        if self.review_busy() {
            return;
        }
        let person = person.clone();
        self.after_review_edit(move |this| {
            if this.review_busy() {
                return;
            }
            this.update_review(ReviewState::clear_editing);
            let label = person.clone();
            let who = person.who;
            let sent = u32::try_from(entries.len()).unwrap_or(u32::MAX);
            this.send(
                Press::KeepAll {
                    person: who.clone(),
                },
                None,
                move |at, request| ResolveBulk {
                    at,
                    request,
                    person: who,
                    conflicts: entries
                        .into_iter()
                        .map(|e| BulkConflict {
                            conflict: e.conflict,
                            review: e.review,
                        })
                        .collect(),
                },
                move |kept| {
                    let left = u32::try_from(kept.left.len()).unwrap_or(u32::MAX);
                    KeepReply::KeptAll {
                        person: label,
                        kept: sent.saturating_sub(left),
                        sent,
                        disk_warning: kept.ack.disk_warning,
                    }
                },
            );
        });
    }
}
