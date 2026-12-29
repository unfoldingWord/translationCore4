//! The forms of Home's dialogs (unit B2): New Bible and New Open Bible Stories (tC4's `np`),
//! Add a book (`ab`, its first step) and Import (`im`, its first step). Pure; C6 and F1 add
//! the steps after the first and the creates.

use std::collections::{BTreeMap, BTreeSet};

use tc_api::create::{
    BurritoCopyright, BurritoCreate, BurritoFound, BurritoLicenseFile, BurritoMeta, Claims,
    CopyrightLicense, CopyrightStatement, Details, MarkdownFile, MarkdownProblem, MarkdownVerdict,
    UsfmFile, UsfmProblem, UsfmVerdict,
};
use tc_api::home::{HomeCard, LanguageSuggestion};
use tc_api::ids::{JobId, ProjectRef, RequestId, UploadId};
use tc_api::import::SchemeGuess;
use tc_api::refusal::CreateRefusal;
use tc_api::resources::{GatewayListItem, GatewayPackage, GatewayRef, Seen};
use tc_api::shown::{Direction, Known};
use tc_core::BookId;

/// The chapters of each book in canonical order (tC4 `BOOK_CHAPTERS`).
pub const CHAPTERS: [u16; 66] = [
    50, 40, 27, 36, 34, 24, 21, 4, 31, 24, 22, 25, 29, 36, 10, 13, 10, 42, 150, 31, 12, 8, 66, 52,
    5, 48, 12, 14, 3, 9, 1, 4, 7, 3, 3, 3, 2, 14, 4, 28, 16, 24, 21, 28, 16, 16, 13, 6, 6, 4, 4, 5,
    3, 6, 4, 3, 1, 13, 5, 5, 3, 5, 1, 1, 1, 22,
];

/// The chapters of `book`.
pub fn chapters(book: BookId) -> u16 {
    CHAPTERS
        .get(usize::from(book.ordinal()) - 1)
        .copied()
        .unwrap_or_default()
}

/// The line under the book picker (tC4 `addBook.info`, `addBook.infoOne`): a book of one
/// chapter says "1 chapter" and not "1 chapters" (#577).
pub fn book_info_key(book: BookId) -> crate::i18n::Key {
    if chapters(book) == 1 {
        crate::i18n::keys::add_book::INFO_ONE
    } else {
        crate::i18n::keys::add_book::INFO
    }
}

/// The fonts New Bible offers (`SCRIPT_FONTS`, `tC4:src/state.jsx:327`).
pub const SCRIPT_FONTS: [&str; 5] = [
    "Noto Sans (default)",
    "Charis SIL",
    "Scheherazade New — Arabic script",
    "Awami Nastaliq — Nastaliq",
    "Padauk — Myanmar",
];

/// Which project a new-project form makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    Bible,
    Stories,
}

/// Typed lifecycle for downloading a chosen gateway language before creating a project (#1120).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CreateGatewayState {
    #[default]
    Idle,
    /// Waiting for the internet question (`Pending::CreateProject`).
    AskingInternet,
    /// `resources/downloadGateway` request is in flight.
    StartingDownload,
    /// `resources/downloadGateway` job is running.
    Downloading {
        job: JobId,
        repo: Option<String>,
        cancelling: bool,
    },
    /// `create/bible` or `create/obs` is in flight.
    Creating,
}

/// The default gateway language bundled with the app (`en::unfoldingWord`).
pub fn default_english_gateway() -> GatewayRef {
    GatewayRef {
        language: "en".to_owned(),
        owner: "unfoldingWord".to_owned(),
    }
}

/// Whether `gateway` is the bundled English gateway (`en::unfoldingWord`).
pub fn is_default_english(gateway: &GatewayRef) -> bool {
    gateway.language.eq_ignore_ascii_case("en")
        && gateway.owner.eq_ignore_ascii_case("unfoldingWord")
}

fn default_english_item() -> GatewayListItem {
    GatewayListItem {
        package: GatewayPackage {
            gateway: default_english_gateway(),
            name: "English".to_owned(),
            autonym: "English".to_owned(),
            direction: Direction::Ltr,
            seen: Seen {
                tn: String::new(),
                tw: String::new(),
                ta: String::new(),
            },
        },
        downloaded: true,
    }
}

/// tC4's `np`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProjectForm {
    pub kind: NewKind,
    pub name: String,
    pub lang_name: String,
    pub code: String,
    /// Door43's code of the chosen language when the Code box holds another (Q35): the
    /// project keeps it beside its own (C6 stores it).
    pub door43_code: Option<String>,
    /// The Door43 code a chosen language has when no code could be made of it (Q35).
    pub unusable_code: Option<String>,
    pub dir: Direction,
    pub font: String,
    pub versification: String,
    pub versifications: Vec<String>,
    /// Why the versification list could not be read: the picker holds `eng` alone and says so.
    pub versifications_error: Option<String>,
    pub show_advanced: bool,
    pub busy: bool,
    pub error: Option<String>,
    /// The id of the attempt in flight or lost, kept so that a press after a lost reply is
    /// answered from the server's reply cache and creates nothing twice (A-27). An edit or an
    /// answer ends the attempt.
    pub request: Option<RequestId>,
    /// Where New Bible or New Open Bible Stories is: how to start, the files, then the fields.
    pub step: NewStep,
    /// The files a project from USFM files starts with (J9c); none for a blank project.
    pub usfm: UsfmFiles,
    /// The Markdown/zip files an OBS project starts with (J32); none for a blank project.
    pub markdown: MarkdownFiles,
    /// What the files' verse counts made of the versification (H13), for the note.
    pub guess: Option<SchemeGuess>,
    /// The Scripture Burrito a project from a Burrito starts with (J9d).
    pub burrito: BurritoPick,
    /// How many Burritos were picked in this opening: an answer for an earlier one, which
    /// comes after Back or another pick, changes nothing.
    burrito_picks: u32,
    /// The chosen checking (gateway) language (#1120); defaults to bundled English.
    pub gateway: GatewayRef,
    /// The effective gateway list loaded on open (and updated after online refresh).
    pub gateways: Vec<GatewayListItem>,
    /// Lifecycle of downloading the chosen gateway language and creating the project (#1120).
    pub gateway_state: CreateGatewayState,
    /// Whether the most recent gateway download was cancelled by the user.
    pub gateway_cancelled: bool,
    /// Gateway key (`language::owner`) whose last download ended incomplete (cancelled or
    /// failed), so retrying Create re-runs `DownloadGateway` even if required helps landed.
    gateway_incomplete: Option<String>,
}

