//! Wire types for BT Servant in the helps panel (J33, #1116).

use std::fmt;

use serde::{Deserialize, Serialize};
use tc_core::BookId;

use crate::ids::{ProjectId, RequestId, Scope, StoryNo};

/// Maximum length of a question sent to BT Servant, in Unicode scalar values.
pub const MAX_QUESTION_CHARS: usize = 4_000;

/// Identifier of one in-flight BT Servant question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(transparent)]
pub struct BtsAskId(u64);

impl BtsAskId {
    pub const fn new(n: u64) -> Self {
        Self(n)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for BtsAskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Why a BT Servant question text was refused at the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BtsQuestionError {
    #[error("the question is empty")]
    Empty,
    #[error("the question is longer than {MAX_QUESTION_CHARS} characters")]
    TooLong,
}

/// A non-blank question bounded by [`MAX_QUESTION_CHARS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BtsQuestion(String);

impl BtsQuestion {
    pub fn parse(text: &str) -> Result<Self, BtsQuestionError> {
        if text.trim().is_empty() {
            Err(BtsQuestionError::Empty)
        } else if text.chars().count() > MAX_QUESTION_CHARS {
            Err(BtsQuestionError::TooLong)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BtsQuestion {
    type Error = BtsQuestionError;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<BtsQuestion> for String {
    fn from(question: BtsQuestion) -> Self {
        question.0
    }
}

#[cfg(feature = "proptest")]
impl proptest::arbitrary::Arbitrary for BtsQuestion {
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;
    fn arbitrary_with((): ()) -> Self::Strategy {
        use proptest::prelude::*;
        "[a-zA-Z0-9 ?.,'-]{1,80}"
            .prop_filter_map("non-blank question", |s| Self::parse(&s).ok())
            .boxed()
    }
}

/// Which conversation thread in a project a query or clear targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BtsScope {
    Book {
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
        book: BookId,
    },
    Stories,
}

/// Why a BT Servant place was refused at the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BtsPlaceError {
    #[error("chapter must be 1 or higher")]
    ZeroChapter,
    #[error("verse must be 1 or higher")]
    ZeroVerse,
}

/// What a BT Servant question is about: a verse, or a frame of an Open Bible Story.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "WirePlace", into = "WirePlace")]
pub enum BtsPlace {
    Verse {
        book: BookId,
        chapter: u16,
        verse: u16,
    },
    Frame {
        story: StoryNo,
        frame: u16,
    },
}

impl BtsPlace {
    pub fn verse(book: BookId, chapter: u16, verse: u16) -> Result<Self, BtsPlaceError> {
        if chapter == 0 {
            return Err(BtsPlaceError::ZeroChapter);
        }
        if verse == 0 {
            return Err(BtsPlaceError::ZeroVerse);
        }
        Ok(Self::Verse {
            book,
            chapter,
            verse,
        })
    }

    pub fn scope(self) -> BtsScope {
        match self {
            Self::Verse { book, .. } => BtsScope::Book { book },
            Self::Frame { .. } => BtsScope::Stories,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum WirePlace {
    Verse {
        book: BookId,
        chapter: u16,
        verse: u16,
    },
    Frame {
        story: StoryNo,
        frame: u16,
    },
}

impl TryFrom<WirePlace> for BtsPlace {
    type Error = BtsPlaceError;
    fn try_from(wire: WirePlace) -> Result<Self, Self::Error> {
        match wire {
            WirePlace::Verse {
                book,
                chapter,
                verse,
            } => Self::verse(book, chapter, verse),
            WirePlace::Frame { story, frame } => Ok(Self::Frame { story, frame }),
        }
    }
}

impl From<BtsPlace> for WirePlace {
    fn from(place: BtsPlace) -> Self {
        match place {
            BtsPlace::Verse {
                book,
                chapter,
                verse,
            } => Self::Verse {
                book,
                chapter,
                verse,
            },
            BtsPlace::Frame { story, frame } => Self::Frame { story, frame },
        }
    }
}

#[cfg(feature = "proptest")]
impl proptest::arbitrary::Arbitrary for BtsPlace {
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;
    fn arbitrary_with((): ()) -> Self::Strategy {
        use proptest::prelude::*;
        prop_oneof![
            (crate::arb::book(), 1u16..=150, 1u16..=176).prop_map(|(book, chapter, verse)| {
                Self::Verse {
                    book,
                    chapter,
                    verse,
                }
            }),
            (any::<StoryNo>(), 0u16..=50).prop_map(|(story, frame)| Self::Frame { story, frame }),
        ]
        .boxed()
    }
}

/// Availability and consent state of BT Servant for this installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BtsStatusView {
    pub available: bool,
    pub told: bool,
    pub stories_enabled: bool,
}

/// Notice emitted when loading a thread file encountered an issue on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum ThreadNotice {
    SetAside,
    UnreadableNotSaved,
    ReadFailed,
}

/// Why an answer in a persisted thread did not finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum BtsUnfinishedReason {
    Stopped,
    Dropped,
    Offline,
    Refused,
    Failed,
}

/// Why an in-flight BT Servant ask failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum BtsFailureKind {
    KeyRefused,
    Busy,
    Failed,
    Dropped,
    Offline,
    Unreadable,
    NotSetUp,
}

/// Outcome of a turn stored in a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BtsTurnOutcome {
    Asked,
    Answered {
        text: String,
    },
    Unfinished {
        text: String,
        why: BtsUnfinishedReason,
    },
}

/// One question and its outcome in a conversation thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BtsTurn {
    pub place: BtsPlace,
    pub question: String,
    pub outcome: BtsTurnOutcome,
}

/// Snapshot of an active ask currently in flight for a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct ActiveAskView {
    pub ask: BtsAskId,
    pub project: ProjectId,
    pub scope: BtsScope,
    pub place: BtsPlace,
    pub question: String,
    pub so_far: String,
    pub queued: bool,
}

