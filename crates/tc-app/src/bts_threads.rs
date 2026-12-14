//! BT Servant conversation threads on this computer (J33, issue #1117).
//!
//! Kept in app data (`bts/<projectId>/<book>.json` or `bts/<projectId>/obs.json`), never in
//! the project folder, so nothing syncs or enters History or an exchange file
//! (`INV-BTS-THREADS-STAY-HERE`). Each thread is bounded to at most [`MAX_PAIRS`] pairs and
//! [`MAX_FILE_BYTES`] bytes (`INV-BTS-THREAD-IS-BOUNDED`), written atomically through
//! [`AppDataFiles`], and read/written per thread without touching other threads
//! (`INV-BTS-THREAD-COSTS-ITS-SIZE`).

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tc_api::ids::ProjectId;
use tc_bts::{BtsError, History, Pair, Place, Question};
use tc_core::{BookId, ChapterNo, FrameNo, StoryNo, VerseNo};
use tokio::sync::{mpsc, oneshot};

use crate::prefs::{
    AppDataError, AppDataFiles, AppDataPath, Removed, Written, read_file, remove_file, write_file,
};

pub(crate) const BTS_DIR: &str = "bts";
/// The most question-and-answer turns kept in one thread.
pub const MAX_PAIRS: usize = 200;
/// The largest thread file kept, in bytes (2 MiB).
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
const FORMAT_VERSION: u32 = 1;

/// Which conversation inside a project a thread belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadScope {
    Book(BookId),
    Stories,
}

impl ThreadScope {
    pub fn of(place: &Place) -> Self {
        match place {
            Place::Verse { book, .. } => Self::Book(*book),
            Place::Frame { .. } => Self::Stories,
        }
    }

    fn file_name(self) -> String {
        match self {
            Self::Book(book) => format!("{}.json", book.code()),
            Self::Stories => "obs.json".to_owned(),
        }
    }
}

/// The only key that names a thread file (`INV-BTS-THREAD-HAS-ONE-OWNER`,
/// `INV-BTS-THREADS-STAY-HERE`). Because `ProjectId` is a validated UUID and `ThreadScope`
/// is closed, a key can never name a path outside `bts/<projectId>/`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThreadKey {
    pub project: ProjectId,
    pub scope: ThreadScope,
}

impl ThreadKey {
    pub fn book(project: ProjectId, book: BookId) -> Self {
        Self {
            project,
            scope: ThreadScope::Book(book),
        }
    }

    pub fn stories(project: ProjectId) -> Self {
        Self {
            project,
            scope: ThreadScope::Stories,
        }
    }

    pub fn for_place(project: ProjectId, place: &Place) -> Self {
        Self {
            project,
            scope: ThreadScope::of(place),
        }
    }

    fn path(&self) -> AppDataPath {
        AppDataPath::bts_thread(&self.project, &self.scope.file_name())
    }
}

/// Why an answer did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UnfinishedReason {
    Stopped,
    Dropped,
    Offline,
    Refused,
    Failed,
}

impl From<&BtsError> for UnfinishedReason {
    fn from(error: &BtsError) -> Self {
        match error {
            BtsError::Offline => Self::Offline,
            BtsError::Dropped => Self::Dropped,
            BtsError::NotSetUp
            | BtsError::KeyRefused
            | BtsError::Busy { .. }
            | BtsError::Refused { .. } => Self::Refused,
            BtsError::Server { .. }
            | BtsError::Failed
            | BtsError::TooLarge
            | BtsError::Malformed => Self::Failed,
        }
    }
}

/// The three states of a turn's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Asked,
    Answered(String),
    Unfinished { text: String, why: UnfinishedReason },
}

/// A finished turn's outcome: either a whole answer or an unfinished one (never `Asked`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FinalOutcome {
    Answered(String),
    Unfinished { text: String, why: UnfinishedReason },
}

impl From<FinalOutcome> for Outcome {
    fn from(outcome: FinalOutcome) -> Self {
        match outcome {
            FinalOutcome::Answered(text) => Self::Answered(text),
            FinalOutcome::Unfinished { text, why } => Self::Unfinished { text, why },
        }
    }
}

/// One question and its outcome in a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    place: Place,
    question: Question,
    outcome: Outcome,
}