/// New Bible from a Scripture Burrito (J9d): the picked `.zip`, from its upload to its reading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BurritoPick {
    #[default]
    None,
    /// Sent, and being opened and checked: the form's `pick`-th Burrito.
    Reading { name: String, pick: u32 },
    /// Refused, in words; `receive` when it is work Receive work takes.
    Refused {
        name: String,
        error: String,
        receive: bool,
    },
    /// Read: its fields filled the form, and Create sends it with any metadata edits.
    Read {
        upload: UploadId,
        found: Box<BurritoFound>,
        meta: BurritoMetaForm,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyrightKind {
    ShortStatements,
    Licenses,
    PublicDomain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseKind {
    Url,
    Ingredient,
}

impl LicenseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Ingredient => "ingredient",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "url" => Some(Self::Url),
            "ingredient" => Some(Self::Ingredient),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementRow {
    pub id: u32,
    pub statement: String,
    pub lang: Option<String>,
    pub mimetype: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseRow {
    pub id: u32,
    pub kind: LicenseKind,
    pub value: String,
}

/// Editable abbreviation, copyright and license files of a Scripture Burrito (#951).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BurritoMetaForm {
    pub abbreviation: String,
    pub copyright_kind: CopyrightKind,
    pub statements: Vec<StatementRow>,
    pub licenses: Vec<LicenseRow>,
    pub license_files: Vec<BurritoLicenseFile>,
    next_row: u32,
}

impl BurritoMetaForm {
    pub fn from_found(found: &BurritoMeta) -> Self {
        let mut next_row = 1u32;
        let mut take_id = || {
            let id = next_row;
            next_row += 1;
            id
        };
        let (copyright_kind, statements, licenses) = match &found.copyright {
            BurritoCopyright::PublicDomain => (
                CopyrightKind::PublicDomain,
                vec![StatementRow {
                    id: take_id(),
                    statement: String::new(),
                    lang: None,
                    mimetype: None,
                }],
                vec![LicenseRow {
                    id: take_id(),
                    kind: LicenseKind::Url,
                    value: String::new(),
                }],
            ),
            BurritoCopyright::ShortStatements(items) => {
                let statements = if items.is_empty() {
                    vec![StatementRow {
                        id: take_id(),
                        statement: String::new(),
                        lang: None,
                        mimetype: None,
                    }]
                } else {
                    items
                        .iter()
                        .map(|item| StatementRow {
                            id: take_id(),
                            statement: item.statement.clone(),
                            lang: item.lang.clone(),
                            mimetype: item.mimetype.clone(),
                        })
                        .collect()
                };
                (
                    CopyrightKind::ShortStatements,
                    statements,
                    vec![LicenseRow {
                        id: take_id(),
                        kind: LicenseKind::Url,
                        value: String::new(),
                    }],
                )
            }
            BurritoCopyright::Licenses(items) => {
                let licenses = if items.is_empty() {
                    vec![LicenseRow {
                        id: take_id(),
                        kind: LicenseKind::Url,
                        value: String::new(),
                    }]
                } else {
                    items
                        .iter()
                        .map(|item| {
                            let (kind, value) = match item {
                                CopyrightLicense::Url(u) => (LicenseKind::Url, u.clone()),
                                CopyrightLicense::Ingredient(p) => {
                                    (LicenseKind::Ingredient, p.clone())
                                }
                            };
                            LicenseRow {
                                id: take_id(),
                                kind,
                                value,
                            }
                        })
                        .collect()
                };
                (
                    CopyrightKind::Licenses,
                    vec![StatementRow {
                        id: take_id(),
                        statement: String::new(),
                        lang: None,
                        mimetype: None,
                    }],
                    licenses,
                )
            }
        };
        Self {
            abbreviation: found.abbreviation.clone(),
            copyright_kind,
            statements,
            licenses,
            license_files: found.license_files.clone(),
            next_row,
        }
    }

    pub fn to_meta(&self) -> BurritoMeta {
        let copyright = match self.copyright_kind {
            CopyrightKind::PublicDomain => BurritoCopyright::PublicDomain,
            CopyrightKind::ShortStatements => BurritoCopyright::ShortStatements(
                self.statements
                    .iter()
                    .map(|row| CopyrightStatement {
                        statement: row.statement.clone(),
                        lang: row.lang.clone(),
                        mimetype: row.mimetype.clone(),
                    })
                    .collect(),
            ),
            CopyrightKind::Licenses => BurritoCopyright::Licenses(
                self.licenses
                    .iter()
                    .map(|row| match row.kind {
                        LicenseKind::Url => CopyrightLicense::Url(row.value.clone()),
                        LicenseKind::Ingredient => CopyrightLicense::Ingredient(row.value.clone()),
                    })
                    .collect(),
            ),
        };
        BurritoMeta {
            abbreviation: self.abbreviation.clone(),
            copyright,
            license_files: self.license_files.clone(),
        }
    }

    pub fn set_statement(&mut self, id: u32, text: String) {
        if let Some(row) = self.statements.iter_mut().find(|r| r.id == id) {
            row.statement = text;
        }
    }

    pub fn add_statement(&mut self) {
        let id = self.next_row;
        self.next_row += 1;
        self.statements.push(StatementRow {
            id,
            statement: String::new(),
            lang: None,
            mimetype: None,
        });
    }

    pub fn remove_statement(&mut self, id: u32) {
        if self.statements.len() > 1 {
            self.statements.retain(|row| row.id != id);
        }
    }

    pub fn set_license_kind(&mut self, id: u32, kind: LicenseKind) {
        if let Some(row) = self.licenses.iter_mut().find(|r| r.id == id) {
            row.kind = kind;
        }
    }

    pub fn set_license_value(&mut self, id: u32, value: String) {
        if let Some(row) = self.licenses.iter_mut().find(|r| r.id == id) {
            row.value = value;
        }
    }

    pub fn add_license(&mut self) {
        let id = self.next_row;
        self.next_row += 1;
        self.licenses.push(LicenseRow {
            id,
            kind: LicenseKind::Url,
            value: String::new(),
        });
    }

    pub fn remove_license(&mut self, id: u32) {
        if self.licenses.len() > 1 {
            self.licenses.retain(|row| row.id != id);
        }
    }

    pub fn set_license_file(&mut self, path: &str, text: String) {
        if let Some(file) = self.license_files.iter_mut().find(|f| f.path == path) {
            file.text = text;
        }
    }
}

/// The steps of New Bible (J9c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewStep {
    /// How to start: [`NewStart`].
    Start,
    /// From USFM files: pick and check them.
    Files,
    /// From a Scripture Burrito: pick it, and it is opened and checked.
    Burrito,
    /// The project's name, language, direction, font and versification.
    Details,
}

/// The ways New Bible or New Open Bible Stories starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewStart {
    Blank,
    Usfm,
    Burrito,
    Markdown,
}

impl NewStart {
    pub const ALL: [NewStart; 3] = [Self::Blank, Self::Usfm, Self::Burrito];
    pub const OBS: [NewStart; 2] = [Self::Blank, Self::Markdown];

    /// The card's test id.
    pub fn id(self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::Usfm => "usfm",
            Self::Burrito => "burrito",
            Self::Markdown => "markdown",
        }
    }

    /// The catalog key of the card's icon badge, or `None` for the literal `+` of Blank.
    pub fn icon_key(self) -> Option<crate::i18n::Key> {
        match self {
            Self::Blank => None,
            Self::Usfm => Some(crate::i18n::keys::importer::kind::usfm::ICON),
            Self::Burrito => Some(crate::i18n::keys::importer::kind::burrito::ICON),
            Self::Markdown => Some(crate::i18n::keys::new_obs::START_MARKDOWN_ICON),
        }
    }
}

impl NewProjectForm {
    fn new(kind: NewKind) -> Self {
        Self {
            kind,
            name: String::new(),
            lang_name: String::new(),
            code: String::new(),
            door43_code: None,
            unusable_code: None,
            dir: Direction::Ltr,
            font: SCRIPT_FONTS[0].to_owned(),
            versification: "eng".to_owned(),
            versifications: vec!["eng".to_owned()],
            versifications_error: None,
            show_advanced: false,
            busy: false,
            error: None,
            request: None,
            step: NewStep::Start,
            usfm: UsfmFiles::default(),
            markdown: MarkdownFiles::default(),
            guess: None,
            burrito: BurritoPick::None,
            burrito_picks: 0,
            gateway: default_english_gateway(),
            gateways: vec![default_english_item()],
            gateway_state: CreateGatewayState::Idle,
            gateway_cancelled: false,
            gateway_incomplete: None,
        }
    }

    /// A card of the first step.
    pub fn choose_start(&mut self, start: NewStart) {
        self.step = match start {
            NewStart::Blank => NewStep::Details,
            NewStart::Usfm | NewStart::Markdown => NewStep::Files,
            NewStart::Burrito => NewStep::Burrito,
        };
    }

    /// Back from the files or the Burrito to the first step: they go, so a blank project never
    /// takes them. Returns the USFM rows that went, whose uploads the page drops with the
    /// Burrito's (and [`drain_markdown`] for OBS). A guess still in flight is forgotten.
    pub fn back_to_start(&mut self) -> Vec<u32> {
        let gone = self.usfm.files.drain(..).map(|entry| entry.id).collect();
        self.markdown.files.clear();
        self.burrito = BurritoPick::None;
        self.step = NewStep::Start;
        self.error = None;
        self.busy = false;
        self.guess = None;
        gone
    }

