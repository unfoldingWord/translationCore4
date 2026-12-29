//! Creating a project and adding books to it (unit C6; `tC4:src/views/modals/NewBible.jsx`,
//! `NewObs.jsx`, `AddBook.jsx`). Every write carries a `RequestId`, and the dialogs send one
//! request for each press of their button, which they disable while it runs (APP-DESIGN A-27).
//!
//! A project is created whole or not at all: its details, its settings and its pins are one
//! batch in a staging folder that is renamed into place without replacing anything (R2).

use serde::{Deserialize, Serialize};
use tc_core::BookId;

use crate::ids::{ProjectRef, RequestId, UploadId};
use crate::refusal::CreateRefusal;
use crate::shown::Direction;

/// The version of the bundled drafting sources that Add a book names (tC4 `SUITE_VERSION`).
/// tc-app's tests hold it to the pins a new project gets.
pub const SUITE_VERSION: &str = "v92";

/// What New Bible and New Open Bible Stories ask for (tC4's `np`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Details {
    pub name: String,
    pub language_name: String,
    /// The language code the project keeps: a tag a Scripture Burrito can hold.
    pub code: String,
    /// Door43's code for the language, when the Code box holds another because a Burrito
    /// cannot hold Door43's (owner's answer to Q35). The project keeps it beside its own.
    pub door43_code: Option<String>,
    pub direction: Direction,
    pub font: String,
}

impl Details {
    /// The folder the project's name makes (tC4 `validateNewBible`): the name in lower case
    /// with every run of other characters than `a` to `z` and `0` to `9` turned into one `_`,
    /// else the code the same way. The dialog shows the refusal before it sends anything, and
    /// the server checks again.
    pub fn folder(&self) -> Result<ProjectRef, CreateRefusal> {
        if self.name.trim().is_empty() {
            return Err(CreateRefusal::NameRequired);
        }
        if self.code.trim().is_empty() {
            return Err(CreateRefusal::CodeRequired);
        }
        let abbr = slug(&self.name);
        let abbr = if abbr.is_empty() {
            slug(&self.code)
        } else {
            abbr
        };
        // A slug is ASCII letters, digits and `_`: always a folder name on every system.
        ProjectRef::parse(&abbr).map_err(|_| CreateRefusal::AbbrRequired)
    }
}

/// tC4's `slug`: `value.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '')`.
fn slug(value: &str) -> String {
    let mut out = String::new();
    for c in value.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_owned()
}

/// `create/bible`: New Bible's Create.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Bible {
    pub request: RequestId,
    pub details: Details,
    /// A standard versification's name; `eng` unless the person chose another.
    pub versification: String,
    /// The USFM files a project from USFM files starts with (J9c): each one a book, made with
    /// the project in one write, or no project at all. Empty for a blank project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<UsfmFile>,
    /// The Scripture Burrito a project from a Burrito starts with (J9d), as `create/readBurrito`
    /// read it: its books, sidecars, metadata and other files, made with the project in one
    /// write. A Burrito with its own versification keeps it, and `versification` is not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burrito: Option<BurritoCreate>,
    /// The checking (gateway) language chosen at creation (#1120). `None` uses the bundled
    /// English suite. Ignored when a Scripture Burrito carries its own pins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<crate::resources::GatewayRef>,
}

/// The Burrito upload and the edited abbreviation, copyright and license files sent at Create.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BurritoCreate {
    pub upload: UploadId,
    pub meta: BurritoMeta,
}

/// What a Scripture Burrito lets the translator see and edit in New Bible (#951): its
/// abbreviation, its copyright (statements, license links/files, or public domain), and any
/// carried license files.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BurritoMeta {
    pub abbreviation: String,
    pub copyright: BurritoCopyright,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub license_files: Vec<BurritoLicenseFile>,
}