impl Turn {
    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn question(&self) -> &Question {
        &self.question
    }

    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

/// Why a thread file on disk could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ThreadFormatError {
    #[error("thread file exceeds {MAX_FILE_BYTES} bytes")]
    TooLarge,
    #[error("thread file is not valid JSON: {0}")]
    Json(String),
    #[error("unsupported thread format version {0}")]
    UnsupportedVersion(u32),
    #[error("thread has {0} turns, more than {MAX_PAIRS}")]
    TooManyTurns(usize),
    #[error("invalid place in thread: {0}")]
    InvalidPlace(String),
    #[error("turn place does not match thread scope")]
    WrongScope,
    #[error("invalid question in thread: {0}")]
    InvalidQuestion(#[from] tc_bts::QuestionError),
}

/// One conversation thread: private fields ensure its bounds and ordering always hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Thread {
    turns: Vec<Turn>,
}

impl Thread {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    pub fn len(&self) -> usize {
        self.turns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    /// The conversation history to send to BT Servant (`INV-BTS-HISTORY-IS-OURS`):
    /// only [`Outcome::Answered`] turns, in chronological order, bounded by `tc_bts::History`.
    pub fn history(&self) -> History {
        History::from_finished(self.turns.iter().filter_map(|turn| match &turn.outcome {
            Outcome::Answered(answer) => {
                Some(Pair::from_turn(&turn.place, &turn.question, answer.clone()))
            }
            Outcome::Asked | Outcome::Unfinished { .. } => None,
        }))
    }

    /// Serializes this thread to its on-disk JSON bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        encode_turns(&self.turns)
    }