    /// Drains any Markdown file ids when leaving the OBS files step.
    pub fn drain_markdown(&mut self) -> Vec<u32> {
        self.markdown
            .files
            .drain(..)
            .map(|entry| entry.id)
            .collect()
    }

    /// A Burrito was picked: it is being sent and read. Nothing else can be pressed meanwhile.
    /// Returns the pick, which its answer names.
    pub fn pick_burrito(&mut self, name: String) -> u32 {
        self.burrito_picks += 1;
        let pick = self.burrito_picks;
        self.burrito = BurritoPick::Reading { name, pick };
        self.busy = true;
        self.error = None;
        pick
    }

    /// Whether the form still waits for the answer to `pick`.
    pub fn waits_for_burrito(&self, pick: u32) -> bool {
        matches!(&self.burrito, BurritoPick::Reading { pick: p, .. } if *p == pick)
    }

    /// The Burrito was read, or refused in words (`receive` when Receive work takes it). Read,
    /// its metadata fills the fields, and its own versification leaves no choice (H13) or the
    /// one its books fit is offered as from USFM files.
    /// An answer for a pick the form no longer waits for changes nothing; returns whether it
    /// was taken.
    pub fn burrito_read(
        &mut self,
        pick: u32,
        read: Result<(UploadId, BurritoFound), (String, bool)>,
    ) -> bool {
        let BurritoPick::Reading { name, .. } = &self.burrito else {
            return false;
        };
        if !self.waits_for_burrito(pick) {
            return false;
        }
        let name = name.clone();
        self.busy = false;
        match read {
            Ok((upload, found)) => {
                let details = found.details.clone();
                self.name = details.name;
                self.lang_name = details.language_name;
                self.code = details.code;
                self.door43_code = details.door43_code;
                self.unusable_code = None;
                self.dir = details.direction;
                self.font = details.font;
                if let Some(guess) = &found.guess {
                    self.versification = guess.scheme.clone();
                    self.show_advanced = true;
                }
                self.guess = found.guess.clone();
                let meta = BurritoMetaForm::from_found(&found.meta);
                self.burrito = BurritoPick::Read {
                    upload,
                    found: Box::new(found),
                    meta,
                };
                self.step = NewStep::Details;
            }
            Err((error, receive)) => {
                self.burrito = BurritoPick::Refused {
                    name,
                    error,
                    receive,
                }
            }
        }
        true
    }

    /// What the Burrito brings, once read.
    pub fn burrito_found(&self) -> Option<&BurritoFound> {
        match &self.burrito {
            BurritoPick::Read { found, .. } => Some(found),
            _ => None,
        }
    }

    /// The Burrito's editable abbreviation, copyright and license files, once read.
    pub fn burrito_meta(&self) -> Option<&BurritoMetaForm> {
        match &self.burrito {
            BurritoPick::Read { meta, .. } => Some(meta),
            _ => None,
        }
    }

    /// Mutable access to the Burrito's editable metadata fields.
    pub fn burrito_meta_mut(&mut self) -> Option<&mut BurritoMetaForm> {
        match &mut self.burrito {
            BurritoPick::Read { meta, .. } => Some(meta),
            _ => None,
        }
    }

    /// The Burrito and its edited metadata Create sends.
    pub fn burrito_create(&self) -> Option<BurritoCreate> {
        match &self.burrito {
            BurritoPick::Read { upload, meta, .. } => Some(BurritoCreate {
                upload: upload.clone(),
                meta: meta.to_meta(),
            }),
            _ => None,
        }
    }

    /// The Burrito keeps its own versification: no choice is shown (H13).
    pub fn own_versification(&self) -> bool {
        self.burrito_found()
            .is_some_and(|found| found.guess.is_none())
    }

