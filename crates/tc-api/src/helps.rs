//! The `helps` service (APP-DESIGN §3.7, §3.9, unit B3): the translation helps of one chapter
//! of the open book, and an article. The server reads a book's helps once per open book
//! (`helps_load_one_book`) and answers a chapter from them.

use serde::{Deserialize, Serialize};
use tc_core::BookId;

use crate::ids::{RefPart, Scope, StoryNo};
use crate::model::ArticleBlock;
use crate::shown::Direction;

/// `helps/passage`: the helps of one chapter of the open book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Passage {
    pub at: Scope,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
    pub book: BookId,
    pub chapter: u16,
}

/// The helps panel's tabs for one chapter: each a slot that is ready or says why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct PassageView {
    pub notes: Slot<NoteCard>,
    pub words: Slot<WordCard>,
    pub questions: Slot<QuestionCard>,
    pub simplified: Slot<SimplifiedVerse>,
    /// The repository of the pinned simplified text (`en_ust`): its tab is named after it
    /// (tC4's `simplifiedLabel`), whatever its state.
    pub simplified_pin: Option<String>,
    /// The abbreviation in the metadata of the simplified text that loaded (`GST`): the tab's
    /// name when present (#1045).
    pub simplified_abbreviation: Option<String>,
    /// The language tag of the simplified text that loaded (`ar`): its metadata's, else its
    /// package's (#1139). Its direction is the slot's `dir`.
    pub simplified_lang: Option<String>,
    /// In a project with other verse numbers, the book and place every verse of the chapter
    /// has in the sources' numbering when it is another book (`NEH 1:1`): the chapter's
    /// helps are there and are not shown (tC4's `helpsCrossBook`).
    pub other_book: Option<String>,
}

/// One tab's content, or why it has none (tC4's `SlotState`, D30: absence is stated).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Slot<T> {
    Ready(ReadySlot<T>),
    /// The language's package does not include the resource.
    None,
    /// The pinned resource is not on this computer yet.
    Fetch,
    /// The installed resource has nothing for this book.
    Missing,
    /// A pre-release words-links pin, which is never read.
    OldTwl,
    Error {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct ReadySlot<T> {
    /// The chapter's items, in the resource's order.
    pub items: Vec<T>,
    /// The direction the package that answered reads in: its metadata's, else its gateway's
    /// (#650, #1145); none when neither is known, and the cards then take the page's.
    pub dir: Option<Direction>,
    /// The language tag of the package that answered (`ar`), by the same rule (#1145); none
    /// when neither is known.
    #[serde(default)]
    pub lang: Option<String>,
    /// English answered because the primary language's resource is not on this computer.
    pub fallback: bool,
    /// Rows skipped because they could not be parsed; the rest loaded.
    #[serde(default)]
    pub skipped: u32,
}

/// Where a card's quote is in one source pane: its title in that pane's words, and the
/// tokens of each verse that render it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct PaneFocus {
    /// The pane's id, as `editor/sources` names it.
    pub pane: String,
    /// The pane's rendering of the quote; none when nothing renders it.
    pub title: Option<String>,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub lit: Vec<LitVerse>,
}

/// The tokens of one pane verse that render a quote, by index into its `tokens`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct LitVerse {
    pub verse: RefPart,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub tokens: Vec<u32>,
}

/// A translation note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct NoteCard {
    /// The row's id, unique in the book.
    pub id: String,
    /// The reference as written: chapter and verse parts (`1`, `intro`, `1-3`).
    pub chapter: RefPart,
    pub verse: RefPart,
    /// The original-language quote; empty for an introduction.
    pub quote: String,
    pub occurrence: i32,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub note: Vec<ArticleBlock>,
    /// The Translation Academy article the note names (its slug).
    pub academy: Option<String>,
    /// That article's title, which names the link; none when the resources do not carry it.
    pub academy_title: Option<String>,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub panes: Vec<PaneFocus>,
}

/// A link to a translation words article.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct WordCard {
    pub id: String,
    pub chapter: RefPart,
    pub verse: RefPart,
    /// The original words.
    pub quote: String,
    pub occurrence: i32,
    /// The article's folder, `kt`, `names` or `other`.
    pub category: Option<String>,
    /// The article's name, which opens it.
    pub slug: String,
    /// The article's first paragraph: the card's body. Empty when the resources do not carry
    /// the article.
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub intro: Vec<ArticleBlock>,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub panes: Vec<PaneFocus>,
}

/// A comprehension question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct QuestionCard {
    pub id: String,
    pub chapter: RefPart,
    pub verse: RefPart,
    pub question: String,
    pub response: String,
}

/// One verse of the simplified text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct SimplifiedVerse {
    pub key: RefPart,
    pub text: String,
    /// In a project with other verse numbers, the source verse it shows (`1:17`), which the
    /// tab labels it with; `key` is the project's verse.
    pub source: Option<String>,
}

/// `helps/article`: a Translation Academy or Translation Words article of the open book's
/// helps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Article {
    pub at: Scope,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
    pub book: BookId,
    pub link: ArticleLink,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ArticleLink {
    /// A note's article: its slug.
    Academy { slug: String },
    /// A word's article.
    Words {
        category: Option<String>,
        slug: String,
    },
}

/// An article, or the statement that the pinned resources do not carry it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ArticleView {
    Found {
        title: String,
        /// Where the article is in its repository, as tC4 names it (`payload/kt/god.md`,
        /// `translate/figs-abstractnouns/01.md`): the Check drawer ends with it. A reply
        /// without one (an older server's) draws no line.
        #[serde(default)]
        path: String,
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
        blocks: Vec<ArticleBlock>,
        dir: Direction,
        /// The language tag of the package the article came from (#1145). A reply without one
        /// (an older server's) sets none.
        #[serde(default)]
        lang: Option<String>,
    },
    Missing,
}

/// `helps/story`: the helps of one story of the open Open Bible Stories project: the passage
/// of `helps/passage` with the story as the chapter and the frame as the verse (0 is the
/// title), so the helps panel is one component for both kinds of project (tC4 `unitRef`).
/// The cards carry no pane focus: a story has one source text, and a frame's focus is the
/// frame. Its `simplified` slot is `None`, because there is no simplified story.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Story {
    pub at: Scope,
    pub story: StoryNo,
}

/// `helps/storyArticle`: a Translation Academy or Translation Words article of the open
/// story project's helps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoryArticle {
    pub at: Scope,
    pub link: ArticleLink,
}