    /// Parses a thread file at the boundary for `scope`.
    pub fn from_bytes(scope: ThreadScope, bytes: &[u8]) -> Result<Self, ThreadFormatError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(ThreadFormatError::TooLarge);
        }
        let wire: WireThread =
            serde_json::from_slice(bytes).map_err(|e| ThreadFormatError::Json(e.to_string()))?;
        if wire.v != FORMAT_VERSION {
            return Err(ThreadFormatError::UnsupportedVersion(wire.v));
        }
        if wire.turns.len() > MAX_PAIRS {
            return Err(ThreadFormatError::TooManyTurns(wire.turns.len()));
        }
        let mut turns = Vec::with_capacity(wire.turns.len());
        for w in wire.turns {
            let place = parse_place(w.place)?;
            if ThreadScope::of(&place) != scope {
                return Err(ThreadFormatError::WrongScope);
            }
            let question = Question::new(&w.question)?;
            let outcome = match w.outcome {
                WireOutcome::Asked => Outcome::Asked,
                WireOutcome::Answered { text } => Outcome::Answered(text),
                WireOutcome::Unfinished { text, why } => Outcome::Unfinished { text, why },
            };
            turns.push(Turn {
                place,
                question,
                outcome,
            });
        }
        Ok(Self { turns })
    }

    /// Drops oldest turns until both `len <= MAX_PAIRS` and encoded bytes `<= MAX_FILE_BYTES`,
    /// returning `(dropped_count, encoded_bytes)`.
    fn trim_and_encode(&mut self) -> (usize, Vec<u8>) {
        let mut dropped = 0;
        if self.turns.len() > MAX_PAIRS {
            let excess = self.turns.len() - MAX_PAIRS;
            self.turns.drain(..excess);
            dropped += excess;
        }
        let bytes = encode_turns(&self.turns);
        if bytes.len() <= MAX_FILE_BYTES {
            return (dropped, bytes);
        }
        // Fast path: dropping only the oldest turn usually brings it back under 2 MB.
        if self.turns.len() > 1 && encode_turns(&self.turns[1..]).len() <= MAX_FILE_BYTES {
            self.turns.drain(..1);
            return (dropped + 1, encode_turns(&self.turns));
        }
        // Binary-search the smallest prefix to drop so the serialized file fits MAX_FILE_BYTES.
        let mut lo = if self.turns.len() > 1 { 2 } else { 1 };
        let mut hi = self.turns.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if encode_turns(&self.turns[mid..]).len() <= MAX_FILE_BYTES {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        self.turns.drain(..lo);
        dropped += lo;
        (dropped, encode_turns(&self.turns))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireThread {
    v: u32,
    turns: Vec<WireTurn>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireTurn {
    place: WirePlace,
    question: String,
    outcome: WireOutcome,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum WirePlace {
    Verse {
        book: String,
        chapter: u16,
        verse: u16,
    },
    Frame {
        story: u8,
        frame: u16,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum WireOutcome {
    Asked,
    Answered { text: String },
    Unfinished { text: String, why: UnfinishedReason },
}

fn wire_place(place: &Place) -> WirePlace {
    match place {
        Place::Verse {
            book,
            chapter,
            verse,
        } => WirePlace::Verse {
            book: book.code().to_owned(),
            chapter: chapter.get(),
            verse: verse.get(),
        },
        Place::Frame { story, frame } => WirePlace::Frame {
            story: story.get(),
            frame: frame.get(),
        },
    }
}

fn parse_place(wire: WirePlace) -> Result<Place, ThreadFormatError> {
    match wire {
        WirePlace::Verse {
            book,
            chapter,
            verse,
        } => {
            let book: BookId = book
                .parse()
                .map_err(|e: tc_core::ParseError| ThreadFormatError::InvalidPlace(e.to_string()))?;
            let chapter = ChapterNo::new(chapter)
                .ok_or_else(|| ThreadFormatError::InvalidPlace("chapter 0".to_owned()))?;
            let verse = VerseNo::new(verse)
                .ok_or_else(|| ThreadFormatError::InvalidPlace("verse 0".to_owned()))?;
            Ok(Place::Verse {
                book,
                chapter,
                verse,
            })
        }
        WirePlace::Frame { story, frame } => {
            let story = StoryNo::new(story)
                .ok_or_else(|| ThreadFormatError::InvalidPlace(format!("story {story}")))?;
            Ok(Place::Frame {
                story,
                frame: FrameNo::new(frame),
            })
        }
    }
}

fn encode_turns(turns: &[Turn]) -> Vec<u8> {
    let wire = WireThread {
        v: FORMAT_VERSION,
        turns: turns
            .iter()
            .map(|turn| WireTurn {
                place: wire_place(&turn.place),
                question: turn.question.as_str().to_owned(),
                outcome: match &turn.outcome {
                    Outcome::Asked => WireOutcome::Asked,
                    Outcome::Answered(text) => WireOutcome::Answered { text: text.clone() },
                    Outcome::Unfinished { text, why } => WireOutcome::Unfinished {
                        text: text.clone(),
                        why: *why,
                    },
                },
            })
            .collect(),
    };
    // Plain data with derived `Serialize`: it always serializes.
    let mut bytes = serde_json::to_vec(&wire).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

// ---- ThreadStore ---------------------------------------------------------------------------

/// Why [`ThreadStore::add`] refused a question before writing anything.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddError {
    #[error("place {place:?} does not belong to thread scope {thread:?}")]
    PlaceMismatch { thread: ThreadScope, place: Place },
    #[error("conversation store is closed")]
    Closed,
}

/// Something the caller should be told when loading or writing a thread.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadNotice {
    /// The existing file could not be read as a thread and was moved aside; the thread starts empty.
    SetAside { path: String },
    /// The existing file could not be read as a thread and could not be copied aside (kept in place).
    UnreadableNotSaved { reason: String },
    /// Reading the file failed with an I/O error; the file was left untouched.
    ReadFailed(AppDataError),
}

impl LoadNotice {
    fn unresolved_error(&self) -> Option<AppDataError> {
        match self {
            Self::SetAside { .. } => None,
            Self::UnreadableNotSaved { reason } => Some(AppDataError(reason.clone())),
            Self::ReadFailed(err) => Some(err.clone()),
        }
    }
}

/// The result of loading a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedThread {
    pub thread: Thread,
    pub notice: Option<LoadNotice>,
}

/// Whether a write to disk succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeepOutcome {
    Kept,
    NotDurable(String),
    NotKept(AppDataError),
    DiscardedByClear,
}

impl KeepOutcome {
    pub fn is_kept(&self) -> bool {
        matches!(self, Self::Kept | Self::NotDurable(_))
    }
}

/// How far [`ThreadStore::clear`] got once the file was removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearOutcome {
    Cleared,
    /// The file is gone, but flushing its folder failed (a power cut could undo it).
    NotDurable(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TurnId(u64);

#[derive(Debug)]
enum TicketState {
    Persisted(TurnId),
    NotPersisted { place: Place, question: Question },
}

/// A handle to one asked turn, consumed when the answer finishes (`INV-BTS-THREAD-HAS-ONE-OWNER`).
/// Because it owns the [`ThreadKey`] where the question was asked, finishing can never write to
/// a different project or book.
#[derive(Debug)]
pub struct TurnTicket {
    key: ThreadKey,
    generation: u64,
    state: TicketState,
}

/// The result of recording a question before asking BT Servant.
#[derive(Debug)]
pub struct AddedTurn {
    pub ticket: TurnTicket,
    pub kept: KeepOutcome,
    pub notice: Option<LoadNotice>,
}

/// The result of recording the answer (or unfinished state) for a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedTurn {
    pub outcome: FinalOutcome,
    pub kept: KeepOutcome,
    pub notice: Option<LoadNotice>,
}

enum Msg {
    Load {
        key: ThreadKey,
        reply: oneshot::Sender<LoadedThread>,
    },
    Add {
        key: ThreadKey,
        place: Place,
        question: Question,
        reply: oneshot::Sender<AddedTurn>,
    },
    Finish {
        ticket: TurnTicket,
        outcome: FinalOutcome,
        reply: oneshot::Sender<FinishedTurn>,
    },
    Clear {
        key: ThreadKey,
        reply: oneshot::Sender<Result<ClearOutcome, AppDataError>>,
    },
    Flush {
        reply: oneshot::Sender<()>,
    },
}

/// Single-writer store for BT Servant conversation threads. Clones share one writer task;
/// writes to a thread are serialized and never overlap.
#[derive(Clone)]
pub struct ThreadStore {
    tx: mpsc::UnboundedSender<Msg>,
}

impl ThreadStore {
    /// Opens the thread store over `files`. Must run inside a tokio runtime.
    pub fn open(files: Arc<dyn AppDataFiles>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(Task::new(files).run(rx));
        Self { tx }
    }

    pub async fn load(&self, key: &ThreadKey) -> LoadedThread {
        let (reply, answer) = oneshot::channel();
        if self
            .tx
            .send(Msg::Load {
                key: key.clone(),
                reply,
            })
            .is_err()
        {
            return LoadedThread {
                thread: Thread::empty(),
                notice: Some(LoadNotice::ReadFailed(AppDataError(
                    "conversation store is closed".to_owned(),
                ))),
            };
        }
        answer.await.unwrap_or_else(|_| LoadedThread {
            thread: Thread::empty(),
            notice: Some(LoadNotice::ReadFailed(AppDataError(
                "conversation store is closed".to_owned(),
            ))),
        })
    }

    pub async fn add(
        &self,
        key: &ThreadKey,
        place: Place,
        question: Question,
    ) -> Result<AddedTurn, AddError> {
        if ThreadScope::of(&place) != key.scope {
            return Err(AddError::PlaceMismatch {
                thread: key.scope,
                place,
            });
        }
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Msg::Add {
                key: key.clone(),
                place,
                question,
                reply,
            })
            .map_err(|_| AddError::Closed)?;
        answer.await.map_err(|_| AddError::Closed)
    }

    pub async fn finish(&self, ticket: TurnTicket, outcome: FinalOutcome) -> FinishedTurn {
        let (reply, answer) = oneshot::channel();
        let fallback = outcome.clone();
        if self
            .tx
            .send(Msg::Finish {
                ticket,
                outcome,
                reply,
            })
            .is_err()
        {
            return FinishedTurn {
                outcome: fallback,
                kept: KeepOutcome::NotKept(AppDataError("conversation store is closed".to_owned())),
                notice: None,
            };
        }
        answer.await.unwrap_or_else(|_| FinishedTurn {
            outcome: fallback,
            kept: KeepOutcome::NotKept(AppDataError("conversation store is closed".to_owned())),
            notice: None,
        })
    }

    pub async fn clear(&self, key: &ThreadKey) -> Result<ClearOutcome, AppDataError> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Msg::Clear {
                key: key.clone(),
                reply,
            })
            .map_err(|_| AppDataError("conversation store is closed".to_owned()))?;
        answer
            .await
            .map_err(|_| AppDataError("conversation store is closed".to_owned()))?
    }

    pub async fn flush(&self) {
        let (reply, answer) = oneshot::channel();
        if self.tx.send(Msg::Flush { reply }).is_ok() {
            let _ = answer.await;
        }
    }
}