    /// A project from a Burrito whose name makes the folder of a project Home lists (#436):
    /// flagged, and Create stays off.
    pub fn burrito_name_in_use<'a>(&self, listing: impl IntoIterator<Item = &'a str>) -> bool {
        self.burrito_found().is_some() && folder_listed(&self.name, &self.code, listing)
    }

    /// The rows of the files step: a project holds no book yet, so only a damaged file or a
    /// second file of a book is refused.
    pub fn rows(&self) -> Vec<UsfmRow> {
        self.usfm.rows(&[])
    }

    /// The books the files bring, in the files' order.
    pub fn file_books(&self) -> Vec<BookId> {
        self.rows()
            .into_iter()
            .filter_map(|row| match row.state {
                RowState::Adds(book) => Some(book),
                _ => None,
            })
            .collect()
    }

    /// Next is enabled when every file is read and valid, with no duplicate stories/books.
    pub fn files_ready(&self) -> bool {
        if self.busy {
            return false;
        }
        match self.kind {
            NewKind::Bible => {
                !self.usfm.files.is_empty()
                    && self
                        .rows()
                        .iter()
                        .all(|row| matches!(row.state, RowState::Adds(_)))
            }
            NewKind::Stories => self.markdown.files_ready(),
        }
    }

    /// The press of Next for OBS Markdown files: moves directly to Details.
    pub fn press_next_obs(&mut self) -> bool {
        if self.kind != NewKind::Stories || !self.files_ready() {
            return false;
        }
        self.error = None;
        self.step = NewStep::Details;
        true
    }

    /// The press of Next: the files to guess the versification from, the button disabled
    /// until the answer.
    pub fn press_next(&mut self) -> Option<Vec<UsfmFile>> {
        if !self.files_ready() {
            return None;
        }
        self.busy = true;
        self.error = None;
        Some(self.usfm.sent())
    }

    /// The guess came (H13): it is the versification, the note says how, and the picker shows.
    /// Without one the files step stays with the reason. A guess for `asked` applies only while
    /// the files step still waits for it with those same files: after Back, or a file picked or
    /// removed meanwhile, it would open the fields for files that were never checked together.
    pub fn guessed(&mut self, asked: &[UsfmFile], guess: Result<SchemeGuess, String>) {
        if !(self.step == NewStep::Files && self.busy && self.usfm.sent() == asked) {
            return;
        }
        self.busy = false;
        match guess {
            Ok(guess) => {
                self.versification = guess.scheme.clone();
                self.guess = Some(guess);
                self.show_advanced = true;
                self.step = NewStep::Details;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// New Bible (`openNewProject`): the versification list, or `eng` alone and the reason
    /// when it could not be read.
    pub fn bible(versifications: Result<Vec<String>, String>) -> Self {
        let mut form = Self::new(NewKind::Bible);
        match versifications {
            Ok(names) if !names.is_empty() => form.versifications = names,
            Ok(_) => {}
            Err(reason) => form.versifications_error = Some(reason),
        }
        form
    }

    /// New Open Bible Stories (`openNewObs`): no versification.
    pub fn stories() -> Self {
        Self::new(NewKind::Stories)
    }

    /// A suggestion chosen: its name, the code a project can hold (empty when none can be
    /// made) and its direction.
    pub fn choose(&mut self, suggestion: &LanguageSuggestion) {
        self.lang_name = suggestion.name.clone();
        self.code = suggestion.code.clone().unwrap_or_default();
        self.door43_code = suggestion.code.as_ref().and(suggestion.door43.clone());
        self.unusable_code = match suggestion.code {
            None => suggestion.door43.clone(),
            Some(_) => None,
        };
        self.dir = suggestion.dir;
    }

    /// A code typed in the Code box: it is the person's own, so no offer stands.
    pub fn type_code(&mut self, code: String) {
        self.code = code;
        self.door43_code = None;
        self.unusable_code = None;
    }

    /// What Create sends (tC4's `np` as the create reads it).
    pub fn details(&self) -> Details {
        Details {
            name: self.name.clone(),
            language_name: self.lang_name.clone(),
            code: self.code.clone(),
            door43_code: self.door43_code.clone(),
            direction: self.dir,
            font: self.font.clone(),
        }
    }

    /// Whether the uploaded Scripture Burrito already carries pin records (#766, #1120).
    pub fn burrito_has_pins(&self) -> bool {
        self.burrito_found().is_some_and(|found| found.has_pins)
    }

    /// Updates the gateway list from the server without overwriting the user's choice.
    pub fn set_gateways(&mut self, list: Vec<GatewayListItem>) {
        if !list.is_empty() {
            self.gateways = list;
        }
    }

    /// Selects the gateway matching `key` (`language::owner`).
    pub fn choose_gateway(&mut self, key: &str) {
        if let Some(item) = self
            .gateways
            .iter()
            .find(|item| item.package.gateway.key() == key)
        {
            self.gateway = item.package.gateway.clone();
            self.error = None;
            self.gateway_cancelled = false;
            self.edited();
        }
    }

    /// The currently selected gateway's list entry, if present.
    pub fn selected_gateway_item(&self) -> Option<&GatewayListItem> {
        self.gateways
            .iter()
            .find(|item| item.package.gateway.is_same_package(&self.gateway))
    }

    /// Whether the chosen gateway can be used offline without downloading.
    pub fn selected_gateway_downloaded(&self) -> bool {
        self.burrito_has_pins()
            || is_default_english(&self.gateway)
            || self
                .selected_gateway_item()
                .is_some_and(|item| item.downloaded)
    }

    /// Whether pressing Create must download the chosen gateway package first.
    pub fn needs_gateway_download(&self) -> bool {
        if self.burrito_has_pins() || is_default_english(&self.gateway) {
            return false;
        }
        !self.selected_gateway_downloaded()
            || self.gateway_incomplete.as_deref() == Some(self.gateway.key().as_str())
    }

    /// The `gateway` field sent with `create/bible` or `create/obs`.
    pub fn chosen_gateway_for_create(&self) -> Option<GatewayRef> {
        if self.burrito_has_pins() || is_default_english(&self.gateway) {
            None
        } else {
            Some(self.gateway.clone())
        }
    }

    /// Validates the form and enters [`CreateGatewayState::AskingInternet`].
    pub fn begin_gateway_ask(&mut self) -> Result<GatewayRef, CreateRefusal> {
        self.details().folder()?;
        self.busy = true;
        self.error = None;
        self.gateway_cancelled = false;
        self.gateway_state = CreateGatewayState::AskingInternet;
        Ok(self.gateway.clone())
    }

    /// Re-enters [`CreateGatewayState::AskingInternet`] if the server asked for internet.
    pub fn reask_gateway_internet(&mut self) {
        self.busy = true;
        self.gateway_state = CreateGatewayState::AskingInternet;
    }

    /// The user chose "Not now" on the internet question.
    pub fn gateway_ask_dropped(&mut self) {
        self.busy = false;
        self.gateway_state = CreateGatewayState::Idle;
    }

    /// Moves from waiting on the internet prompt to starting `resources/downloadGateway`.
    pub fn begin_gateway_download(&mut self) {
        self.busy = true;
        self.error = None;
        self.gateway_cancelled = false;
        self.gateway_state = CreateGatewayState::StartingDownload;
    }

    /// Records the running `resources/downloadGateway` job id.
    pub fn gateway_download_started(&mut self, job: JobId) {
        self.busy = true;
        self.gateway_state = CreateGatewayState::Downloading {
            job,
            repo: None,
            cancelling: false,
        };
    }

    /// Updates the repository name shown during `DownloadGateway`.
    pub fn gateway_download_progress(&mut self, job: JobId, repo: String) {
        if let CreateGatewayState::Downloading {
            job: cur,
            repo: cur_repo,
            ..
        } = &mut self.gateway_state
            && *cur == job
        {
            *cur_repo = Some(repo);
        }
    }

    /// Marks the running download as cancelling and returns its `JobId`.
    pub fn cancel_gateway_download(&mut self) -> Option<JobId> {
        let CreateGatewayState::Downloading {
            job, cancelling, ..
        } = &mut self.gateway_state
        else {
            return None;
        };
        if *cancelling {
            return None;
        }
        *cancelling = true;
        Some(*job)
    }

    /// Whether the user clicked Cancel on the active download.
    pub fn is_gateway_cancelling(&self) -> bool {
        matches!(
            self.gateway_state,
            CreateGatewayState::Downloading {
                cancelling: true,
                ..
            }
        )
    }

    /// Restores Cancel if `jobs/cancel` failed to reach the server.
    pub fn cancel_gateway_not_sent(&mut self) {
        if let CreateGatewayState::Downloading { cancelling, .. } = &mut self.gateway_state {
            *cancelling = false;
        }
    }

    /// Ends a cancelled gateway download without creating a project.
    pub fn gateway_download_cancelled(&mut self) {
        self.busy = false;
        self.gateway_cancelled = true;
        self.gateway_incomplete = Some(self.gateway.key());
        self.gateway_state = CreateGatewayState::Idle;
    }

    /// Ends a failed gateway download without creating a project.
    pub fn gateway_download_failed(&mut self, error: String) {
        self.busy = false;
        self.error = Some(error);
        self.gateway_incomplete = Some(self.gateway.key());
        self.gateway_state = CreateGatewayState::Idle;
    }

    /// Moves straight from a finished download to creating the project without releasing `busy`.
    pub fn begin_create_after_download(
        &mut self,
        fresh: impl FnOnce() -> RequestId,
    ) -> Result<(RequestId, Details, Option<GatewayRef>), CreateRefusal> {
        let details = self.details();
        if let Err(problem) = details.folder() {
            self.busy = false;
            self.gateway_state = CreateGatewayState::Idle;
            return Err(problem);
        }
        self.busy = true;
        self.error = None;
        self.gateway_cancelled = false;
        self.gateway_incomplete = None;
        self.gateway_state = CreateGatewayState::Creating;
        let request = *self.request.get_or_insert_with(fresh);
        Ok((request, details, self.chosen_gateway_for_create()))
    }

    /// The press of Create (tC4 `createBible`, `createObs`): nothing while an attempt runs;
    /// the form's own refusal when the name or the code is missing (`problem`); else the
    /// attempt's id and what it sends, the button disabled until the answer. `fresh` makes the
    /// id of a new attempt.
    pub fn press(
        &mut self,
        fresh: impl FnOnce() -> RequestId,
    ) -> Option<Result<(RequestId, Details), CreateRefusal>> {
        if self.busy {
            return None;
        }
        let details = self.details();
        if let Err(problem) = details.folder() {
            return Some(Err(problem));
        }
        self.busy = true;
        self.error = None;
        self.gateway_cancelled = false;
        self.gateway_state = CreateGatewayState::Creating;
        let request = *self.request.get_or_insert_with(fresh);
        Some(Ok((request, details)))
    }

    /// The server answered: the attempt is over, with the words of its refusal if it had one.
    pub fn answered(&mut self, error: Option<String>) {
        self.busy = false;
        self.request = None;
        self.error = error;
        self.gateway_state = CreateGatewayState::Idle;
    }

    /// No answer came (the connection broke): the attempt may have been carried out, so the
    /// next press sends the same id and gets that attempt's reply.
    pub fn lost(&mut self, error: String) {
        self.busy = false;
        self.error = Some(error);
        self.gateway_state = CreateGatewayState::Idle;
    }

    /// A field changed: what the next press sends is another request.
    pub fn edited(&mut self) {
        self.request = None;
    }

    /// Whether the answer to attempt `request` of a `kind` project is this form's: the form
    /// still waits, and no later press made another attempt (an edit while it waits leaves
    /// none). A form opened after a Cancel waits for nothing until its own press.
    pub fn awaits(&self, kind: NewKind, request: RequestId) -> bool {
        self.kind == kind && self.busy && self.request.is_none_or(|r| r == request)
    }
}

/// tC4 `nameClash`: the folder `name` makes is one Home lists, without letter case.
pub fn folder_listed<'a>(
    name: &str,
    code: &str,
    listing: impl IntoIterator<Item = &'a str>,
) -> bool {
    // The name alone makes the folder unless it is all punctuation; a missing code says
    // nothing of a clash.
    let form = Details {
        name: name.to_owned(),
        language_name: String::new(),
        code: if code.is_empty() { "und" } else { code }.to_owned(),
        door43_code: None,
        direction: Direction::Ltr,
        font: String::new(),
    };
    form.folder().is_ok_and(|folder| {
        listing
            .into_iter()
            .any(|name| name.eq_ignore_ascii_case(folder.as_str()))
    })
}

/// The sentence under the language row after a choice (Q35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeOffer<'a> {
    None,
    /// Door43's code is not one a project can hold; the project uses `code`.
    Adjusted {
        door43: &'a str,
        code: &'a str,
    },
    /// No code could be made of Door43's: the person types one.
    Unusable {
        door43: &'a str,
    },
}

