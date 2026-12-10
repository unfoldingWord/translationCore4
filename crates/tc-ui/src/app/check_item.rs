//! The check detail's decisions (unit B5b; tC4 `Check.jsx`'s `TargetWords`, `CheckDetail` and
//! `CheckMarks`), pure and tested on the host.
//!
//! - **The target words** are a roving line of words (#42, #737): Left and Right move between
//!   them in the order they are drawn (reversed in a right-to-left translation), Shift with an
//!   arrow selects as a word processor does, Space or Enter toggles the word alone, and a press
//!   and a drag selects whole words as the pointer passes. [`WordNav`] holds the caret, the
//!   Shift run and the drag, and answers each event with the selection it makes.
//! - **The selected words** are a state machine, [`CheckWords`] (#853): the screen shows the
//!   words the check has stored, or the person's unsaved change of them, or the words a mark
//!   is saving. While a mark or a restore is being saved the person can change nothing.
//! - **The comment** is a save-machine field of its own kind: it saves on Done and on leaving
//!   the item while its editor is open (A-10); its place names the check, so the writer can
//!   rebuild the request from the buffer entry alone.
//! - **Item navigation** (#726) steps through the list's own order, as tC4's `activeIndex` does.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::task::{Poll, Waker};

use tc_api::check::{CheckItemView, CheckListRef, CheckPlace, CheckUnit, DecideEdit, Tool};
use tc_api::model::selection::{drag_range, toggle};
use tc_api::token::ShownToken;
use tc_api::write::ReadOnlyReason;
use tc_api::{ApiError, NotSaved};

use crate::app::client::CallError;

// ---- Item navigation ----------------------------------------------------------------------

/// The checks Previous and Next lead to, and whether each can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemNav {
    pub prev: Option<u32>,
    pub next: Option<u32>,
}

/// tC4's `canPrev` and `canNext`: the neighbours of check `active` in a list of `total`.
pub fn item_nav(active: u32, total: u32) -> ItemNav {
    ItemNav {
        prev: active.checked_sub(1),
        next: (active + 1 < total).then_some(active + 1),
    }
}

// ---- The selected words -------------------------------------------------------------------

/// Mark valid: the tapped words, or "nothing to select" when there are none (tC4's `markValid`).
pub fn valid_edit(selection: &BTreeSet<u32>) -> DecideEdit {
    DecideEdit::Valid {
        words: selection.iter().copied().collect(),
    }
}

/// The name of one write of the page, so its reply ends that write and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteId(u32);

/// What happens to the shown check's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordsEvent<'a> {
    /// Another check shows, with the words it has stored; or none shows, with none.
    Shown(BTreeSet<u32>),
    /// A read of the shown check landed. `same_text` is false when the verse's words changed:
    /// the person's unsaved words pointed into the old text, so they go.
    Read {
        stored: BTreeSet<u32>,
        same_text: bool,
    },
    /// A read of the shown check failed, so no read is on its way.
    ReadFailed,
    /// The person's words on the line now, during a gesture and at its end.
    Selected(BTreeSet<u32>),
    /// A decision write leaves for the server.
    Sent(&'a DecideEdit),
    /// *Restore this version* was pressed.
    Restore,
    /// A write was answered: saved, or not.
    Replied { id: WriteId, saved: bool },
    /// The person chose Leave without them.
    Dropped,
}

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stepped {
    /// The event was taken, and nothing leaves for the server because of it.
    Done,
    /// A write of the words leaves for the server under this name; its reply names it.
    Send(WriteId),
    /// The phase does not take this act. Nothing changed, and nothing is sent.
    Refused,
}

/// Where the shown check's words stand. One of these at a time: the person's change and a save
/// on its way cannot both be open, so no act of the person can cross a save (owner,
/// 2026-11-10).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Phase {
    /// The screen shows the words the check has stored, and follows every read.
    #[default]
    Stored,
    /// The person changed the words, and no mark has saved them. No read or reply touches
    /// them. Never equal to the stored words.
    Edited(BTreeSet<u32>),
    /// A mark is being saved. The words, the marks, Previous and Next are off.
    Marking {
        write: WriteId,
        /// The words the mark stores: Mark valid the ones on screen, Mark invalid none. To do
        /// stores none of its own and leaves the check's.
        sets: Option<BTreeSet<u32>>,
        /// The person's change the mark answers for: theirs again if it is not saved.
        kept: Option<BTreeSet<u32>>,
    },
    /// A restore from History is being saved.
    Restoring {
        write: WriteId,
        kept: Option<BTreeSet<u32>>,
    },
    /// A restore was saved. Only a read can tell which words it brought back.
    Restored,
}

/// The words of the shown check (#853, INV-CHECK-WORDS-ONE-STATE): the ones it has stored, and
/// where the person's change of them stands ([`Phase`]). There is one value of the words, so
/// the screen and the stored check cannot disagree about them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckWords {
    /// The stored words the last read showed, or the page's last saved write left.
    read: BTreeSet<u32>,
    /// The unmarks of the person's taps that have no reply yet. An unmark stores no words.
    unmarks: Vec<WriteId>,
    phase: Phase,
    next: u32,
}

impl CheckWords {
    /// The words the check has stored, as the page knows them.
    pub fn stored(&self) -> BTreeSet<u32> {
        if self.unmarks.is_empty() {
            self.read.clone()
        } else {
            BTreeSet::new()
        }
    }

    /// The words the screen shows.
    pub fn shown(&self) -> BTreeSet<u32> {
        match &self.phase {
            Phase::Edited(words)
            | Phase::Marking {
                sets: Some(words), ..
            } => words.clone(),
            Phase::Stored
            | Phase::Marking { sets: None, .. }
            | Phase::Restoring { .. }
            | Phase::Restored => self.stored(),
        }
    }

    /// Whether the person selected words that no mark has saved: Previous and Next are off,
    /// and every other way out asks first.
    pub fn unsaved(&self) -> bool {
        matches!(&self.phase, Phase::Edited(words) if !words.is_empty())
    }