/// `copyright` of a Scripture Burrito: mutually exclusive in SB 1.0 (`publicDomain: true`,
/// `shortStatements`, or `licenses`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BurritoCopyright {
    #[default]
    PublicDomain,
    ShortStatements(
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::some_few()"))]
        Vec<CopyrightStatement>,
    ),
    Licenses(
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::some_few()"))]
        Vec<CopyrightLicense>,
    ),
}

/// One entry of `copyright.shortStatements`, keeping its optional language tag and MIME type.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CopyrightStatement {
    pub statement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mimetype: Option<String>,
}

/// One entry of `copyright.licenses`: either a URL or an ingredient path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CopyrightLicense {
    Url(String),
    Ingredient(String),
}

/// One carried UTF-8 license file shown for editing in New Bible from a Scripture Burrito.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BurritoLicenseFile {
    pub path: String,
    pub text: String,
}

/// `create/readBurrito`: New Bible from a Scripture Burrito (J9d) opens, checks and reads the
/// picked `.zip` before the fields open (STORAGE §10.2 R1–R2, §13). Nothing is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadBurrito {
    pub upload: UploadId,
}

/// `create/reviewBurritoBooks`: validate a Burrito and classify its books against the
/// project's books and context (#952). The review imports nothing and keeps the upload;
/// its stamp binds Add to the source and receiving context the person reviewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewBurritoBooks {
    pub project: ProjectRef,
    pub upload: UploadId,
}

/// The existing New Bible reader's findings and one verdict per book, in the same order.
/// An existing book, including one the project removed, uses USFM's `Exists` refusal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BurritoBookReview {
    pub found: BurritoFound,
    pub review: crate::ids::BurritoReviewId,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub differences: Vec<BurritoDifference>,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub references: Vec<BurritoReferenceDifference>,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub rows: Vec<UsfmVerdict>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum BurritoDifferenceKind {
    Language,
    Identity,
    Versification,
    Sources,
    Metadata,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BurritoDifference {
    pub kind: BurritoDifferenceKind,
    pub field: String,
    pub current: Option<String>,
    pub incoming: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum BurritoReferenceProblem {
    Missing,
    NumberedElsewhere,
    NeedsReview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BurritoReferenceDifference {
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
    pub book: BookId,
    pub reference: String,
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub mapped_to: Vec<String>,
    pub problem: BurritoReferenceProblem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddBurritoBooks {
    pub request: RequestId,
    pub project: ProjectRef,
    pub upload: UploadId,
    pub review: crate::ids::BurritoReviewId,
    #[cfg_attr(
        feature = "proptest",
        proptest(strategy = "proptest::collection::vec(crate::arb::book(), 0..4)")
    )]
    pub books: Vec<BookId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BurritoAddOutcome {
    Added(UsfmAdded),
    ReviewChanged {
        review: Box<BurritoBookReview>,
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
        rows: Vec<UsfmRow>,
    },
}

/// What a Scripture Burrito brings to New Bible: the fields as its `metadata.json` fills
/// them, which the person can change, and what the project will hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BurritoFound {
    pub details: Details,
    pub meta: BurritoMeta,
    /// The versification the books fit, which the person can change (H13); `None` when the
    /// Burrito has its own `vrs.json`, which is kept byte for byte and offers no choice.
    pub guess: Option<crate::import::SchemeGuess>,
    #[cfg_attr(
        feature = "proptest",
        proptest(strategy = "proptest::collection::vec(crate::arb::book(), 0..4)")
    )]
    pub books: Vec<BookId>,
    /// The other files the project keeps as they are (front matter, a license), by their path.
    #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::few()"))]
    pub carried: Vec<String>,
    /// Whether the Burrito already carries pin records (`ingredients/checking/resources.json`).
    /// When true, New Bible keeps those pins instead of offering a gateway picker (#766, #1120).
    #[serde(default)]
    pub has_pins: bool,
}