pub fn code_offer(form: &NewProjectForm) -> CodeOffer<'_> {
    match (&form.door43_code, &form.unusable_code) {
        (Some(door43), _) => CodeOffer::Adjusted {
            door43,
            code: &form.code,
        },
        (None, Some(door43)) => CodeOffer::Unusable { door43 },
        (None, None) => CodeOffer::None,
    }
}

/// The steps of Add a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddBookStep {
    Method,
    Pick,
    Usfm,
    Burrito,
}

/// A file picked for Add a book: its name, and what the server made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsfmEntry {
    /// Names the file in the list whatever is removed meanwhile: the server's answer for a file
    /// finds its row by this.
    pub id: u32,
    pub name: String,
    pub state: UsfmState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsfmState {
    /// Being sent to the server and read there.
    Reading,
    /// Uploaded and read: the file, and what it is.
    Read {
        upload: UploadId,
        verdict: UsfmVerdict,
    },
    /// It could not be sent or read.
    Unreadable(String),
}

/// A row of the USFM step: the file, and whether it can be added (tC4's `StatusDot` and caption).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsfmRow {
    pub id: u32,
    pub name: String,
    pub state: RowState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    Reading,
    Adds(BookId),
    Refused(UsfmProblem),
    Unreadable(String),
}

/// The sentence of a refused file in the shown language. It names a book as every label does
/// (#1043).
pub fn problem_words(problem: &UsfmProblem, file: &str) -> String {
    let owned = problem.vars(file, crate::i18n::book_name);
    let vars: Vec<(&str, &dyn std::fmt::Display)> = owned
        .iter()
        .map(|(k, v)| (*k, v as &dyn std::fmt::Display))
        .collect();
    crate::i18n::t_dyn(problem.key(), &vars, None)
}

/// The USFM files a dialog picked, in the order they were picked, each with what the server
/// made of it: Add a book's (#484) and New Bible's from USFM files (J9c).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsfmFiles {
    pub files: Vec<UsfmEntry>,
    next_file: u32,
}

impl UsfmFiles {
    /// Each file's row, judged in order (tC4 `classifyUsfmFiles`): a book in `existing` or an
    /// earlier file claimed is refused in its row.
    pub fn rows(&self, existing: &[BookId]) -> Vec<UsfmRow> {
        let mut claims = Claims::default();
        self.files
            .iter()
            .map(|entry| {
                let state = match &entry.state {
                    UsfmState::Reading => RowState::Reading,
                    UsfmState::Unreadable(reason) => RowState::Unreadable(reason.clone()),
                    UsfmState::Read { verdict, .. } => match verdict {
                        UsfmVerdict::Refused(problem) => RowState::Refused(problem.clone()),
                        UsfmVerdict::Book { book } => {
                            match claims.claim(&entry.name, *book, existing.contains(book)) {
                                Ok(book) => RowState::Adds(book),
                                Err(problem) => RowState::Refused(problem),
                            }
                        }
                    },
                };
                UsfmRow {
                    id: entry.id,
                    name: entry.name.clone(),
                    state,
                }
            })
            .collect()
    }

    /// Whether a file is still being sent or read.
    pub fn reading(&self) -> bool {
        self.files
            .iter()
            .any(|entry| entry.state == UsfmState::Reading)
    }

    /// The files the server read, in order, to send with a request. The server judges each
    /// again.
    pub fn sent(&self) -> Vec<UsfmFile> {
        self.files
            .iter()
            .filter_map(|entry| match &entry.state {
                UsfmState::Read { upload, .. } => Some(UsfmFile {
                    upload: upload.clone(),
                    name: entry.name.clone(),
                }),
                _ => None,
            })
            .collect()
    }
}

/// A dialog that picks USFM files, and its rows' edits: Add a book and New Bible.
pub trait PicksUsfm {
    fn usfm(&mut self) -> &mut UsfmFiles;

    /// The list changed: what the next press sends is another request.
    fn edited(&mut self);

    /// A file picked: its row reads until the server says what it is. Its id finds the row
    /// again.
    fn add_file(&mut self, name: String) -> u32 {
        let usfm = self.usfm();
        let id = usfm.next_file;
        usfm.next_file += 1;
        usfm.files.push(UsfmEntry {
            id,
            name,
            state: UsfmState::Reading,
        });
        self.edited();
        id
    }

    /// The server read file `id`; a file removed meanwhile has no row to change.
    fn file_read(&mut self, id: u32, state: UsfmState) {
        if let Some(entry) = self.usfm().files.iter_mut().find(|e| e.id == id) {
            entry.state = state;
        }
    }