    /// Whether a mark or a restore is being saved. The words, the marks, Previous and Next are
    /// off until its answer is on screen, and every other way out waits for it, so a save that
    /// fails finds the person still on the check.
    pub fn saving(&self) -> bool {
        matches!(
            self.phase,
            Phase::Marking { .. } | Phase::Restoring { .. } | Phase::Restored
        )
    }

    /// The one transition. An act the phase does not take (a tap, a mark or a restore while one
    /// is being saved) is [`Stepped::Refused`] and changes nothing: the screen has those
    /// controls off, and the page sends nothing for it.
    pub fn step(&mut self, event: WordsEvent<'_>) -> Stepped {
        let phase = std::mem::take(&mut self.phase);
        let (next, sent) = match (phase, event) {
            (_, WordsEvent::Shown(stored)) => {
                self.read = stored;
                self.unmarks.clear();
                (Phase::Stored, Stepped::Done)
            }
            (phase, WordsEvent::Read { stored, same_text }) => {
                self.read = stored;
                let next = match phase {
                    Phase::Restored => Phase::Stored,
                    Phase::Edited(_) if !same_text => Phase::Stored,
                    Phase::Marking { write, sets, .. } if !same_text => Phase::Marking {
                        write,
                        sets,
                        kept: None,
                    },
                    Phase::Restoring { write, .. } if !same_text => {
                        Phase::Restoring { write, kept: None }
                    }
                    phase => phase,
                };
                (next, Stepped::Done)
            }
            (Phase::Restored, WordsEvent::ReadFailed) => (Phase::Stored, Stepped::Done),
            (phase, WordsEvent::ReadFailed) => (phase, Stepped::Done),

            (Phase::Stored | Phase::Edited(_), WordsEvent::Selected(words)) => {
                (self.edited(words), Stepped::Done)
            }
            (phase @ (Phase::Stored | Phase::Edited(_)), WordsEvent::Sent(edit)) => {
                let on_screen = match &phase {
                    Phase::Edited(words) => words.clone(),
                    _ => self.stored(),
                };
                let kept = match phase {
                    Phase::Edited(words) => Some(words),
                    _ => None,
                };
                match edit {
                    // Mark valid stores the words the machine shows, whatever the edit names.
                    DecideEdit::Valid { .. } => {
                        let write = self.name();
                        let sets = Some(on_screen);
                        (Phase::Marking { write, sets, kept }, Stepped::Send(write))
                    }
                    DecideEdit::Invalid => {
                        let write = self.name();
                        let sets = Some(BTreeSet::new());
                        (Phase::Marking { write, sets, kept }, Stepped::Send(write))
                    }
                    DecideEdit::Todo => {
                        let write = self.name();
                        (
                            Phase::Marking {
                                write,
                                sets: None,
                                kept,
                            },
                            Stepped::Send(write),
                        )
                    }
                    // An unmark stores no words and leaves the ones on screen as the person's,
                    // for the next mark.
                    DecideEdit::Unmark => {
                        let write = self.name();
                        self.unmarks.push(write);
                        (self.edited(on_screen), Stepped::Send(write))
                    }
                    // A bookmark and a comment are no event of the words.
                    DecideEdit::Bookmark { .. } | DecideEdit::Comment { .. } => {
                        (kept.map_or(Phase::Stored, Phase::Edited), Stepped::Done)
                    }
                }
            }
            (Phase::Edited(words), WordsEvent::Restore) => {
                let write = self.name();
                (
                    Phase::Restoring {
                        write,
                        kept: Some(words),
                    },
                    Stepped::Send(write),
                )
            }
            (Phase::Stored, WordsEvent::Restore) => {
                let write = self.name();
                (Phase::Restoring { write, kept: None }, Stepped::Send(write))
            }
            (Phase::Edited(_), WordsEvent::Dropped) => (Phase::Stored, Stepped::Done),

            (Phase::Marking { write, sets, kept }, WordsEvent::Replied { id, saved })
                if id == write =>
            {
                if saved {
                    if let Some(words) = sets {
                        self.read = words;
                    }
                    (Phase::Stored, Stepped::Done)
                } else {
                    (
                        kept.map_or(Phase::Stored, |words| self.edited(words)),
                        Stepped::Done,
                    )
                }
            }
            (Phase::Restoring { write, kept }, WordsEvent::Replied { id, saved })
                if id == write =>
            {
                if saved {
                    (Phase::Restored, Stepped::Done)
                } else {
                    (
                        kept.map_or(Phase::Stored, |words| self.edited(words)),
                        Stepped::Done,
                    )
                }
            }
            // The reply of a tap's unmark, in any phase; a reply for an earlier showing of the
            // check names no write here.
            (phase, WordsEvent::Replied { id, saved }) => {
                if let Some(at) = self.unmarks.iter().position(|unmark| *unmark == id) {
                    self.unmarks.remove(at);
                    if saved {
                        self.read = BTreeSet::new();
                    }
                }
                let next = match phase {
                    Phase::Edited(words) => self.edited(words),
                    phase => phase,
                };
                (next, Stepped::Done)
            }

            // The screen has these off while a mark or a restore is being saved, and
            // Leave without them waits for the answer.
            (
                phase @ (Phase::Marking { .. } | Phase::Restoring { .. } | Phase::Restored),
                WordsEvent::Selected(_)
                | WordsEvent::Sent(_)
                | WordsEvent::Restore
                | WordsEvent::Dropped,
            ) => (phase, Stepped::Refused),
            (Phase::Stored, WordsEvent::Dropped) => (Phase::Stored, Stepped::Done),
        };
        self.phase = match next {
            Phase::Edited(words) => self.edited(words),
            next => next,
        };
        sent
    }

    /// The person's words as a phase: a change only while they differ from the stored ones.
    fn edited(&self, words: BTreeSet<u32>) -> Phase {
        if words == self.stored() {
            Phase::Stored
        } else {
            Phase::Edited(words)
        }
    }