/// `create/guessUsfm`: the versification the files' verse counts fit best (ruling H13), which
/// New Bible from USFM files offers as its default. The person can choose another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GuessUsfm {
    pub files: Vec<UsfmFile>,
}

/// `create/obs`: New Open Bible Stories' Create.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Obs {
    pub request: RequestId,
    pub details: Details,
    /// The Markdown story files (`.md` or `.zip`) a project from Markdown starts with (#967).
    /// Empty for a blank OBS project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<MarkdownFile>,
    /// The checking (gateway) language chosen at creation (#1120). `None` uses the bundled
    /// English suite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<crate::resources::GatewayRef>,
}

/// The project a create made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub project: ProjectRef,
}

/// `create/addBlankBooks`: Add a book, "Start a blank book". Each book is seeded from the
/// project's pinned literal Bible (tC4 `seedInitialUsfm`), or from the book's own chapters
/// and verses when the project has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddBlankBooks {
    pub request: RequestId,
    pub project: ProjectRef,
    #[cfg_attr(
        feature = "proptest",
        proptest(strategy = "proptest::collection::vec(crate::arb::book(), 0..4)")
    )]
    pub books: Vec<BookId>,
}

/// The books a request added: those of the request the project did not hold already. tC4
/// skips a book the project holds, "fresh server truth wins".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct BooksAdded {
    #[cfg_attr(
        feature = "proptest",
        proptest(strategy = "proptest::collection::vec(crate::arb::book(), 0..4)")
    )]
    pub added: Vec<BookId>,
}

/// A USFM file the UI uploaded (`POST /api/v1/uploads`, flow `usfm`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsfmFile {
    pub upload: UploadId,
    /// The name the person's file had, for the row and for History.
    pub name: String,
}

/// An OBS Markdown `.md` or `.zip` file the UI uploaded (`POST /api/v1/uploads`, flow `import`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarkdownFile {
    pub upload: UploadId,
    /// The name the person's file had, for the row and for History.
    pub name: String,
}

/// `create/reviewMarkdown`: what one uploaded `.md` or `.zip` file holds for New Open Bible
/// Stories (#967).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewMarkdown {
    pub file: MarkdownFile,
}

/// What an uploaded `.md` or `.zip` file holds for New Open Bible Stories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MarkdownVerdict {
    /// Valid story numbers (`1..=50`) found in this file, sorted ascending.
    Stories {
        #[cfg_attr(
            feature = "proptest",
            proptest(strategy = "proptest::collection::vec(1u8..=50, 0..4)")
        )]
        stories: Vec<u8>,
    },
    Refused(MarkdownProblem),
}

/// Why an uploaded `.md` or `.zip` file cannot be imported into New Open Bible Stories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MarkdownProblem {
    /// The file is not UTF-8 text.
    NotText,
    /// A `.zip` or folder has no `NN.md` story files.
    NoStories,
    /// A story file failed to decode; `reason` names the 1-based line number.
    Damaged { reason: String },
    /// An earlier file or entry already claimed this story number.
    TwoFiles {
        #[cfg_attr(feature = "proptest", proptest(strategy = "1u8..=50"))]
        story: u8,
        first: String,
    },
}

impl MarkdownProblem {
    /// The catalog key of the row's sentence.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::NotText => "newObs.mdNotText",
            Self::NoStories => "newObs.mdNoStories",
            Self::Damaged { .. } => "newObs.mdDamaged",
            Self::TwoFiles { .. } => "newObs.mdTwoFiles",
        }
    }

    /// The values of the sentence's placeholders, for the file named `file`.
    #[must_use]
    pub fn vars(&self, file: &str) -> Vec<(&'static str, String)> {
        match self {
            Self::NotText | Self::NoStories => vec![("file", file.to_owned())],
            Self::Damaged { reason } => {
                vec![("file", file.to_owned()), ("reason", reason.clone())]
            }
            Self::TwoFiles { story, first } => vec![
                ("first", first.clone()),
                ("file", file.to_owned()),
                ("story", story.to_string()),
            ],
        }
    }
}