    /// Remove (✕): the file leaves, and the verdicts of the others are judged again.
    fn remove_file(&mut self, id: u32) {
        self.usfm().files.retain(|entry| entry.id != id);
        self.edited();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdEntry {
    pub id: u32,
    pub name: String,
    pub state: MdState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdState {
    Reading,
    Read {
        upload: UploadId,
        verdict: MarkdownVerdict,
    },
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdRow {
    pub id: u32,
    pub name: String,
    pub state: MdRowState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdRowState {
    Reading,
    Stories(Vec<u8>),
    Refused(MarkdownProblem),
    Unreadable(String),
}

pub fn md_problem_words(problem: &MarkdownProblem, file: &str) -> String {
    let owned = problem.vars(file);
    let vars: Vec<(&str, &dyn std::fmt::Display)> = owned
        .iter()
        .map(|(k, v)| (*k, v as &dyn std::fmt::Display))
        .collect();
    crate::i18n::t_dyn(problem.key(), &vars, None)
}

/// The Markdown/zip files picked in New Open Bible Stories (J32).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkdownFiles {
    pub files: Vec<MdEntry>,
    next_file: u32,
}

impl MarkdownFiles {
    pub fn add_file(&mut self, name: String) -> u32 {
        let id = self.next_file;
        self.next_file += 1;
        self.files.push(MdEntry {
            id,
            name,
            state: MdState::Reading,
        });
        id
    }

    pub fn file_read(&mut self, id: u32, state: MdState) {
        if let Some(entry) = self.files.iter_mut().find(|e| e.id == id) {
            entry.state = state;
        }
    }

    pub fn remove_file(&mut self, id: u32) {
        self.files.retain(|entry| entry.id != id);
    }

    pub fn rows(&self) -> Vec<MdRow> {
        let mut claimed: BTreeMap<u8, String> = BTreeMap::new();
        self.files
            .iter()
            .map(|entry| {
                let state = match &entry.state {
                    MdState::Reading => MdRowState::Reading,
                    MdState::Unreadable(reason) => MdRowState::Unreadable(reason.clone()),
                    MdState::Read { verdict, .. } => match verdict {
                        MarkdownVerdict::Refused(problem) => MdRowState::Refused(problem.clone()),
                        MarkdownVerdict::Stories { stories } => {
                            let dup = stories
                                .iter()
                                .find_map(|s| claimed.get(s).map(|first| (*s, first.clone())));
                            if let Some((story, first)) = dup {
                                MdRowState::Refused(MarkdownProblem::TwoFiles { story, first })
                            } else {
                                for &s in stories {
                                    claimed.insert(s, entry.name.clone());
                                }
                                MdRowState::Stories(stories.clone())
                            }
                        }
                    },
                };
                MdRow {
                    id: entry.id,
                    name: entry.name.clone(),
                    state,
                }
            })
            .collect()
    }

    pub fn files_ready(&self) -> bool {
        !self.files.is_empty()
            && self
                .rows()
                .iter()
                .all(|row| matches!(row.state, MdRowState::Stories(ref s) if !s.is_empty()))
    }

    pub fn story_count(&self) -> usize {
        self.rows()
            .iter()
            .filter_map(|row| match &row.state {
                MdRowState::Stories(stories) => Some(stories.len()),
                _ => None,
            })
            .sum()
    }

    pub fn sent(&self) -> Vec<MarkdownFile> {
        self.files
            .iter()
            .filter_map(|entry| match &entry.state {
                MdState::Read { upload, .. } => Some(MarkdownFile {
                    upload: upload.clone(),
                    name: entry.name.clone(),
                }),
                _ => None,
            })
            .collect()
    }
}

impl PicksUsfm for AddBookForm {
    fn usfm(&mut self) -> &mut UsfmFiles {
        &mut self.usfm
    }

    fn edited(&mut self) {
        self.request = None;
    }
}

impl PicksUsfm for NewProjectForm {
    fn usfm(&mut self) -> &mut UsfmFiles {
        &mut self.usfm
    }

    fn edited(&mut self) {
        NewProjectForm::edited(self);
        // The files changed under a guess in flight: Next asks again for the files as they are.
        if self.step == NewStep::Files {
            self.busy = false;
        }
    }
}

/// tC4's `ab`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBookForm {
    pub project: ProjectRef,
    pub project_name: String,
    pub existing: Vec<BookId>,
    pub step: AddBookStep,
    pub book: BookId,
    pub multi: bool,
    pub books: BTreeSet<BookId>,
    /// The picked files, in the order they were picked (#484).
    pub usfm: UsfmFiles,
    pub burrito: super::burrito_books::State,
    pub burrito_picks: u32,
    pub busy: bool,
    pub error: Option<String>,
    /// The id of the add in flight or lost: see [`NewProjectForm::request`].
    pub request: Option<RequestId>,
}

impl AddBookForm {
    /// `openAddBook`: the method step, with the first canonical book the project does not
    /// hold as the pick (Genesis when it holds every book).
    pub fn open(card: &HomeCard) -> Self {
        let existing: Vec<BookId> = match &card.books {
            Known::Known(books) => books.iter().map(|b| b.book).collect(),
            Known::Unknown => Vec::new(),
        };
        Self::of_new(card.project.clone(), card.name.clone(), existing)
    }

    /// The form for a project just created, which holds the books of its files, if any (tC4
    /// `createBible` ends in `openAddBook`).
    pub fn of_new(project: ProjectRef, project_name: String, existing: Vec<BookId>) -> Self {
        let book = BookId::ALL
            .into_iter()
            .find(|book| !existing.contains(book))
            .unwrap_or(BookId::Genesis);
        Self {
            project,
            project_name,
            existing,
            step: AddBookStep::Method,
            book,
            multi: false,
            books: BTreeSet::new(),
            usfm: UsfmFiles::default(),
            burrito: super::burrito_books::State::Empty,
            burrito_picks: 0,
            busy: false,
            error: None,
            request: None,
        }
    }

    /// The books the pick step would add: those ticked in the grid, or the one chosen, apart
    /// from those the project holds (tC4 `addBooks`: adding must never touch a book that
    /// carries drafts).
    pub fn picked(&self) -> Vec<BookId> {
        let wanted: Vec<BookId> = if self.multi {
            BookId::ALL
                .into_iter()
                .filter(|book| self.books.contains(book))
                .collect()
        } else {
            vec![self.book]
        };
        wanted
            .into_iter()
            .filter(|book| !self.existing.contains(book))
            .collect()
    }

    /// The pick that names a book the project holds, for the warning (tC4 `existingPicked`).
    pub fn held_picks(&self) -> Vec<BookId> {
        let wanted: Vec<BookId> = if self.multi {
            self.books.iter().copied().collect()
        } else {
            vec![self.book]
        };
        wanted
            .into_iter()
            .filter(|book| self.existing.contains(book))
            .collect()
    }

    /// A book of the grid ticked or unticked.
    pub fn toggle(&mut self, book: BookId) {
        if self.existing.contains(&book) {
            return;
        }
        if !self.books.remove(&book) {
            self.books.insert(book);
        }
    }

    /// The press of Create book (tC4 `addBooks`): the books to add and the id of the attempt, or
    /// `Err` when none is picked. Nothing while an attempt runs.
    pub fn press_blank(
        &mut self,
        fresh: impl FnOnce() -> RequestId,
    ) -> Option<Result<(RequestId, Vec<BookId>), ()>> {
        if self.busy {
            return None;
        }
        let books = self.picked();
        if books.is_empty() {
            return Some(Err(()));
        }
        self.busy = true;
        self.error = None;
        Some(Ok((*self.request.get_or_insert_with(fresh), books)))
    }

    /// Each file's row, judged in order: a book the project holds is refused in its row too.
    pub fn rows(&self) -> Vec<UsfmRow> {
        self.usfm.rows(&self.existing)
    }

    /// The files Add would add.
    pub fn addable(&self) -> usize {
        self.rows()
            .iter()
            .filter(|row| matches!(row.state, RowState::Adds(_)))
            .count()
    }

    /// Add is disabled while it runs, while a file is still read, and with nothing to add
    /// (tC4 `ab-usfm-add`; the label stays "Add book", #564).
    pub fn add_disabled(&self) -> bool {
        self.busy || self.addable() == 0 || self.usfm.reading()
    }

    /// The press of Add (tC4 `addUsfmBooks`): the id of the attempt and the files to send, in
    /// order. The server judges every file again; the ones the rows refuse go too, so that
    /// their uploads are deleted with the rest.
    pub fn press_usfm(
        &mut self,
        fresh: impl FnOnce() -> RequestId,
    ) -> Option<(RequestId, Vec<tc_api::create::UsfmFile>)> {
        if self.add_disabled() {
            return None;
        }
        let files = self.usfm.sent();
        self.busy = true;
        self.error = None;
        Some((*self.request.get_or_insert_with(fresh), files))
    }

    /// The server answered an add: the books it added leave the list and join the project's
    /// books; a refused or unwritten file stays in its row with the words of its reason.
    pub fn added(&mut self, added: &[(String, BookId)], error: Option<String>) {
        self.busy = false;
        self.request = None;
        self.error = error;
        for (name, book) in added {
            self.usfm.files.retain(|entry| entry.name != *name);
            if !self.existing.contains(book) {
                self.existing.push(*book);
            }
        }
    }

    /// The add may have been carried out; the next press sends the same id.
    pub fn lost(&mut self, error: String) {
        self.busy = false;
        self.error = Some(error);
    }
}

/// The kinds of file Import takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    Tc3,
    Usfm,
    Burrito,
}

impl ImportKind {
    pub const ALL: [ImportKind; 3] = [Self::Tc3, Self::Usfm, Self::Burrito];

    /// tC4's id: `tc3`, `usfm`, `burrito`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Tc3 => "tc3",
            Self::Usfm => "usfm",
            Self::Burrito => "burrito",
        }
    }

    /// Only the tC3 kind has an importer in this release (rulings/2026-10-24-H3-H4-H7); tC4
    /// draws a kind without one disabled (`KindStep`).
    pub fn has_importer(self) -> bool {
        self == Self::Tc3
    }
}

/// The steps of Import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportStep {
    Kind,
    Files,
    Review,
    Working,
    Failed,
}

/// The page of Import the person is on; the run's state adds Working and Failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportPage {
    Kind,
    Files,
    Review,
}

/// Where a chosen file's upload stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportUpload {
    Sending,
    Sent(UploadId),
    /// It could not be sent: why, in words.
    Failed(String),
}

/// A file chosen on the files step (tC4 `im.files`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportEntry {
    /// Names the row whatever is removed meanwhile.
    pub id: u32,
    pub name: String,
    pub bytes: u64,
    pub upload: ImportUpload,
}

/// A refusal as the damaged panel and the failed step show it: its sentence, tC4's code for
/// it when tC4 has one, and what went wrong in detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFailure {
    pub code: Option<String>,
    pub sentence: String,
    pub detail: Option<String>,
}