    fn name(&mut self) -> WriteId {
        let id = WriteId(self.next);
        self.next = self.next.wrapping_add(1);
        id
    }
}

// ---- The target words ---------------------------------------------------------------------

/// A key on the line of words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordKey {
    Left {
        shift: bool,
    },
    Right {
        shift: bool,
    },
    Home,
    End,
    /// Space or Enter.
    Toggle,
    /// Shift, Control, Alt or Meta alone: it does not end a Shift run.
    Modifier,
    /// Any other key, Tab included: it ends the run.
    Other,
}

impl WordKey {
    /// The key as the browser names it.
    pub fn of(key: &str, shift: bool) -> Self {
        match key {
            "ArrowLeft" => Self::Left { shift },
            "ArrowRight" => Self::Right { shift },
            "Home" => Self::Home,
            "End" => Self::End,
            " " | "Enter" => Self::Toggle,
            "Shift" | "Control" | "Alt" | "Meta" => Self::Modifier,
            _ => Self::Other,
        }
    }
}

/// What a key did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordStep {
    /// The new selection, when the key changed it.
    pub selection: Option<BTreeSet<u32>>,
    /// The word to focus.
    pub focus: Option<usize>,
    /// The key was the line's: the page's own action for it is off.
    pub handled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    anchor: usize,
    /// The selection when the run began; the run's range joins it.
    base: BTreeSet<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Drag {
    from: u32,
    base: BTreeSet<u32>,
    moved: bool,
}

/// The line of words as one Tab stop (a roving tab index): the caret sits before one word, the
/// Shift run grows or shrinks a range from where it began, and a drag adds whole words. Keyed
/// by item by the caller: the caret starts before the first word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WordNav {
    /// 0 to the number of words: the gap before word `caret`.
    caret: usize,
    run: Option<Run>,
    drag: Option<Drag>,
    /// A drag ended and the click that follows it must not toggle the last word back.
    dragged: bool,
}

impl WordNav {
    /// The word that is the line's Tab stop.
    pub fn tab_stop(&self, words: usize) -> usize {
        self.caret.min(words.saturating_sub(1))
    }

    fn step_of(key: WordKey, rtl: bool) -> Option<(isize, bool)> {
        let toward = |forward: bool, shift| {
            let step = if forward != rtl { 1 } else { -1 };
            Some((step, shift))
        };
        match key {
            WordKey::Right { shift } => toward(true, shift),
            WordKey::Left { shift } => toward(false, shift),
            _ => None,
        }
    }

    /// A key in the line of `words` words.
    pub fn key(
        &mut self,
        key: WordKey,
        words: usize,
        rtl: bool,
        selection: &BTreeSet<u32>,
    ) -> WordStep {
        if words == 0 {
            return WordStep::default();
        }
        let last = words - 1;
        let at = self.tab_stop(words);
        if let Some((step, shift)) = Self::step_of(key, rtl) {
            return if shift {
                self.extend(step, words, selection)
            } else {
                let to = at.saturating_add_signed(step).min(last);
                self.move_to(to)
            };
        }
        match key {
            WordKey::Home => self.move_to(0),
            WordKey::End => self.move_to(last),
            WordKey::Toggle => {
                self.run = None;
                self.caret = at;
                WordStep {
                    selection: Some(toggle(selection, at as u32)),
                    focus: None,
                    handled: true,
                }
            }
            // A bare modifier does not end a run; any other key does, and the selection stays as
            // the next run's base (#42, decision point 2).
            WordKey::Modifier => WordStep::default(),
            _ => {
                self.run = None;
                WordStep::default()
            }
        }
    }

    fn move_to(&mut self, to: usize) -> WordStep {
        self.run = None;
        self.caret = to;
        WordStep {
            selection: None,
            focus: Some(to),
            handled: true,
        }
    }

    fn extend(&mut self, step: isize, words: usize, selection: &BTreeSet<u32>) -> WordStep {
        let run = self.run.get_or_insert_with(|| Run {
            anchor: self.caret,
            base: selection.clone(),
        });
        let next = self.caret.saturating_add_signed(step).min(words);
        let (from, to) = (run.anchor.min(next), run.anchor.max(next));
        let mut range = run.base.clone();
        range.extend((from..to).map(|i| i as u32));
        self.caret = next;
        WordStep {
            selection: Some(range),
            focus: Some(next.min(words - 1)),
            handled: true,
        }
    }

    /// Focus left the line: a click elsewhere, then back, starts a new run.
    pub fn left_the_line(&mut self) {
        self.run = None;
    }

    /// The pointer went down on word `at` (tC4's mousedown): the keyboard then acts on this
    /// word, as after a click, and a drag may begin.
    pub fn press(&mut self, at: usize, selection: &BTreeSet<u32>) {
        self.run = None;
        self.caret = at;
        self.drag = Some(Drag {
            from: at as u32,
            base: selection.clone(),
            moved: false,
        });
    }

    /// The pointer entered word `at` with the button down: the words from where it went down to
    /// here, whole, join the words selected before.
    pub fn enter(&mut self, at: usize) -> Option<BTreeSet<u32>> {
        let drag = self.drag.as_mut()?;
        if !drag.moved && at as u32 == drag.from {
            return None;
        }
        drag.moved = true;
        Some(drag_range(&drag.base, drag.from, at as u32))
    }

    /// The button went up anywhere. True when a drag selected words.
    pub fn release(&mut self) -> bool {
        let moved = self.drag.as_ref().is_some_and(|d| d.moved);
        if moved {
            self.run = None;
            self.dragged = true;
        }
        self.drag = None;
        moved
    }

    /// The click on word `at`: it toggles the word, unless it is the click a drag ends with.
    pub fn click(&mut self, at: usize, selection: &BTreeSet<u32>) -> Option<BTreeSet<u32>> {
        if self.dragged {
            return None;
        }
        self.run = None;
        self.caret = at;
        Some(toggle(selection, at as u32))
    }