/// Whether `path` inside an OBS folder or `.zip` names a story Markdown file (`NN.md`,
/// ignoring hidden entries, `front/` and `back/` directories, and non-story files such as
/// `README.md` or `CONTRIBUTING.md`).
#[must_use]
pub fn is_obs_story_markdown_path(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if lower.split('/').any(|seg| seg.starts_with('.')) {
        return false;
    }
    let Some(stem_ext) = lower.rsplit('/').next() else {
        return false;
    };
    let Some(stem) = stem_ext.strip_suffix(".md") else {
        return false;
    };
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let has_dir =
        |dir: &str| lower.starts_with(&format!("{dir}/")) || lower.contains(&format!("/{dir}/"));
    !has_dir("front") && !has_dir("back")
}

/// `create/reviewUsfm`: what one uploaded file is, the moment it lands (tC4 `classifyUsfmFiles`'
/// damage checks, one call for each file so a finding stays with its file). Whether the book is
/// in the project already, or two files are one book, is the dialog's own check on the books.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewUsfm {
    pub file: UsfmFile,
}

/// What a file is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsfmVerdict {
    /// A book of the Bible the file can add.
    Book {
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
        book: BookId,
    },
    Refused(UsfmProblem),
}

/// Why a file cannot be added. The words are tC4's where it has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsfmProblem {
    /// No `\id` line that names a book of the Bible.
    NoId,
    /// The file is not UTF-8 text.
    NotText,
    /// The file does not cut into chapters and verses; `reason` says where.
    Damaged { reason: String },
    /// The project holds the book, or removed it: Import replaces a book.
    Exists {
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
        book: BookId,
    },
    /// An earlier file of the request is the same book.
    TwoFiles {
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
        book: BookId,
        first: String,
    },
}

impl UsfmProblem {
    /// The catalog key of the row's sentence.
    pub fn key(&self) -> &'static str {
        match self {
            Self::NoId => "importer.usfm.noId",
            Self::NotText => "importer.usfm.notText",
            Self::Damaged { .. } => "addBook.usfmDamaged",
            Self::Exists { .. } => "addBook.usfmExistsUpdate",
            Self::TwoFiles { .. } => "importer.usfm.twoFiles",
        }
    }

    /// The values of the sentence's placeholders, for the file named `file`. `book_name` names
    /// a book in the language the sentence is shown in, which the wire does not know (#1043).
    pub fn vars(
        &self,
        file: &str,
        book_name: impl Fn(BookId) -> String,
    ) -> Vec<(&'static str, String)> {
        match self {
            Self::NoId | Self::NotText => vec![("file", file.to_owned())],
            Self::Damaged { reason } => {
                vec![("file", file.to_owned()), ("reason", reason.clone())]
            }
            Self::Exists { book } => vec![("name", book_name(*book))],
            Self::TwoFiles { book, first } => vec![
                ("first", first.clone()),
                ("file", file.to_owned()),
                ("code", book.code().to_owned()),
            ],
        }
    }
}

/// The books that the files of one request claim, in order (tC4 `classifyUsfmFiles`): the first
/// file of a book keeps it and a later file of the same book is refused as the second; a book
/// the project holds is refused too. The dialog runs this on the verdicts of its files so a
/// row's words follow every add and remove, and the server runs it again on the request.
#[derive(Debug, Clone, Default)]
pub struct Claims(std::collections::BTreeMap<BookId, String>);

impl Claims {
    /// File `name` is the book `book`; `held` says whether the project holds the book.
    pub fn claim(&mut self, name: &str, book: BookId, held: bool) -> Result<BookId, UsfmProblem> {
        if let Some(first) = self.0.get(&book) {
            return Err(UsfmProblem::TwoFiles {
                book,
                first: first.clone(),
            });
        }
        self.0.insert(book, name.to_owned());
        if held {
            Err(UsfmProblem::Exists { book })
        } else {
            Ok(book)
        }
    }
}