/// `bts/thread`: read a book's or story project's conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadQuery {
    pub at: Scope,
    pub scope: BtsScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct ThreadView {
    pub status: BtsStatusView,
    pub turns: Vec<BtsTurn>,
    pub active: Option<ActiveAskView>,
    pub notice: Option<ThreadNotice>,
}

/// `bts/ask`: send a question about the verse or frame in focus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ask {
    pub at: Scope,
    pub request: RequestId,
    pub place: BtsPlace,
    pub question: BtsQuestion,
    pub told: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct AskStarted {
    pub ask: BtsAskId,
    pub kept: bool,
    pub notice: Option<ThreadNotice>,
}

/// `bts/stop`: stop the active BT Servant answer on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stop {
    pub request: RequestId,
    pub ask: Option<BtsAskId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct StopView {
    pub stopped: bool,
}

/// `bts/clear`: remove the local conversation thread for one book or story project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Clear {
    pub at: Scope,
    pub request: RequestId,
    pub scope: BtsScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct ClearView {
    pub cleared: bool,
    pub durable: bool,
}

/// Events emitted on the app event bus for BT Servant streaming and consent state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BtsEvent {
    NoticeAccepted,
    Queued {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
    },
    Working {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
    },
    Piece {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
        text: String,
    },
    Done {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
        answer: String,
        kept: bool,
        notice: Option<ThreadNotice>,
    },
    Stopped {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
        so_far: String,
        kept: bool,
        notice: Option<ThreadNotice>,
    },
    Failed {
        ask: BtsAskId,
        project: ProjectId,
        scope: BtsScope,
        so_far: String,
        reason: BtsFailureKind,
        kept: bool,
        notice: Option<ThreadNotice>,
    },
    Cleared {
        project: ProjectId,
        scope: BtsScope,
    },
}