    /// The task after a drag's release: the next click is a click again.
    pub fn clear_dragged(&mut self) {
        self.dragged = false;
    }
}

// ---- A mark that was not saved ------------------------------------------------------------

/// Why a mark was not saved. The mark is one act and its buttons stay on screen, so pressing
/// it again is the retry; nothing the person chose is lost, since the selection is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkFailure {
    /// The check or its verse changed since the detail showed them: look again.
    LookAgain,
    /// The project is read-only now.
    ReadOnly(ReadOnlyReason),
    /// Any other refusal or failure, in the words the server or the transport gave.
    Other(String),
}

impl MarkFailure {
    pub fn of(error: &CallError) -> Self {
        match error {
            CallError::Api(ApiError::NotSaved(NotSaved::LookAgain)) => Self::LookAgain,
            CallError::Api(ApiError::NotSaved(NotSaved::ReadOnly(reason))) => {
                Self::ReadOnly(*reason)
            }
            other => Self::Other(other.to_string()),
        }
    }
}

// ---- The decision's writes ----------------------------------------------------------------

#[derive(Default)]
struct Writes {
    busy: bool,
    waiting: Vec<Waker>,
    /// The newest token the page knows of each check's decision, from a read or a write's Ack.
    tokens: HashMap<(CheckPlace, String), ShownToken>,
}

/// The writes of decisions, marks and comments alike: a mark and a comment of one check are
/// both written over the decision's token, so the second over the token the first left behind
/// would be a conflict with the person's own mark. They go one at a time, each over the newest
/// token the page knows of its check, whichever check is on screen.
#[derive(Clone, Default)]
pub struct DecisionWrites(Rc<RefCell<Writes>>);

/// The one write on its way; the next goes when this is dropped.
pub struct Turn(DecisionWrites);

impl DecisionWrites {
    /// Waits until the writes already on their way are done, so a read that follows sees them
    /// (from #986).
    pub async fn settled(&self) {
        drop(self.turn().await);
    }

    pub async fn turn(&self) -> Turn {
        std::future::poll_fn(|cx| {
            let mut writes = self.0.borrow_mut();
            if writes.busy {
                writes.waiting.push(cx.waker().clone());
                Poll::Pending
            } else {
                writes.busy = true;
                Poll::Ready(Turn(self.clone()))
            }
        })
        .await
    }

    /// The page learned the token of a check's decision: a read showed it, or a write brought it.
    pub fn learn(&self, place: &CheckPlace, check_id: &str, token: &ShownToken) {
        self.0
            .borrow_mut()
            .tokens
            .insert((place.clone(), check_id.to_owned()), token.clone());
    }

    /// The token the next write of the check goes over: the newest learned, else `sent`, the one
    /// its field was based on (a comment restored after a reload, before any read).
    pub fn token(&self, place: &CheckPlace, check_id: &str, sent: &ShownToken) -> ShownToken {
        let writes = self.0.borrow();
        let key = (place.clone(), check_id.to_owned());
        writes.tokens.get(&key).unwrap_or(sent).clone()
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let waiting = {
            let mut writes = self.0.0.borrow_mut();
            writes.busy = false;
            std::mem::take(&mut writes.waiting)
        };
        for waker in waiting {
            waker.wake();
        }
    }
}

/// A write of check `(place, check_id)` was acknowledged. The shown check takes its new token and
/// comment only if it is that check: a reply that comes after the person moved on is not for the
/// check now on screen. True when it took them.
pub fn take_ack(
    shown: &mut CheckItemView,
    place: &CheckPlace,
    check_id: &str,
    token: &ShownToken,
    comment: &str,
) -> bool {
    let same = shown.place == *place && shown.check_id == check_id;
    if same {
        shown.decision.token = token.clone();
        shown.decision.value.comment = Some(comment.to_owned()).filter(|t| !t.is_empty());
    }
    same
}

// ---- The check comment's field ------------------------------------------------------------

/// A check comment's place in the draft buffer: the tool, the check's place and its row's id.
/// The save machine hands the writer only this and the entry, so the writer reads the request
/// back from it.
pub fn comment_place(tool: Tool, place: &CheckPlace, check_id: &str) -> String {
    let tool = match tool {
        Tool::TranslationNotes => "tn",
        Tool::TranslationWords => "tw",
    };
    format!("{tool}|{place}|{check_id}")
}

/// The list, the place and the row id a comment's place names.
pub fn parse_comment_place(text: &str) -> Option<(CheckListRef, CheckPlace, String)> {
    let mut parts = text.splitn(3, '|');
    let tool = match parts.next()? {
        "tn" => Tool::TranslationNotes,
        "tw" => Tool::TranslationWords,
        _ => return None,
    };
    let place: CheckPlace = parts.next()?.parse().ok()?;
    let check_id = parts.next().filter(|id| !id.is_empty())?.to_owned();
    let unit = match &place {
        CheckPlace::Verse { book, .. } => CheckUnit::Book(*book),
        CheckPlace::Frame { story, .. } => CheckUnit::Story(*story),
    };
    Some((CheckListRef { tool, unit }, place, check_id))
}