/// `create/addUsfmBooks`: Add books from USFM files. Each file that can be added is one batch,
/// whole or absent (tC4 #767); the others are refused in their own rows and the rest still
/// add. An uploaded file is deleted once its row is answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddUsfmBooks {
    pub request: RequestId,
    pub project: ProjectRef,
    pub files: Vec<UsfmFile>,
}

/// One row of the answer, in the request's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct UsfmRow {
    pub name: String,
    pub outcome: UsfmOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsfmOutcome {
    Added {
        #[cfg_attr(feature = "proptest", proptest(strategy = "crate::arb::book()"))]
        book: BookId,
    },
    Refused(UsfmProblem),
    /// The file was read and the store did not write it; nothing of it is in the project.
    NotAdded {
        reason: String,
    },
}

/// The answer of `create/addUsfmBooks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct UsfmAdded {
    pub rows: Vec<UsfmRow>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(name: &str, code: &str) -> Details {
        Details {
            name: name.to_owned(),
            language_name: String::new(),
            code: code.to_owned(),
            door43_code: None,
            direction: Direction::Ltr,
            font: String::new(),
        }
    }

    #[test]
    fn the_first_file_of_a_book_keeps_it_and_a_held_book_is_refused() {
        let mut claims = Claims::default();
        let titus = BookId::Titus;
        assert_eq!(claims.claim("a.usfm", titus, false), Ok(titus));
        assert_eq!(
            claims.claim("b.usfm", titus, false),
            Err(UsfmProblem::TwoFiles {
                book: titus,
                first: "a.usfm".into()
            })
        );
        assert_eq!(
            claims.claim("c.usfm", BookId::Jude, true),
            Err(UsfmProblem::Exists { book: BookId::Jude })
        );
        // A file refused as held still claims its book, as tC4's `fileOf` does.
        assert_eq!(
            claims.claim("d.usfm", BookId::Jude, true),
            Err(UsfmProblem::TwoFiles {
                book: BookId::Jude,
                first: "c.usfm".into()
            })
        );
    }

    #[test]
    fn the_folder_is_tc4s_slug_of_the_name_else_of_the_code() {
        let folder = |name, code| details(name, code).folder().map(|f| f.as_str().to_owned());
        assert_eq!(folder("Kanuri Bible", "kr"), Ok("kanuri_bible".to_owned()));
        assert_eq!(folder("  --Åre 2!!  ", "x"), Ok("re_2".to_owned()));
        assert_eq!(folder("Библия", "x-ug"), Ok("x_ug".to_owned()));
        assert_eq!(folder("Библия", "кр"), Err(CreateRefusal::AbbrRequired));
        assert_eq!(folder("", "kr"), Err(CreateRefusal::NameRequired));
        assert_eq!(folder("Kanuri", " "), Err(CreateRefusal::CodeRequired));
    }

    #[test]
    fn obs_story_markdown_path_accepts_only_numbered_stories() {
        assert!(is_obs_story_markdown_path("01.md"));
        assert!(is_obs_story_markdown_path("en_obs/content/50.MD"));
        assert!(is_obs_story_markdown_path(r"en_obs\content\09.md"));
        assert!(!is_obs_story_markdown_path("en_obs/README.md"));
        assert!(!is_obs_story_markdown_path("en_obs/CONTRIBUTING.md"));
        assert!(!is_obs_story_markdown_path("en_obs/content/_sidebar.md"));
        assert!(!is_obs_story_markdown_path("en_obs/content/front/01.md"));
        assert!(!is_obs_story_markdown_path("en_obs/content/back/01.md"));
        assert!(!is_obs_story_markdown_path(".git/01.md"));
        assert!(!is_obs_story_markdown_path("01.txt"));
    }
}