/// What the review step read of the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reviewed {
    Found(Box<tc_api::import::ImportReview>),
    /// The files cannot be imported (tC4's `damaged` finding): nothing will be made of them.
    Damaged(ImportFailure),
}

/// The resource versions of a tC3 import (tC4 `im.versions`, D82). The review never looks
/// them up on its own (D95).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionLookup {
    NotLookedUp,
    Looking,
    Found(tc_api::import::VersionsView),
    /// "Use installed versions": the slots Door43 did not give take this computer's, and what
    /// that does to their decisions once the server has counted it.
    Installed(
        tc_api::import::VersionsView,
        Option<tc_api::import::CarryOver>,
    ),
}

impl VersionLookup {
    /// tC4's `data-state` of the Resource versions row.
    pub fn data_state(&self) -> &'static str {
        match self {
            Self::NotLookedUp => "offline",
            Self::Looking => "looking",
            Self::Found(view) if view.unresolved.is_empty() => "found",
            Self::Found(_) => "missing",
            Self::Installed(..) => "installed",
        }
    }

    /// Import waits for a choice, a lookup or Use installed versions, or for the count of
    /// what the installed versions do (tC4 `im.busy`).
    pub fn open(&self) -> bool {
        match self {
            Self::NotLookedUp | Self::Looking | Self::Installed(_, None) => true,
            Self::Found(view) => !view.unresolved.is_empty(),
            Self::Installed(_, Some(_)) => false,
        }
    }

    /// The versions Door43 gave, which the project pins.
    pub fn found(&self) -> Vec<tc_api::import::FoundVersion> {
        match self {
            Self::Found(view) | Self::Installed(view, _) => view.found.clone(),
            Self::NotLookedUp | Self::Looking => Vec::new(),
        }
    }
}

/// tC4's `im.busy` and `im.error` as one state, beside the run's attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportState {
    Idle,
    /// `import/review` is out: the files step's buttons are off.
    Reviewing,
    /// The run is out (the working step); its job once the server named it.
    Running {
        job: Option<tc_api::ids::JobId>,
        progress: Option<tc_api::jobs::Progress>,
    },
    /// What the callout says.
    Problem(String),
    /// The run was refused or failed: the failed step.
    Failed(ImportFailure),
}

/// tC4's `im`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportForm {
    page: ImportPage,
    pub kind: Option<ImportKind>,
    /// The chosen files, in the order they were chosen.
    pub files: Vec<ImportEntry>,
    next_file: u32,
    pub reviewed: Option<Reviewed>,
    /// The Bible name and the language code of the review step.
    pub name: String,
    pub code: String,
    pub versions: VersionLookup,
    /// The version lookup or the count of "Use installed versions" in flight: an answer to
    /// an earlier one, of other files, is dropped.
    asked: Option<RequestId>,
    /// The license the project states: the files' one, or the one picked where they differ
    /// (tC4 `im.license`); `None` until picked, `Some("")` for none.
    pub license: Option<String>,
    /// The versification the project gets: the review's guess until the person chooses
    /// another (H13).
    pub versification: String,
    /// The run's attempt: one request per attempt (UI-3).
    pub submit: crate::app::submit::Submit,
    pub state: ImportState,
}

impl ImportForm {
    /// `openImport`, with the request of its first attempt.
    pub fn open(request: RequestId) -> Self {
        Self {
            page: ImportPage::Kind,
            kind: None,
            files: Vec::new(),
            next_file: 0,
            reviewed: None,
            name: String::new(),
            code: String::new(),
            versions: VersionLookup::NotLookedUp,
            asked: None,
            license: None,
            versification: String::new(),
            submit: crate::app::submit::Submit::new(request),
            state: ImportState::Idle,
        }
    }

    pub fn step(&self) -> ImportStep {
        match (&self.state, self.page) {
            (ImportState::Running { .. }, _) => ImportStep::Working,
            (ImportState::Failed(_), _) => ImportStep::Failed,
            (_, ImportPage::Kind) => ImportStep::Kind,
            (_, ImportPage::Files) => ImportStep::Files,
            (_, ImportPage::Review) => ImportStep::Review,
        }
    }

    /// A card of the kind step (tC4 `importPickKind`). A kind with no importer stays on the
    /// kind step.
    pub fn pick_kind(&mut self, kind: ImportKind) {
        if !kind.has_importer() {
            return;
        }
        self.kind = Some(kind);
        self.files.clear();
        self.reviewed = None;
        self.page = ImportPage::Files;
        self.state = ImportState::Idle;
    }

    /// "← Choose another kind".
    pub fn back_to_kind(&mut self) {
        self.page = ImportPage::Kind;
        self.state = ImportState::Idle;
    }

    /// "← Choose other files".
    pub fn back_to_files(&mut self) {
        self.page = ImportPage::Files;
        self.reviewed = None;
        self.versions = VersionLookup::NotLookedUp;
        self.state = ImportState::Idle;
    }

    /// A file chosen or dropped: its row sends until the server has it.
    pub fn add_file(&mut self, name: String, bytes: u64) -> u32 {
        let id = self.next_file;
        self.next_file += 1;
        self.files.push(ImportEntry {
            id,
            name,
            bytes,
            upload: ImportUpload::Sending,
        });
        if matches!(self.state, ImportState::Problem(_)) {
            self.state = ImportState::Idle;
        }
        id
    }

    /// The upload of file `id` ended; a file removed meanwhile has no row to change.
    pub fn file_sent(&mut self, id: u32, upload: ImportUpload) {
        if let Some(entry) = self.files.iter_mut().find(|e| e.id == id) {
            entry.upload = upload;
        }
    }

    pub fn remove_file(&mut self, id: u32) {
        self.files.retain(|e| e.id != id);
    }

    /// The uploaded files, in order.
    pub fn sent(&self) -> Vec<tc_api::import::ImportFile> {
        self.files
            .iter()
            .filter_map(|e| match &e.upload {
                ImportUpload::Sent(upload) => Some(tc_api::import::ImportFile {
                    upload: upload.clone(),
                    name: e.name.clone(),
                }),
                ImportUpload::Sending | ImportUpload::Failed(_) => None,
            })
            .collect()
    }

    /// "Review files →" is off while a file sends or could not be sent, with no file, and
    /// while a review is out.
    pub fn can_review(&self) -> bool {
        !self.files.is_empty()
            && self
                .files
                .iter()
                .all(|e| matches!(e.upload, ImportUpload::Sent(_)))
            && self.state != ImportState::Reviewing
    }

    /// The press of "Review files →": the files to read.
    pub fn press_review(&mut self) -> Option<Vec<tc_api::import::ImportFile>> {
        if !self.can_review() {
            return None;
        }
        self.state = ImportState::Reviewing;
        Some(self.sent())
    }

    /// The review's answer: the review step with the details the files hold, not looked up.
    /// A review that names no version has nothing to look up (tC4 `unresolvedSlots` empty).
    pub fn reviewed(&mut self, review: tc_api::import::ImportReview, next: RequestId) {
        self.name = review.details.name.clone();
        self.code = review.details.code.clone();
        self.versification = review.found.versification.scheme.clone();
        self.license = match review.found.licenses.as_slice() {
            [one] => Some(one.clone()),
            [] => Some(String::new()),
            _ => None,
        };
        self.versions = if review.found.slots.is_empty() {
            VersionLookup::Found(tc_api::import::VersionsView {
                found: Vec::new(),
                unresolved: Vec::new(),
            })
        } else {
            VersionLookup::NotLookedUp
        };
        self.reviewed = Some(Reviewed::Found(Box::new(review)));
        self.page = ImportPage::Review;
        self.state = ImportState::Idle;
        self.submit.next(next);
    }

    /// The files cannot be imported: the review step says why, and Import stays off.
    pub fn review_refused(&mut self, failure: ImportFailure) {
        self.reviewed = Some(Reviewed::Damaged(failure));
        self.page = ImportPage::Review;
        self.state = ImportState::Idle;
    }