/// Done (tC4's `done`): the text to save, trimmed, when it differs from the stored comment; an
/// empty one removes the comment. `None` when there is nothing to save.
pub fn done_text(draft: &str, stored: Option<&str>) -> Option<String> {
    let text = draft.trim();
    (text != stored.unwrap_or_default()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use tc_api::check::{
        Category, CheckArticle, CheckSources, DecisionView, GatewayView, NoteCategory,
        OriginalView, TargetWords, Testament,
    };
    use tc_api::helps::ArticleLink;
    use tc_api::shown::Shown;

    fn set(items: &[u32]) -> BTreeSet<u32> {
        items.iter().copied().collect()
    }

    /// The line of four words `a b c d`, driven as tC4's `checkKeyboard.test.tsx` drives it.
    struct Line {
        nav: WordNav,
        selection: BTreeSet<u32>,
        focus: usize,
    }

    impl Line {
        fn new() -> Self {
            Self {
                nav: WordNav::default(),
                selection: BTreeSet::new(),
                focus: 0,
            }
        }

        fn key(&mut self, key: &str, shift: bool) {
            let step = self
                .nav
                .key(WordKey::of(key, shift), 4, false, &self.selection);
            if let Some(selection) = step.selection {
                self.selection = selection;
            }
            if let Some(focus) = step.focus {
                self.focus = focus;
            }
        }

        fn drag(&mut self, from: usize, to: usize) {
            self.nav.press(from, &self.selection);
            self.focus = from;
            for at in from + 1..=to {
                if let Some(selection) = self.nav.enter(at) {
                    self.selection = selection;
                }
            }
            self.nav.release();
        }
    }

    #[test]
    fn tab_away_and_back_shift_left_starts_a_new_run_and_keeps_both_words() {
        let mut line = Line::new();
        line.key("ArrowRight", true);
        line.key("ArrowRight", true);
        assert_eq!(line.selection, set(&[0, 1]));
        line.key("Tab", false);
        line.key("Shift", true);
        line.key("ArrowLeft", true);
        assert_eq!(line.selection, set(&[0, 1]));
    }

    #[test]
    fn a_blur_that_leaves_the_line_ends_the_run_too() {
        let mut line = Line::new();
        line.key("ArrowRight", true);
        line.key("ArrowRight", true);
        line.nav.left_the_line();
        line.key("ArrowLeft", true);
        assert_eq!(line.selection, set(&[0, 1]));
    }

    #[test]
    fn one_unbroken_run_still_shrinks() {
        let mut line = Line::new();
        line.key("ArrowRight", true);
        line.key("ArrowRight", true);
        line.key("ArrowLeft", true);
        assert_eq!(line.selection, set(&[0]));
    }

    /// tC4 #737: a drag selects the words it passed over, whole.
    #[test]
    fn a_drag_selects_the_words_it_passed_over_whole() {
        let mut line = Line::new();
        line.drag(1, 3);
        assert_eq!(line.selection, set(&[1, 2, 3]));
    }

    #[test]
    fn space_right_after_a_drag_toggles_the_word_the_drag_started_on() {
        let mut line = Line::new();
        line.drag(1, 3);
        line.key(" ", false);
        assert_eq!(line.selection, set(&[2, 3]));
    }

    #[test]
    fn shift_right_right_after_a_drag_extends_from_the_word_the_drag_started_on() {
        let mut line = Line::new();
        line.drag(1, 2);
        line.key("Escape", false);
        line.key("ArrowRight", true);
        assert_eq!(line.selection, set(&[1, 2]));
        assert_eq!(line.focus, 2);
    }

    /// The click that ends a drag does not toggle the last word back; the next one does.
    #[test]
    fn the_click_a_drag_ends_with_toggles_nothing() {
        let mut nav = WordNav::default();
        let selection = set(&[1, 2, 3]);
        nav.press(1, &BTreeSet::new());
        assert_eq!(nav.enter(2), Some(set(&[1, 2])));
        assert!(nav.release());
        assert_eq!(nav.click(3, &selection), None);
        nav.clear_dragged();
        assert_eq!(nav.click(3, &selection), Some(set(&[1, 2])));
    }

    /// A press and a release on one word is a click, not a drag.
    #[test]
    fn a_press_and_release_on_one_word_is_a_click() {
        let mut nav = WordNav::default();
        nav.press(2, &BTreeSet::new());
        assert_eq!(nav.enter(2), None);
        assert!(!nav.release());
        assert_eq!(nav.click(2, &BTreeSet::new()), Some(set(&[2])));
    }

    /// In a right-to-left translation Left moves to the next word.
    #[test]
    fn the_arrows_follow_the_direction_of_the_translation() {
        let mut nav = WordNav::default();
        let none = BTreeSet::new();
        let step = nav.key(WordKey::Left { shift: false }, 4, true, &none);
        assert_eq!(step.focus, Some(1));
        let step = nav.key(WordKey::Right { shift: false }, 4, true, &none);
        assert_eq!(step.focus, Some(0));
        // At the first word Right (Left in left-to-right) stays.
        let step = nav.key(WordKey::Right { shift: false }, 4, true, &none);
        assert_eq!(step.focus, Some(0));
        assert_eq!(nav.tab_stop(4), 0);
        let step = nav.key(WordKey::End, 4, false, &none);
        assert_eq!(step.focus, Some(3));
        assert_eq!(nav.tab_stop(4), 3);
        // A line of no word has no key.
        assert_eq!(nav.key(WordKey::End, 0, false, &none), WordStep::default());
    }

    /// tC4's `canPrev` and `canNext`.
    #[test]
    fn previous_and_next_stop_at_the_ends_of_the_list() {
        assert_eq!(
            item_nav(0, 157),
            ItemNav {
                prev: None,
                next: Some(1)
            }
        );
        assert_eq!(
            item_nav(1, 157),
            ItemNav {
                prev: Some(0),
                next: Some(2)
            }
        );
        assert_eq!(
            item_nav(156, 157),
            ItemNav {
                prev: Some(155),
                next: None
            }
        );
        assert_eq!(
            item_nav(0, 1),
            ItemNav {
                prev: None,
                next: None
            }
        );
    }

    fn view(index: u32, words: &[&str], selected: &[u32]) -> CheckItemView {
        let token: ShownToken =
            serde_json::from_value(serde_json::json!("st1.000000000000000000000001")).unwrap();
        CheckItemView {
            index,
            view: tc_api::ids::ViewSeq::new(1),
            check_id: "abcd".into(),
            place: "TIT 1:1".parse().unwrap(),
            title: "faith".into(),
            title_lang: None,
            note: Vec::new(),
            helps_dir: None,
            helps_lang: None,
            article: CheckArticle {
                link: ArticleLink::Academy {
                    slug: "figs-abstractnouns".into(),
                },
                title: None,
                category: Category::Note(NoteCategory::Grammar),
            },
            sources: CheckSources::Verse {
                original: OriginalView::Unavailable {
                    testament: Testament::Nt,
                },
                gateway: GatewayView::NoPane,
                simplified: None,
            },
            target: TargetWords {
                words: words.iter().map(|w| (*w).to_owned()).collect(),
                selected: selected.to_vec(),
                verse: None,
            },
            decision: Shown {
                value: DecisionView {
                    status: None,
                    nothing_to_select: false,
                    bookmarked: false,
                    comment: None,
                    invalidated: false,
                },
                token,
                marker: None,
            },
            notices: Vec::new(),
        }
    }

    /// A page's words at a check that has `stored` stored.
    fn words(stored: &[u32]) -> CheckWords {
        let mut words = CheckWords::default();
        words.step(WordsEvent::Shown(set(stored)));
        words
    }

    /// A tap as the screen makes it: the words on the line, then the unmark it sends, answered.
    fn tap(words: &mut CheckWords, to: &[u32]) {
        words.step(WordsEvent::Selected(set(to)));
        let unmark = sent(words.step(WordsEvent::Sent(&DecideEdit::Unmark)));
        reply(words, unmark, true);
    }

    /// The name of a write the step sent.
    fn sent(stepped: Stepped) -> WriteId {
        match stepped {
            Stepped::Send(id) => id,
            other => panic!("no write left: {other:?}"),
        }
    }

    fn mark(words: &mut CheckWords, edit: &DecideEdit) -> WriteId {
        sent(words.step(WordsEvent::Sent(edit)))
    }

    fn press_restore(words: &mut CheckWords) -> WriteId {
        sent(words.step(WordsEvent::Restore))
    }

    fn reply(words: &mut CheckWords, id: WriteId, saved: bool) {
        assert_eq!(words.step(WordsEvent::Replied { id, saved }), Stepped::Done);
    }

    fn read(words: &mut CheckWords, stored: &[u32]) {
        let landed = words.step(WordsEvent::Read {
            stored: set(stored),
            same_text: true,
        });
        assert_eq!(landed, Stepped::Done);
    }

    /// tC4 #532 and #737: the screen shows the stored words of the check it opens; a read of
    /// the same check never touches words the person holds; a changed verse text drops them,
    /// because they pointed into the old text.
    #[test]
    fn check_shows_new_draft_after_switching_back() {
        let mut w = words(&[0]);
        assert_eq!(w.shown(), set(&[0]));
        tap(&mut w, &[0, 1]);
        read(&mut w, &[]);
        assert_eq!(w.shown(), set(&[0, 1]));
        // The draft changed while the person was away: the new text's stored words.
        w.step(WordsEvent::Read {
            stored: set(&[1]),
            same_text: false,
        });
        assert_eq!((w.shown(), w.unsaved()), (set(&[1]), false));
        // Another check: its own stored words.
        w.step(WordsEvent::Shown(set(&[])));
        assert_eq!(w.shown(), set(&[]));
    }

    /// #853: words the person selected hold the check until a mark, until they are unselected,
    /// or until Leave without them. Stored words never hold it.
    #[test]
    fn selected_words_hold_the_check_until_a_mark_or_none_are_left() {
        let mut w = words(&[]);
        assert!(!w.unsaved());
        tap(&mut w, &[0, 1]);
        assert!(w.unsaved());
        tap(&mut w, &[]);
        assert!(!w.unsaved());
        tap(&mut w, &[2]);
        w.step(WordsEvent::Dropped);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        // Arriving at a check with stored words, whatever its status, holds nothing.
        assert!(!words(&[2]).unsaved());
        // Out and back to the stored words within one gesture: nothing was changed.
        let mut w = words(&[1]);
        w.step(WordsEvent::Selected(set(&[1, 2])));
        w.step(WordsEvent::Selected(set(&[1])));
        assert!(!w.unsaved());
        // A tap on a valid check holds it before its unmark is answered, and after.
        let mut w = words(&[1]);
        w.step(WordsEvent::Selected(set(&[1, 2])));
        let unmark = sent(w.step(WordsEvent::Sent(&DecideEdit::Unmark)));
        assert_eq!(
            (w.shown(), w.unsaved(), w.stored()),
            (set(&[1, 2]), true, set(&[]))
        );
        reply(&mut w, unmark, true);
        assert_eq!(
            (w.shown(), w.unsaved(), w.stored()),
            (set(&[1, 2]), true, set(&[]))
        );
        // An unmark that was not saved leaves the mark: words equal to its own hold nothing.
        let mut w = words(&[0]);
        w.step(WordsEvent::Selected(set(&[0, 1])));
        let first = sent(w.step(WordsEvent::Sent(&DecideEdit::Unmark)));
        w.step(WordsEvent::Selected(set(&[0])));
        let second = sent(w.step(WordsEvent::Sent(&DecideEdit::Unmark)));
        assert!(w.unsaved());
        reply(&mut w, first, false);
        reply(&mut w, second, false);
        assert_eq!((w.shown(), w.unsaved()), (set(&[0]), false));
    }

    /// #853: a mark is the save. While it is on its way the screen shows what it stores: Mark
    /// valid the words on screen, Mark invalid none, and To do the words the check had. Saved,
    /// those are the stored words, with no read in between.
    #[test]
    fn a_mark_shows_the_words_it_stores() {
        let mut w = words(&[]);
        tap(&mut w, &[0, 1]);
        let valid = mark(&mut w, &valid_edit(&set(&[0, 1])));
        assert_eq!(
            (w.shown(), w.unsaved(), w.saving()),
            (set(&[0, 1]), false, true)
        );
        reply(&mut w, valid, true);
        assert_eq!(
            (w.shown(), w.stored(), w.saving()),
            (set(&[0, 1]), set(&[0, 1]), false)
        );
        tap(&mut w, &[0, 1, 2]);
        let invalid = mark(&mut w, &DecideEdit::Invalid);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        reply(&mut w, invalid, true);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        // To do on a valid check keeps its words; words never stored leave the screen.
        let mut w = words(&[1]);
        let todo = mark(&mut w, &DecideEdit::Todo);
        assert_eq!(w.shown(), set(&[1]));
        reply(&mut w, todo, true);
        assert_eq!(w.shown(), set(&[1]));
        tap(&mut w, &[1, 2]);
        let todo = mark(&mut w, &DecideEdit::Todo);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        reply(&mut w, todo, true);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        // A bookmark is no event of the words.
        tap(&mut w, &[3]);
        let bookmark = DecideEdit::Bookmark { on: true };
        assert_eq!(w.step(WordsEvent::Sent(&bookmark)), Stepped::Done);
        assert_eq!(
            (w.shown(), w.unsaved(), w.saving()),
            (set(&[3]), true, false)
        );
    }

    /// #995: a mark or a restore that was not saved gives the person's words back, and they
    /// hold the check again.
    #[test]
    fn a_save_that_fails_gives_the_words_back() {
        for edit in [
            valid_edit(&set(&[0, 1])),
            DecideEdit::Invalid,
            DecideEdit::Todo,
        ] {
            let mut w = words(&[]);
            tap(&mut w, &[0, 1]);
            let write = mark(&mut w, &edit);
            reply(&mut w, write, false);
            assert_eq!(
                (w.shown(), w.unsaved(), w.saving()),
                (set(&[0, 1]), true, false)
            );
        }
        let mut w = words(&[]);
        tap(&mut w, &[3]);
        let restore = press_restore(&mut w);
        assert!(!w.unsaved());
        reply(&mut w, restore, false);
        assert_eq!(
            (w.shown(), w.unsaved(), w.saving()),
            (set(&[3]), true, false)
        );
        // With nothing of the person's on screen, a failed mark leaves the stored words.
        let mut w = words(&[2]);
        let write = mark(&mut w, &DecideEdit::Invalid);
        reply(&mut w, write, false);
        assert_eq!((w.shown(), w.unsaved()), (set(&[2]), false));
    }

    /// After a restore the screen is off until a read shows what it brought back; then it
    /// shows those words.
    #[test]
    fn a_restore_shows_its_words_when_its_read_lands() {
        let mut w = words(&[1, 2]);
        let restore = press_restore(&mut w);
        assert!(w.saving());
        reply(&mut w, restore, true);
        assert!(w.saving(), "until its read lands");
        read(&mut w, &[1]);
        assert_eq!(
            (w.shown(), w.saving(), w.unsaved()),
            (set(&[1]), false, false)
        );
        // A read that failed, and another check, end the wait too.
        let restore = press_restore(&mut w);
        reply(&mut w, restore, true);
        w.step(WordsEvent::ReadFailed);
        assert!(!w.saving());
        let restore = press_restore(&mut w);
        reply(&mut w, restore, true);
        w.step(WordsEvent::Shown(set(&[])));
        assert!(!w.saving());
    }

    /// The owner's rule of 2026-11-10: nothing of the person's crosses a save. The screen has
    /// the words and the marks off; were an event to come anyway, it changes nothing. Every
    /// order the reviews of #989 found had one of these inside a save.
    #[test]
    fn nothing_crosses_a_mark_or_a_restore_being_saved() {
        let mut w = words(&[]);
        tap(&mut w, &[0, 1]);
        let valid = mark(&mut w, &valid_edit(&set(&[0, 1])));
        let saving = w.clone();
        assert_eq!(
            w.step(WordsEvent::Selected(set(&[0, 1, 2]))),
            Stepped::Refused
        );
        assert_eq!(
            w.step(WordsEvent::Sent(&DecideEdit::Unmark)),
            Stepped::Refused
        );
        assert_eq!(
            w.step(WordsEvent::Sent(&DecideEdit::Invalid)),
            Stepped::Refused
        );
        assert_eq!(w.step(WordsEvent::Restore), Stepped::Refused);
        assert_eq!(w.step(WordsEvent::Dropped), Stepped::Refused);
        assert_eq!(w, saving);
        // A read under the save does not show over the words being saved.
        read(&mut w, &[]);
        assert_eq!(w.shown(), set(&[0, 1]));
        reply(&mut w, valid, false);
        assert_eq!((w.shown(), w.unsaved()), (set(&[0, 1]), true));
        // The same after a restore, until its read.
        let restore = press_restore(&mut w);
        reply(&mut w, restore, true);
        let restored = w.clone();
        assert_eq!(w.step(WordsEvent::Selected(set(&[3]))), Stepped::Refused);
        assert_eq!(
            w.step(WordsEvent::Sent(&DecideEdit::Todo)),
            Stepped::Refused
        );
        assert_eq!(w, restored);
        // The verse text changes under a save: the words it kept pointed into the old text,
        // so a failure gives nothing back.
        let mut w = words(&[]);
        tap(&mut w, &[1]);
        let valid = mark(&mut w, &valid_edit(&set(&[1])));
        w.step(WordsEvent::Read {
            stored: set(&[]),
            same_text: false,
        });
        reply(&mut w, valid, false);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        let mut w = words(&[]);
        tap(&mut w, &[1]);
        let restore = press_restore(&mut w);
        w.step(WordsEvent::Read {
            stored: set(&[]),
            same_text: false,
        });
        reply(&mut w, restore, false);
        assert_eq!((w.shown(), w.unsaved()), (set(&[]), false));
        // A reply for an earlier showing of the check names no write of this one.
        let mut w = words(&[]);
        w.step(WordsEvent::Selected(set(&[1])));
        let old = sent(w.step(WordsEvent::Sent(&DecideEdit::Unmark)));
        w.step(WordsEvent::Shown(set(&[])));
        tap(&mut w, &[2]);
        let now = w.clone();
        reply(&mut w, old, false);
        assert_eq!(w, now);
    }

    #[test]
    fn a_refused_mark_says_why_and_keeps_the_choice() {
        let look = CallError::Api(ApiError::NotSaved(NotSaved::LookAgain));
        assert_eq!(MarkFailure::of(&look), MarkFailure::LookAgain);
        let read_only = CallError::Api(ApiError::NotSaved(NotSaved::ReadOnly(
            ReadOnlyReason::SecondWriter,
        )));
        assert_eq!(
            MarkFailure::of(&read_only),
            MarkFailure::ReadOnly(ReadOnlyReason::SecondWriter)
        );
        let disk = CallError::Api(ApiError::NotSaved(NotSaved::Disk("full".into())));
        assert!(
            matches!(MarkFailure::of(&disk), MarkFailure::Other(text) if text.contains("full"))
        );
    }

    #[test]
    fn mark_valid_with_no_word_is_nothing_to_select() {
        assert_eq!(valid_edit(&set(&[])), DecideEdit::Valid { words: vec![] });
        assert_eq!(
            valid_edit(&set(&[3, 1])),
            DecideEdit::Valid { words: vec![1, 3] }
        );
    }

    #[test]
    fn a_comments_place_names_its_check_and_reads_back() {
        for (tool, at, id) in [
            (Tool::TranslationNotes, "TIT 1:1", "abcd"),
            (Tool::TranslationWords, "PSA 60:front", "x1y2"),
            (Tool::TranslationNotes, "PSA 5:1,3,8,12", "k9"),
            (Tool::TranslationNotes, "TIT front:intro", "z"),
        ] {
            let place: CheckPlace = at.parse().unwrap();
            let text = comment_place(tool, &place, id);
            let (list, back, check_id) = parse_comment_place(&text).unwrap();
            assert_eq!(
                (list.tool, &back, check_id.as_str()),
                (tool, &place, id),
                "{text}"
            );
            assert!(matches!(list.unit, CheckUnit::Book(_)));
        }
        assert_eq!(parse_comment_place("tn|TIT 1:1|"), None);
        assert_eq!(parse_comment_place("zz|TIT 1:1|abcd"), None);
        assert_eq!(parse_comment_place("tn|nowhere|abcd"), None);
    }

    /// A token for each digit `n`.
    fn token(n: u8) -> ShownToken {
        let text = "st1.00000000000000000000000".to_owned() + &n.to_string();
        serde_json::from_value(serde_json::json!(text)).unwrap()
    }

    fn poll_once<T>(future: &mut std::pin::Pin<Box<impl Future<Output = T>>>) -> Poll<T> {
        future
            .as_mut()
            .poll(&mut std::task::Context::from_waker(Waker::noop()))
    }

    /// A comment typed before a mark is written over the token the mark left, not the one the
    /// field was based on: the mark and the comment are no conflict with each other.
    #[test]
    fn a_comment_after_a_mark_goes_over_the_marks_token() {
        let writes = DecisionWrites::default();
        let shown = view(3, &["Pablo"], &[]);
        let (place, id) = (&shown.place, shown.check_id.as_str());
        writes.learn(place, id, &token(1));
        // The mark's Ack brings the next token.
        writes.learn(place, id, &token(2));
        assert_eq!(writes.token(place, id, &token(1)), token(2));
        // A check the page has not read goes over the token its field was based on.
        let other: CheckPlace = "TIT 2:1".parse().unwrap();
        assert_eq!(writes.token(&other, id, &token(7)), token(7));
        assert_eq!(writes.token(place, "zz", &token(7)), token(7));
    }

    /// A reply that comes after the person moved to another check is not for the check shown.
    #[test]
    fn an_ack_changes_only_the_check_it_is_for() {
        let mut shown = view(4, &["Pablo"], &[]);
        let place = shown.place.clone();
        let other: CheckPlace = "TIT 2:1".parse().unwrap();
        assert!(!take_ack(&mut shown, &other, "abcd", &token(9), "Ask"));
        assert!(!take_ack(&mut shown, &place, "other-row", &token(9), "x"));
        assert_eq!(shown, view(4, &["Pablo"], &[]));
        assert!(take_ack(&mut shown, &place, "abcd", &token(9), "Ask"));
        assert_eq!(shown.decision.token, token(9));
        assert_eq!(shown.decision.value.comment.as_deref(), Some("Ask"));
        assert!(take_ack(&mut shown, &place, "abcd", &token(8), ""));
        assert_eq!(shown.decision.value.comment, None);
    }

    /// A mark and a comment are never on their way together: the second waits for the first's
    /// Ack, and then goes over the token that brought.
    #[test]
    fn decision_writes_go_one_at_a_time_in_the_order_they_came() {
        let writes = DecisionWrites::default();
        let mut first = Box::pin(writes.turn());
        let Poll::Ready(turn) = poll_once(&mut first) else {
            panic!("the first write goes at once");
        };
        let mut second = Box::pin(writes.turn());
        let mut third = Box::pin(writes.turn());
        assert!(poll_once(&mut second).is_pending());
        assert!(poll_once(&mut third).is_pending());
        drop(turn);
        let Poll::Ready(turn) = poll_once(&mut second) else {
            panic!("the second goes when the first is done");
        };
        assert!(poll_once(&mut third).is_pending());
        drop(turn);
        assert!(poll_once(&mut third).is_ready());
    }

    /// tC4's `done`: a comment is saved trimmed, only when it differs from the stored one, and
    /// an empty one removes it.
    #[test]
    fn done_saves_the_trimmed_text_only_when_it_changed() {
        assert_eq!(done_text("  ask Pablo \n", None), Some("ask Pablo".into()));
        assert_eq!(done_text("ask Pablo", Some("ask Pablo")), None);
        assert_eq!(done_text("  ", None), None);
        assert_eq!(done_text("", Some("ask Pablo")), Some(String::new()));
    }
}