#[derive(Default)]
struct Slot {
    thread: Thread,
    ids: Vec<TurnId>,
    generation: u64,
    next_id: u64,
}

impl Slot {
    fn alloc_id(&mut self) -> TurnId {
        let id = TurnId(self.next_id);
        self.next_id += 1;
        id
    }

    fn replace_from_disk(&mut self, thread: Thread) {
        // Keeps the ids when the file still holds the cached thread, so an answer still in
        // flight can finish.
        if self.thread == thread && self.ids.len() == thread.len() {
            return;
        }
        self.ids.clear();
        for _ in 0..thread.len() {
            let id = self.alloc_id();
            self.ids.push(id);
        }
        self.thread = thread;
    }
}

struct Task {
    files: Arc<dyn AppDataFiles>,
    slots: HashMap<ThreadKey, Slot>,
}

impl Task {
    fn new(files: Arc<dyn AppDataFiles>) -> Self {
        Self {
            files,
            slots: HashMap::new(),
        }
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Msg>) {
        while let Some(msg) = rx.recv().await {
            match msg {
                Msg::Load { key, reply } => {
                    let res = self.handle_load(&key).await;
                    let _ = reply.send(res);
                }
                Msg::Add {
                    key,
                    place,
                    question,
                    reply,
                } => {
                    let res = self.handle_add(&key, place, question).await;
                    let _ = reply.send(res);
                }
                Msg::Finish {
                    ticket,
                    outcome,
                    reply,
                } => {
                    let res = self.handle_finish(ticket, outcome).await;
                    let _ = reply.send(res);
                }
                Msg::Clear { key, reply } => {
                    let res = self.handle_clear(&key).await;
                    let _ = reply.send(res);
                }
                Msg::Flush { reply } => {
                    let _ = reply.send(());
                }
            }
        }
    }