    /// No usable answer: the files step says why.
    pub fn review_lost(&mut self, problem: String) {
        self.state = ImportState::Problem(problem);
    }

    /// The Bible name typed: the next Import is another request.
    pub fn type_name(&mut self, name: String, next: RequestId) {
        self.name = name;
        self.submit.edited(next);
    }

    /// The language code typed (tC4 trims it).
    pub fn type_code(&mut self, code: String, next: RequestId) {
        self.code = code.trim().to_owned();
        self.submit.edited(next);
    }

    /// The details Import sends.
    pub fn details(&self) -> tc_api::import::ImportDetails {
        tc_api::import::ImportDetails {
            name: self.name.trim().to_owned(),
            code: self.code.trim().to_owned(),
        }
    }

    /// The review's refusal while the details are the ones it read.
    fn review_refusal(&self) -> Option<&tc_api::Refusal> {
        match &self.reviewed {
            Some(Reviewed::Found(review)) if review.details == self.details() => {
                review.refusal.as_ref()
            }
            _ => None,
        }
    }

    /// tC4 `nameClash`: the folder the name makes is one Home lists (without letter case), or
    /// the review refused the name in use while the details are the ones it read.
    pub fn name_in_use<'a>(&self, listing: impl IntoIterator<Item = &'a str>) -> bool {
        if matches!(
            self.review_refusal(),
            Some(tc_api::Refusal::Import(
                tc_api::refusal::ImportRefusal::NameExists
            ))
        ) {
            return true;
        }
        let details = self.details();
        folder_listed(&details.name, &details.code, listing)
    }

    /// The review's refusal of the details other than a name in use (no name, a language code
    /// a Scripture Burrito cannot hold, #835), while the details are the ones it read.
    pub fn details_refusal(&self) -> Option<&tc_api::Refusal> {
        self.review_refusal().filter(|r| {
            !matches!(
                r,
                tc_api::Refusal::Import(tc_api::refusal::ImportRefusal::NameExists)
            )
        })
    }

    /// "Look up on Door43" as `request`: `true` when the lookup is to run.
    pub fn look_up(&mut self, request: RequestId) -> bool {
        if !matches!(self.reviewed, Some(Reviewed::Found(_)))
            || self.versions != VersionLookup::NotLookedUp
        {
            return false;
        }
        self.versions = VersionLookup::Looking;
        self.asked = Some(request);
        true
    }

    /// Whether `request` is the lookup or count the form waits for.
    fn waits_for(&self, request: RequestId) -> bool {
        self.asked == Some(request)
    }

    pub fn versions_found(&mut self, request: RequestId, view: tc_api::import::VersionsView) {
        if self.versions == VersionLookup::Looking && self.waits_for(request) {
            self.versions = VersionLookup::Found(view);
        }
    }

    /// The lookup gave no answer: it can be asked again, and the callout says why.
    pub fn versions_failed(&mut self, request: RequestId, problem: String) {
        if self.versions == VersionLookup::Looking && self.waits_for(request) {
            self.versions = VersionLookup::NotLookedUp;
            self.state = ImportState::Problem(problem);
        }
    }

    /// The internet question's Not now, or the question took over.
    pub fn versions_not_looked_up(&mut self) {
        if self.versions == VersionLookup::Looking {
            self.versions = VersionLookup::NotLookedUp;
        }
    }

    /// "Use installed versions" (tC4 `importUseInstalled`): the review to ask for what the
    /// installed versions do to the decisions. Not looked up, every slot the files name takes
    /// them.
    pub fn use_installed(&mut self, request: RequestId) -> Option<tc_api::import::Review> {
        let view = match &self.versions {
            VersionLookup::Found(view) if !view.unresolved.is_empty() => view.clone(),
            VersionLookup::NotLookedUp => match &self.reviewed {
                Some(Reviewed::Found(review)) => tc_api::import::VersionsView {
                    found: Vec::new(),
                    unresolved: review.found.slots.clone(),
                },
                _ => return None,
            },
            _ => return None,
        };
        let found = view.found.clone();
        self.versions = VersionLookup::Installed(view, None);
        self.asked = Some(request);
        Some(tc_api::import::Review {
            files: self.sent(),
            details: Some(self.details()),
            use_installed: Some(found),
            versification: Some(self.versification.clone()),
        })
    }

    pub fn carry_counted(&mut self, request: RequestId, carry: Option<tc_api::import::CarryOver>) {
        if !self.waits_for(request) {
            return;
        }
        if let (VersionLookup::Installed(_, held @ None), Some(carry)) = (&mut self.versions, carry)
        {
            *held = Some(carry);
        }
    }

    /// The count failed: the choice is offered again, and the callout says why.
    pub fn carry_failed(&mut self, request: RequestId, problem: String) {
        if let VersionLookup::Installed(view, None) = &self.versions
            && self.waits_for(request)
        {
            self.versions = if view.found.is_empty() {
                VersionLookup::NotLookedUp
            } else {
                VersionLookup::Found(view.clone())
            };
            self.state = ImportState::Problem(problem);
        }
    }

    /// The license picker (tC4 `import-license`): `None` is "Choose a license".
    pub fn pick_license(&mut self, license: Option<String>, next: RequestId) {
        self.license = license;
        self.submit.edited(next);
    }

    /// The versification picker of the review step. A count of what the installed versions do
    /// was made in the other versification's checks, so it is asked for again.
    pub fn pick_versification(&mut self, name: String, next: RequestId) {
        if name == self.versification {
            return;
        }
        self.versification = name;
        self.submit.edited(next);
        if let VersionLookup::Installed(view, _) = &self.versions {
            self.versions = if view.found.is_empty() {
                VersionLookup::NotLookedUp
            } else {
                VersionLookup::Found(view.clone())
            };
        }
    }

    /// tC4 `cantImport`, inverted.
    pub fn can_import<'a>(&self, listing: impl IntoIterator<Item = &'a str>) -> bool {
        matches!(self.reviewed, Some(Reviewed::Found(_)))
            && self.page == ImportPage::Review
            && !self.name.trim().is_empty()
            && !self.code.trim().is_empty()
            && !self.name_in_use(listing)
            && self.details_refusal().is_none()
            && !self.versions.open()
            && self.license.is_some()
            && !matches!(
                self.state,
                ImportState::Reviewing | ImportState::Running { .. }
            )
            && !self.submit.busy()
    }

    /// The press of Import (and of "Try the import again"): the request to send, the form on
    /// its working step.
    pub fn press_run<'a>(
        &mut self,
        listing: impl IntoIterator<Item = &'a str>,
    ) -> Option<tc_api::import::Run> {
        if !self.can_import(listing) {
            return None;
        }
        let request = self.submit.press()?;
        self.state = ImportState::Running {
            job: None,
            progress: None,
        };
        Some(tc_api::import::Run {
            request,
            files: self.sent(),
            details: self.details(),
            found: self.versions.found(),
            license: self.license.clone().unwrap_or_default(),
            versification: self.versification.clone(),
        })
    }

    pub fn run_started(&mut self, job: tc_api::ids::JobId) {
        if let ImportState::Running { job: held, .. } = &mut self.state {
            *held = Some(job);
        }
    }

    pub fn run_progress(&mut self, progress: tc_api::jobs::Progress) {
        if let ImportState::Running { progress: held, .. } = &mut self.state {
            *held = Some(progress);
        }
    }

    /// The run was refused or failed: the failed step, and the next press is a new attempt.
    pub fn run_refused(&mut self, failure: ImportFailure, next: RequestId) {
        self.submit.refused(failure.sentence.clone(), next);
        self.state = ImportState::Failed(failure);
    }

    /// No usable answer: back to the review with why; the next press sends the same request.
    pub fn run_lost(&mut self, problem: String) {
        self.submit.lost(problem.clone());
        self.state = ImportState::Problem(problem);
    }

    /// The run ended with nothing to say (a cancel, a new server run): back to the review.
    pub fn run_stopped(&mut self, next: RequestId) {
        self.submit.next(next);
        self.state = ImportState::Idle;
    }
}