    async fn load_from_disk(&self, key: &ThreadKey) -> LoadedThread {
        let path = key.path();
        let bytes = match read_file(&self.files, path.clone()).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                return LoadedThread {
                    thread: Thread::empty(),
                    notice: None,
                };
            }
            Err(err) => {
                return LoadedThread {
                    thread: Thread::empty(),
                    notice: Some(LoadNotice::ReadFailed(err)),
                };
            }
        };
        if let Ok(thread) = Thread::from_bytes(key.scope, &bytes) {
            return LoadedThread {
                thread,
                notice: None,
            };
        }
        // Unreadable or invalid thread file: preserve its exact bytes under a new name, never delete.
        let aside = match self.preserve_aside(&path, &bytes).await {
            Ok(aside) => aside,
            Err(err) => {
                return LoadedThread {
                    thread: Thread::empty(),
                    notice: Some(LoadNotice::UnreadableNotSaved {
                        reason: err.to_string(),
                    }),
                };
            }
        };
        // Only remove the original once its bytes are safely written aside.
        let notice = match remove_file(&self.files, path).await {
            Ok(_) => LoadNotice::SetAside {
                path: aside.as_str().to_owned(),
            },
            Err(err) => LoadNotice::UnreadableNotSaved {
                reason: err.to_string(),
            },
        };
        LoadedThread {
            thread: Thread::empty(),
            notice: Some(notice),
        }
    }

    async fn preserve_aside(
        &self,
        path: &AppDataPath,
        bytes: &[u8],
    ) -> Result<AppDataPath, AppDataError> {
        let first = path.unreadable_copy();
        match read_file(&self.files, first.clone()).await? {
            None => {
                write_file(&self.files, first.clone(), bytes.to_vec()).await?;
                return Ok(first);
            }
            Some(existing) if existing == bytes => return Ok(first),
            Some(_) => {}
        }
        let mut n = 2u32;
        loop {
            let candidate = path.with_suffix(&format!(".unreadable.{n}"));
            match read_file(&self.files, candidate.clone()).await? {
                None => {
                    write_file(&self.files, candidate.clone(), bytes.to_vec()).await?;
                    return Ok(candidate);
                }
                Some(existing) if existing == bytes => return Ok(candidate),
                Some(_) => n += 1,
            }
        }
    }

    /// Reads the thread file before every write, so bytes another program put there since the
    /// last read are set aside (or the write is refused) instead of being overwritten by the
    /// cached thread. Reading the thread's own file keeps the cost at the size of that thread.
    async fn ensure_loaded(&mut self, key: &ThreadKey) -> Option<LoadNotice> {
        let loaded = self.load_from_disk(key).await;
        if loaded
            .notice
            .as_ref()
            .and_then(LoadNotice::unresolved_error)
            .is_none()
        {
            let slot = self.slots.entry(key.clone()).or_default();
            slot.replace_from_disk(loaded.thread);
        }
        loaded.notice
    }

    async fn handle_load(&mut self, key: &ThreadKey) -> LoadedThread {
        let loaded = self.load_from_disk(key).await;
        if loaded
            .notice
            .as_ref()
            .and_then(LoadNotice::unresolved_error)
            .is_none()
        {
            let slot = self.slots.entry(key.clone()).or_default();
            slot.replace_from_disk(loaded.thread.clone());
        }
        loaded
    }

    async fn handle_add(&mut self, key: &ThreadKey, place: Place, question: Question) -> AddedTurn {
        let notice = self.ensure_loaded(key).await;
        if let Some(err) = notice.as_ref().and_then(LoadNotice::unresolved_error) {
            let generation = self.slots.get(key).map_or(0, |s| s.generation);
            return AddedTurn {
                ticket: TurnTicket {
                    key: key.clone(),
                    generation,
                    state: TicketState::NotPersisted { place, question },
                },
                kept: KeepOutcome::NotKept(err),
                notice,
            };
        }
        let (generation, turn_id, mut candidate_thread, mut candidate_ids) = {
            let slot = self.slots.entry(key.clone()).or_default();
            let id = slot.alloc_id();
            (slot.generation, id, slot.thread.clone(), slot.ids.clone())
        };
        candidate_thread.turns.push(Turn {
            place,
            question: question.clone(),
            outcome: Outcome::Asked,
        });
        candidate_ids.push(turn_id);
        let (dropped, bytes) = candidate_thread.trim_and_encode();
        if dropped > 0 {
            candidate_ids.drain(..dropped);
        }
        if !candidate_ids.contains(&turn_id) {
            return AddedTurn {
                ticket: TurnTicket {
                    key: key.clone(),
                    generation,
                    state: TicketState::NotPersisted { place, question },
                },
                kept: KeepOutcome::NotKept(AppDataError(
                    "turn does not fit within thread size limit".to_owned(),
                )),
                notice,
            };
        }
        match write_file(&self.files, key.path(), bytes).await {
            Ok(written) => {
                let slot = self.slots.entry(key.clone()).or_default();
                slot.thread = candidate_thread;
                slot.ids = candidate_ids;
                let kept = match written {
                    Written::Durable => KeepOutcome::Kept,
                    Written::NotDurable(reason) => KeepOutcome::NotDurable(reason),
                };
                AddedTurn {
                    ticket: TurnTicket {
                        key: key.clone(),
                        generation,
                        state: TicketState::Persisted(turn_id),
                    },
                    kept,
                    notice,
                }
            }
            Err(err) => AddedTurn {
                ticket: TurnTicket {
                    key: key.clone(),
                    generation,
                    state: TicketState::NotPersisted { place, question },
                },
                kept: KeepOutcome::NotKept(err),
                notice,
            },
        }
    }

    async fn handle_finish(&mut self, ticket: TurnTicket, outcome: FinalOutcome) -> FinishedTurn {
        let slot_generation = self.slots.get(&ticket.key).map_or(0, |s| s.generation);
        if slot_generation != ticket.generation {
            return FinishedTurn {
                outcome,
                kept: KeepOutcome::DiscardedByClear,
                notice: None,
            };
        }
        let notice = self.ensure_loaded(&ticket.key).await;
        if let Some(err) = notice.as_ref().and_then(LoadNotice::unresolved_error) {
            return FinishedTurn {
                outcome,
                kept: KeepOutcome::NotKept(err),
                notice,
            };
        }
        let (mut candidate_thread, mut candidate_ids) = {
            let slot = self.slots.entry(ticket.key.clone()).or_default();
            (slot.thread.clone(), slot.ids.clone())
        };
        let saved_id = match ticket.state {
            TicketState::Persisted(id) => {
                let Some(pos) = candidate_ids.iter().position(|existing| *existing == id) else {
                    return FinishedTurn {
                        outcome,
                        kept: KeepOutcome::NotKept(AppDataError(
                            "turn was evicted before finishing".to_owned(),
                        )),
                        notice,
                    };
                };
                candidate_thread.turns[pos].outcome = outcome.clone().into();
                id
            }
            TicketState::NotPersisted { place, question } => {
                let id = self.slots.entry(ticket.key.clone()).or_default().alloc_id();
                candidate_thread.turns.push(Turn {
                    place,
                    question,
                    outcome: outcome.clone().into(),
                });
                candidate_ids.push(id);
                id
            }
        };
        let (dropped, bytes) = candidate_thread.trim_and_encode();
        if dropped > 0 {
            candidate_ids.drain(..dropped);
        }
        if !candidate_ids.contains(&saved_id) {
            return FinishedTurn {
                outcome,
                kept: KeepOutcome::NotKept(AppDataError(
                    "turn was evicted before finishing".to_owned(),
                )),
                notice,
            };
        }
        match write_file(&self.files, ticket.key.path(), bytes).await {
            Ok(written) => {
                let slot = self.slots.entry(ticket.key).or_default();
                slot.thread = candidate_thread;
                slot.ids = candidate_ids;
                let kept = match written {
                    Written::Durable => KeepOutcome::Kept,
                    Written::NotDurable(reason) => KeepOutcome::NotDurable(reason),
                };
                FinishedTurn {
                    outcome,
                    kept,
                    notice,
                }
            }
            Err(err) => FinishedTurn {
                outcome,
                kept: KeepOutcome::NotKept(err),
                notice,
            },
        }
    }

    async fn handle_clear(&mut self, key: &ThreadKey) -> Result<ClearOutcome, AppDataError> {
        let removed = remove_file(&self.files, key.path()).await?;
        let slot = self.slots.entry(key.clone()).or_default();
        slot.thread = Thread::empty();
        slot.ids.clear();
        slot.generation += 1;
        Ok(match removed {
            Removed::Durable => ClearOutcome::Cleared,
            Removed::NotDurable(reason) => ClearOutcome::NotDurable(reason),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn book_place(book: BookId, chapter: u16, verse: u16) -> Place {
        Place::Verse {
            book,
            chapter: ChapterNo::new(chapter).expect("non-zero chapter"),
            verse: VerseNo::new(verse).expect("non-zero verse"),
        }
    }

    fn arb_reason() -> impl Strategy<Value = UnfinishedReason> {
        prop_oneof![
            Just(UnfinishedReason::Stopped),
            Just(UnfinishedReason::Dropped),
            Just(UnfinishedReason::Offline),
            Just(UnfinishedReason::Refused),
            Just(UnfinishedReason::Failed),
        ]
    }

    fn arb_scope() -> impl Strategy<Value = ThreadScope> {
        prop_oneof![
            (0..BookId::ALL.len()).prop_map(|i| ThreadScope::Book(BookId::ALL[i])),
            Just(ThreadScope::Stories),
        ]
    }

    fn arb_place_for(scope: ThreadScope) -> BoxedStrategy<Place> {
        match scope {
            ThreadScope::Book(book) => (1u16..151, 1u16..177)
                .prop_map(move |(c, v)| book_place(book, c, v))
                .boxed(),
            ThreadScope::Stories => (1u8..=50, 0u16..20)
                .prop_map(|(s, f)| Place::Frame {
                    story: StoryNo::new(s).expect("1..=50"),
                    frame: FrameNo::new(f),
                })
                .boxed(),
        }
    }

    fn arb_turn(scope: ThreadScope) -> impl Strategy<Value = Turn> {
        let outcome = prop_oneof![
            Just(Outcome::Asked),
            ".{0,120}".prop_map(Outcome::Answered),
            (".{0,80}", arb_reason()).prop_map(|(text, why)| Outcome::Unfinished { text, why }),
        ];
        (
            arb_place_for(scope),
            "[a-zA-Z0-9 ?.,'\"\\n-]{1,80}",
            outcome,
        )
            .prop_filter_map("non-blank question", |(place, q, outcome)| {
                Question::new(&q).ok().map(|question| Turn {
                    place,
                    question,
                    outcome,
                })
            })
    }

    proptest! {
        #[test]
        fn thread_file_format_round_trips(
            (scope, turns) in arb_scope().prop_flat_map(|s| {
                (Just(s), proptest::collection::vec(arb_turn(s), 0..25))
            })
        ) {
            let thread = Thread { turns };
            let bytes = thread.to_bytes();
            let value: serde_json::Value = serde_json::from_slice(&bytes).expect("valid JSON");
            prop_assert_eq!(&value["v"], &serde_json::json!(1));
            let decoded = Thread::from_bytes(scope, &bytes).expect("round-trips");
            prop_assert_eq!(decoded, thread);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 12,
            max_shrink_iters: 32,
            ..ProptestConfig::default()
        })]
        #[test]
        fn inv_bts_thread_is_bounded(
            ops in proptest::collection::vec((1u16..151, 1u16..177, 0u8..9), 205..215)
        ) {
            let tit = "TIT".parse::<BookId>().expect("TIT");
            let mut thread = Thread::empty();
            for (idx, (c, v, kind)) in ops.into_iter().enumerate() {
                let outcome = match kind {
                    0..=3 => Outcome::Answered("x".repeat(400)),
                    4..=5 => Outcome::Answered("y".repeat(25_000)),
                    6 => Outcome::Asked,
                    7 => Outcome::Unfinished {
                        text: "partial".to_owned(),
                        why: UnfinishedReason::Stopped,
                    },
                    _ => Outcome::Unfinished {
                        text: String::new(),
                        why: UnfinishedReason::Dropped,
                    },
                };
                thread.turns.push(Turn {
                    place: book_place(tit, c, v),
                    question: Question::new(&format!("Q{idx}")).expect("question"),
                    outcome,
                });
                let (_, bytes) = thread.trim_and_encode();
                prop_assert!(
                    thread.len() <= MAX_PAIRS,
                    "INV-BTS-THREAD-IS-BOUNDED: len {} > {MAX_PAIRS}",
                    thread.len()
                );
                prop_assert!(
                    bytes.len() <= MAX_FILE_BYTES,
                    "INV-BTS-THREAD-IS-BOUNDED: bytes {} > {MAX_FILE_BYTES}",
                    bytes.len()
                );
            }
            let expected_answered: Vec<Pair> = thread
                .turns()
                .iter()
                .filter_map(|t| match t.outcome() {
                    Outcome::Answered(a) => Some(Pair::from_turn(t.place(), t.question(), a.clone())),
                    Outcome::Asked | Outcome::Unfinished { .. } => None,
                })
                .collect();
            let history = thread.history();
            let expected_history = History::from_finished(expected_answered);
            prop_assert_eq!(history.pairs(), expected_history.pairs());
            prop_assert!(history.pairs().len() <= tc_bts::MAX_PAIRS);
        }
    }

    #[test]
    fn thread_drops_oldest_past_200_pairs_and_past_2_mb() {
        let tit = "TIT".parse::<BookId>().expect("TIT");
        let mut thread = Thread::empty();
        for i in 1..=205u16 {
            thread.turns.push(Turn {
                place: book_place(tit, 1, i),
                question: Question::new(&format!("Q{i}")).expect("question"),
                outcome: Outcome::Answered(format!("A{i}")),
            });
            let (_, bytes) = thread.trim_and_encode();
            assert!(thread.len() <= MAX_PAIRS);
            assert!(bytes.len() <= MAX_FILE_BYTES);
        }
        assert_eq!(thread.len(), MAX_PAIRS);
        assert_eq!(thread.turns()[0].question().as_str(), "Q6");

        let mut big = Thread::empty();
        for i in 1..=20u16 {
            big.turns.push(Turn {
                place: book_place(tit, 1, i),
                question: Question::new(&format!("Big{i}")).expect("question"),
                outcome: Outcome::Answered("B".repeat(150 * 1024)),
            });
            let (_, bytes) = big.trim_and_encode();
            assert!(bytes.len() <= MAX_FILE_BYTES);
        }
        assert!(big.len() < 20, "oldest large turns dropped");
        assert_eq!(big.turns().last().unwrap().question().as_str(), "Big20");
    }

    #[test]
    fn bts_error_maps_exhaustively_to_unfinished_reason() {
        let cases = [
            (BtsError::Offline, UnfinishedReason::Offline),
            (BtsError::Dropped, UnfinishedReason::Dropped),
            (BtsError::NotSetUp, UnfinishedReason::Refused),
            (BtsError::KeyRefused, UnfinishedReason::Refused),
            (
                BtsError::Busy {
                    retry_after: None,
                    cause: tc_bts::BusyCause::RateLimit,
                },
                UnfinishedReason::Refused,
            ),
            (
                BtsError::Refused {
                    status: 400,
                    reason: "bad".to_owned(),
                },
                UnfinishedReason::Refused,
            ),
            (BtsError::Server { status: 500 }, UnfinishedReason::Failed),
            (BtsError::Failed, UnfinishedReason::Failed),
            (BtsError::TooLarge, UnfinishedReason::Failed),
            (BtsError::Malformed, UnfinishedReason::Failed),
        ];
        for (err, expected) in cases {
            assert_eq!(UnfinishedReason::from(&err), expected);
        }
    }
}
