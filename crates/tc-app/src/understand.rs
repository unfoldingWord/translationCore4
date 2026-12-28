//! Open and Understand (unit B3): the open job, the close at Home, the open book with its rail
//! and comments, the source panes of a chapter, and the helps.
//!
//! A book's resources are read once per open book (`helps_load_one_book`): the session keeps
//! the current and the previous book's ([`BookCache`]), each with its source panes cut into
//! chapters ([`crate::sources`]), and every chapter's panes and helps are answered from them.
//! Nothing here writes the project.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tc_api::editor::{
    Book, BookView, CommentView, FrameRow, PaneChapter, PaneText, RailBook, RowSource, SourceFrame,
    SourcePane, Sources, SourcesView,
};
use tc_api::helps::{
    Article, ArticleLink, ArticleView, LitVerse, NoteCard, PaneFocus, Passage, PassageView,
    QuestionCard, ReadySlot, SimplifiedVerse, Slot, WordCard,
};
use tc_api::ids::{JobId, RefPart, WallMs};
use tc_api::jobs::{JobKind, OpenPhase, Phase};
use tc_api::model::{ArticleBlock, ArticleSpan, BlockKind};
use tc_api::prefs::DraftUnit;
use tc_api::session::{Close, KeptPlace, Open, OpenUnit, OpenedProject};
use tc_api::shown::{Direction, Known};
use tc_api::{ApiError, NotSaved};
use tc_core::BookId;
use tc_helps::metadata::ResourceIdentity;
use tc_helps::{
    AcademyArticleId, HelpItemId, HelpRef, HelpsPart, Manual, Occurrence, Quote, Slug,
    WordArticleId, WordCategory,
};
use tc_journal::record::{CommentTarget, VerseValue, VersificationValue};
use tc_journal::{ChangeId, PinGroup, Record, RecordKey};
use tc_resources::{
    BookResources, HelpsChoice, Missing, PartStatus, ProjectPins, ResourceStore, Rung, TextRole,
    TextStatus,
};

use crate::app::App;
use crate::counters::{AppCounter, CountingSnapshot};
use crate::dispatch::Handle;
use crate::jobs::{JobCtx, JobEnd, JobSpec};
use crate::numbering::{self, Numbering};
use crate::session::ProjectSession;
use crate::sources::{ChapterModel, PaneBook, VerseModel, pane_book, verse_range};

/// How many books a session keeps loaded: the current and the previous (§4.4).
const BOOKS_KEPT: usize = 2;

/// One source text of a loaded book.
pub(crate) enum LoadedText {
    Ready(PaneBook),
    NotInstalled,
    Missing,
    Error(String),
}

/// The target book label when a row maps into a different book than the open one.
fn other_book_ref(open_book: BookId, source: &RowSource) -> Option<String> {
    match source {
        RowSource::OtherBook { to } => Some(to.clone()),
        RowSource::Verse {
            book,
            chapter,
            verse,
        } if *book != open_book => Some(format!("{} {chapter}:{verse}", book.code())),
        RowSource::Verse { .. } | RowSource::Unmapped => None,
    }
}

fn is_other_book(open_book: BookId, source: &RowSource) -> bool {
    match source {
        RowSource::OtherBook { .. } => true,
        RowSource::Verse { book, .. } => *book != open_book,
        RowSource::Unmapped => false,
    }
}

struct LoadedPane {
    id: String,
    /// The pinned version (`v91`), when the pin names one.
    version: Option<String>,
    /// The abbreviation in the metadata of the text that loaded (`TPL`, #1045).
    abbreviation: Option<String>,
    /// The full name in that metadata (`Texto Puente Literal`).
    title: Option<String>,
    /// The direction of the text that loaded.
    dir: Direction,
    /// The language tag of the text that loaded (`ar`), when it is known.
    lang: Option<String>,
    text: LoadedText,
}

impl LoadedPane {
    fn ready_book(&self) -> Option<&PaneBook> {
        match &self.text {
            LoadedText::Ready(book) => Some(book),
            LoadedText::NotInstalled | LoadedText::Missing | LoadedText::Error(_) => None,
        }
    }
}

/// What a session read for one book: its helps and its source texts, cut into chapters.
pub(crate) struct LoadedBook {
    book: BookId,
    /// The versions of the pins and the helps setting it was read under: a change of either
    /// reads again.
    stamp: Vec<Vec<ChangeId>>,
    pins: Option<ProjectPins>,
    pub(crate) resources: BookResources,
    panes: Vec<LoadedPane>,
    /// The original-language text of the book's testament (Translate's chip); none when the
    /// project pins none.
    original: Option<LoadedPane>,
    simplified: Slot<PaneBook>,
    simplified_pin: Option<String>,
    /// The abbreviation in the metadata of the simplified text that loaded (`GST`, #1045).
    simplified_abbreviation: Option<String>,
    /// The language tag of the simplified text that loaded; its direction is the slot's.
    simplified_lang: Option<String>,
    /// How the project numbers the book's verses against its sources.
    pub(crate) numbering: Numbering,
    /// Pinned English ULT section starts by chapter, when in the same versification (#1050).
    fallback_sections: BTreeMap<u16, Vec<u16>>,
    /// Read with the Door43 helps, whatever the project's helps setting: the check lists'
    /// reading (Q33).
    door43: bool,
    /// Effective gateway languages captured when this book was loaded.
    gateways: Vec<tc_resources::gateways::Gateway>,
}

impl LoadedBook {
    pub(crate) fn resources_ref(&self) -> BookResourcesRef<'_> {
        BookResourcesRef {
            helps: &self.resources.helps,
            parts: &self.resources.parts,
            pins: self.pins.as_ref(),
            gateways: &self.gateways,
        }
    }

    /// The source panes' ids, in order.
    pub(crate) fn pane_ids(&self) -> Vec<String> {
        self.panes.iter().map(|p| p.id.clone()).collect()
    }

    pub(crate) fn pane(&self, id: &str) -> Option<&LoadedText> {
        self.panes.iter().find(|p| p.id == id).map(|p| &p.text)
    }

    /// The abbreviation of the text pane `id` shows (`TPL`), when its metadata gives one.
    pub(crate) fn pane_abbreviation(&self, id: &str) -> Option<&str> {
        self.panes
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.abbreviation.as_deref())
    }

    /// The pinned version of the text pane `id` shows (`v91`), when the pin names one (#1024).
    pub(crate) fn pane_version(&self, id: &str) -> Option<&str> {
        self.panes
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.version.as_deref())
    }

    /// The direction and language tag of the text pane `id` shows.
    pub(crate) fn pane_language(&self, id: &str) -> Option<(Direction, Option<&str>)> {
        self.panes
            .iter()
            .find(|p| p.id == id)
            .map(|p| (p.dir, p.lang.as_deref()))
    }

    /// The language tag of the book's original-language text (`el` or `hbo`).
    pub(crate) fn original_language(&self) -> Option<&str> {
        self.original.as_ref().and_then(|pane| pane.lang.as_deref())
    }

    /// The direction and language tag of the simplified text that loaded.
    pub(crate) fn simplified_language(&self) -> (Direction, Option<&str>) {
        let dir = match &self.simplified {
            Slot::Ready(ready) => ready.dir.unwrap_or(Direction::Ltr),
            _ => Direction::Ltr,
        };
        (dir, self.simplified_lang.as_deref())
    }

    /// The book's original-language text (the UGNT or the UHB of its testament).
    pub(crate) fn original(&self) -> &LoadedText {
        self.original
            .as_ref()
            .map_or(&LoadedText::Missing, |pane| &pane.text)
    }

    /// The pinned version label of the book's original-language text, when the pin names one.
    pub(crate) fn original_version(&self) -> Option<&str> {
        self.original
            .as_ref()
            .and_then(|pane| pane.version.as_deref())
    }

    /// The book in the simplified Bible of the project's checking package (the primary set's
    /// gateway), its repository (`id_gst`) and its abbreviation (`GST`), when that is the text
    /// that loaded. The language sets answer with the fallback set's simplified Bible when the
    /// package's has no text for the book: that one is another package's, and is none here.
    pub(crate) fn package_simplified(&self) -> Option<(&str, Option<&str>, &PaneBook)> {
        let TextStatus::Loaded { pin, .. } = self.resources.text(&TextRole::Simplified)? else {
            return None;
        };
        let package =
            tc_resources::gateways::of_set_in(&self.gateways, self.pins()?.set(Rung::Primary)?)?;
        if !package
            .simplified_candidates()
            .iter()
            .any(|repo| pin.is_repo(repo))
        {
            return None;
        }
        let Slot::Ready(ready) = &self.simplified else {
            return None;
        };
        Some((
            pin.repo.name().as_str(),
            self.simplified_abbreviation.as_deref(),
            ready.items.first()?,
        ))
    }

    pub(crate) fn pins(&self) -> Option<&ProjectPins> {
        self.pins.as_ref()
    }
}

/// The pane whose words title a help or a check: the literal Bible (`ult`, else `glt`), else
/// the first pane (tC4's `literalPaneId`).
pub(crate) fn literal_pane(ids: &[String]) -> Option<String> {
    ["ult", "glt"]
        .into_iter()
        .find(|id| ids.iter().any(|i| i == id))
        .map(str::to_owned)
        .or_else(|| ids.first().cloned())
}

/// The books a session has read, newest last. The lock is held across a load, so two reads of
/// one book at once load it once.
#[derive(Default)]
pub(crate) struct BookCache {
    books: tokio::sync::Mutex<Vec<Arc<LoadedBook>>>,
    /// A story project's resources (B7).
    obs: crate::story::ObsCache,
}

impl BookCache {
    /// Every book is read again at its next need: a download may have installed what one
    /// lacked.
    pub(crate) async fn forget(&self) {
        self.books.lock().await.clear();
        self.obs.forget().await;
    }

    pub(crate) fn obs(&self) -> &crate::story::ObsCache {
        &self.obs
    }
}

fn not_found(what: &str) -> ApiError {
    ApiError::BadRequest {
        field: "book".to_owned(),
        reason: format!("{what} is not in the project"),
    }
}

/// The project's pins, from its `Pins` records; none when no group has a record (tC4's "no
/// pins recorded", which shows every help as not included).
pub(crate) fn project_pins(read: &CountingSnapshot) -> Result<Option<ProjectPins>, String> {
    let mut pins = ProjectPins::default();
    let mut any = false;
    for group in PinGroup::ALL {
        if let Some(Record::Pins { value, .. }) = read.projected(&RecordKey::Pins(group)) {
            pins.set_group_value(group, &value)
                .map_err(|e| format!("the {group:?} pins: {e}"))?;
            any = true;
        }
    }
    Ok(any.then_some(pins))
}

fn helps_setting() -> Option<RecordKey> {
    tc_journal::keys::SettingKey::parse(tc_resources::HELPS_SOURCE_SETTING)
        .ok()
        .map(RecordKey::Setting)
}

/// The versions of what a book's resources are read under: each pin group's, the helps
/// setting's and the versification's heads. They are in memory, so a book read again costs no
/// value read.
pub(crate) fn resources_stamp(read: &CountingSnapshot) -> Vec<Vec<ChangeId>> {
    PinGroup::ALL
        .into_iter()
        .map(RecordKey::Pins)
        .chain(helps_setting())
        .chain([RecordKey::Versification])
        .map(|key| read.heads(&key))
        .collect()
}

/// The project's versification register, when it has one.
pub(crate) fn versification(read: &CountingSnapshot) -> Option<VersificationValue> {
    match read.projected(&RecordKey::Versification) {
        Some(Record::Versification { value }) => Some(value),
        _ => None,
    }
}

/// A chapter's project verses in order, each a verse or the first and last of a span (tC4's
/// `indexBook` entries): a verse inside a span, or not in the translation, is none.
fn project_verses(read: &CountingSnapshot, book: BookId, chapter: u16) -> Vec<(u16, u16)> {
    let mut verses: Vec<(u16, u16)> = read
        .chapter_keys(book, chapter)
        .verses
        .iter()
        .filter_map(|key| match read.projected(key) {
            Some(Record::Verse {
                verse,
                value: VerseValue::Text { last, .. },
                ..
            }) => Some((verse.get(), last.get().max(verse.get()))),
            _ => None,
        })
        .collect();
    verses.sort_unstable();
    verses
}

/// The source verse a row of another numbering shows in a pane: the one that carries its first
/// verse in the row's target book.
fn row_verse<'a>(
    pane_of: impl Fn(BookId) -> Option<&'a PaneBook>,
    row: &FrameRow,
) -> Option<&'a VerseModel> {
    let RowSource::Verse {
        book,
        chapter,
        verse,
    } = &row.source
    else {
        return None;
    };
    let (from, _) = verse_range(verse.as_str())?;
    pane_of(*book)?
        .chapters
        .get(chapter)?
        .verses
        .iter()
        .find(|m| m.from <= from && from <= m.to)
}

/// The project leading verse numbers where a source `\ts\*` section begins across mapped rows,
/// breaking at source-book changes, source-chapter changes, and `OtherBook`/`Unmapped` rows.
fn mapped_sections<'a>(
    pane_of: impl Fn(BookId) -> Option<&'a PaneBook>,
    rows: &[FrameRow],
) -> Vec<u16> {
    let mut sections: Vec<u16> = Vec::new();
    let mut current: Option<(BookId, u16, Option<u16>)> = None;
    for row in rows {
        let RowSource::Verse {
            book,
            chapter,
            verse,
        } = &row.source
        else {
            current = None;
            continue;
        };
        let Some((proj_from, _)) = verse_range(row.verse.as_str()) else {
            continue;
        };
        let src_from = row_verse(&pane_of, row)
            .map(|m| m.from)
            .or_else(|| verse_range(verse.as_str()).map(|(f, _)| f));
        let src_start = src_from.and_then(|from| {
            pane_of(*book)?
                .chapters
                .get(chapter)?
                .sections
                .iter()
                .copied()
                .rfind(|&s| s <= from)
        });
        let sec_id = (*book, *chapter, src_start);
        if current != Some(sec_id) {
            if sections.last() != Some(&proj_from) {
                sections.push(proj_from);
            }
            current = Some(sec_id);
        }
    }
    sections
}

/// A pane's chapter in another numbering: each row's source verse under the project verse's
/// key, with the source's `\ts\*` section starts mapped to project leading verse numbers.
fn mapped_chapter<'a>(
    pane_of: impl Fn(BookId) -> Option<&'a PaneBook>,
    rows: &[FrameRow],
) -> PaneChapter {
    PaneChapter {
        sections: mapped_sections(&pane_of, rows),
        verses: rows
            .iter()
            .filter_map(|row| {
                let mut view = row_verse(&pane_of, row)?.view.clone();
                view.key = row.verse.clone();
                Some(view)
            })
            .collect(),
    }
}

/// Where a help stands: the source chapter and verse its quote is found at, and the chapter and
/// verse it is shown at.
struct Placed {
    source_chapter: u16,
    source_verse: RefPart,
    chapter: RefPart,
    verse: RefPart,
}

/// The helps source the project's setting names; Door43 without one.
fn helps_choice(read: &CountingSnapshot) -> HelpsChoice {
    let Some(key) = helps_setting() else {
        return HelpsChoice::Dcs;
    };
    match read.projected(&key) {
        Some(Record::Setting {
            value: Some(json), ..
        }) => HelpsChoice::from_setting(&serde_json::Value::from(&json)).unwrap_or_default(),
        _ => HelpsChoice::Dcs,
    }
}

fn text_state(status: &TextStatus) -> LoadedText {
    match status {
        TextStatus::Loaded { usfm, .. } => LoadedText::Ready(pane_book(usfm)),
        TextStatus::Missing(missing) => match missing {
            Missing::NotInstalled(_) | Missing::AquiferNotInstalled(_) => LoadedText::NotInstalled,
            Missing::NotPinned
            | Missing::NotCovered { .. }
            | Missing::BookNotInResource { .. }
            | Missing::NotInAquifer => LoadedText::Missing,
            Missing::Unreadable { problem, .. } => LoadedText::Error(problem.clone()),
            Missing::OldTwl(_) | Missing::UnusablePin { .. } => {
                LoadedText::Error(format!("{missing:?}"))
            }
        },
    }
}

/// A slot that is not ready, in tC4's states (`SlotState`, `tC4:src/views/HelpsPanel.jsx:109`).
pub(crate) fn missing_slot<T>(missing: &Missing) -> Slot<T> {
    match missing {
        Missing::NotPinned | Missing::NotCovered { .. } | Missing::NotInAquifer => Slot::None,
        Missing::NotInstalled(_) | Missing::AquiferNotInstalled(_) => Slot::Fetch,
        Missing::BookNotInResource { .. } => Slot::Missing,
        Missing::OldTwl(_) => Slot::OldTwl,
        Missing::Unreadable { source, problem } => Slot::Error {
            reason: format!("{source}: {problem}"),
        },
        Missing::UnusablePin { rung, pin } => Slot::Error {
            reason: format!("the {rung:?} pin cannot be read: {pin:?}"),
        },
    }
}

/// The direction of the helps a rung answered with (#650): its gateway's, when the app knows
/// the gateway.
pub(crate) fn rung_dir(
    pins: Option<&ProjectPins>,
    rung: Option<Rung>,
    gateways: &[tc_resources::gateways::Gateway],
) -> Option<Direction> {
    package_gateway(pins, rung, gateways)
        .map(|gateway| crate::resources::gateway_dir(gateway.direction))
}

/// The registry's gateway of the set a rung names, when `gateways` knows it.
fn package_gateway<'a>(
    pins: Option<&ProjectPins>,
    rung: Option<Rung>,
    gateways: &'a [tc_resources::gateways::Gateway],
) -> Option<&'a tc_resources::gateways::Gateway> {
    tc_resources::gateways::of_set_in(gateways, pins?.set(rung?)?)
}

/// The direction and language a helps text reads in (#1145), by the rule of the source panes
/// ([`text_language`]): its package's metadata, else the registry's gateway for the set that
/// answered. Each is none when neither knows it (an Aquifer part): a card then takes the page's
/// direction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct HelpsLanguage {
    pub(crate) dir: Option<Direction>,
    pub(crate) lang: Option<String>,
}

pub(crate) fn helps_language(
    pins: Option<&ProjectPins>,
    status: Option<&PartStatus>,
    gateways: &[tc_resources::gateways::Gateway],
) -> HelpsLanguage {
    use tc_helps::metadata::ScriptDirection;
    let Some(PartStatus::Loaded { rung, declared, .. }) = status else {
        return HelpsLanguage::default();
    };
    let dir = match declared.as_ref().and_then(|d| d.direction) {
        Some(ScriptDirection::Rtl) => Some(Direction::Rtl),
        Some(ScriptDirection::Ltr) => Some(Direction::Ltr),
        None => rung_dir(pins, *rung, gateways),
    };
    let lang = match declared {
        Some(declared) => Some(declared.tag.clone()),
        None => package_gateway(pins, *rung, gateways).map(|g| g.language.as_ref().to_owned()),
    };
    HelpsLanguage { dir, lang }
}

/// The language of the text a part's cards show: a words card shows its article's intro, so
/// it reads in the words articles' language when they loaded.
pub(crate) fn shown_language(resources: &BookResourcesRef<'_>, part: HelpsPart) -> HelpsLanguage {
    let articles = match part {
        HelpsPart::WordLinks | HelpsPart::ObsWordLinks => Some(HelpsPart::WordArticles),
        _ => None,
    };
    let status = articles
        .and_then(|a| resources.parts.get(&a))
        .filter(|s| s.is_loaded())
        .or_else(|| resources.parts.get(&part));
    helps_language(resources.pins, status, resources.gateways)
}

/// A part's slot, with `items` when it loaded.
pub(crate) fn slot<T>(
    status: Option<&PartStatus>,
    language: HelpsLanguage,
    items: impl FnOnce() -> Vec<T>,
) -> Slot<T> {
    match status {
        Some(PartStatus::Loaded {
            substitute_for,
            refused,
            ..
        }) => Slot::Ready(ReadySlot {
            items: items(),
            dir: language.dir,
            lang: language.lang,
            fallback: substitute_for.is_some(),
            skipped: u32::try_from(refused.len()).unwrap_or(u32::MAX),
        }),
        Some(PartStatus::Missing(missing)) => missing_slot(missing),
        None => Slot::None,
    }
}

fn load(
    book: BookId,
    stamp: Vec<Vec<ChangeId>>,
    pins: Option<ProjectPins>,
    choice: &HelpsChoice,
    register: Option<&VersificationValue>,
    app: &App,
) -> LoadedBook {
    let store = &app.inner.resources;
    let installed = store.installed_dcs_pins().unwrap_or_default();
    let gateways = app.inner.catalog.gateways(&installed);
    let read_pins = pins.clone().unwrap_or_default();
    let resources = tc_resources::load_book(store, &read_pins, choice, book);
    app.inner.counters.add(AppCounter::BookResourceLoads, 1);
    let (english_ult, _) = tc_resources::suite::english_bibles();
    let mut exact_english_sections: Option<BTreeMap<u16, Vec<u16>>> = None;
    let panes = read_pins
        .extra_scripture
        .iter()
        .map(|pane| {
            let status = resources.text(&TextRole::Pane(pane.id.clone()));
            let (id, version, fallback_abbr) = match status {
                Some(TextStatus::Loaded {
                    pin,
                    rung: Some(Rung::Fallback),
                    ..
                }) => (
                    match pane.id.as_str() {
                        "glt" => "ult",
                        "gst" => "ust",
                        other => other,
                    }
                    .to_owned(),
                    pin.version.as_ref().map(|v| v.as_str().to_owned()),
                    None,
                ),
                Some(TextStatus::Missing(Missing::NotInstalled(pin))) => {
                    let fallback_abbr = (pin.repo != pane.pin.repo).then(|| {
                        match pane.id.as_str() {
                            "glt" | "ult" => "ULT",
                            "gst" | "ust" => "UST",
                            other => other,
                        }
                        .to_owned()
                    });
                    (
                        pane.id.as_str().to_owned(),
                        pin.version.as_ref().map(|v| v.as_str().to_owned()),
                        fallback_abbr,
                    )
                }
                _ => (
                    pane.id.as_str().to_owned(),
                    pane.pin.version.as_ref().map(|v| v.as_str().to_owned()),
                    None,
                ),
            };
            let identity = loaded_identity(store, status);
            let text = status.map_or(LoadedText::Missing, text_state);
            if let (Some(TextStatus::Loaded { pin, .. }), LoadedText::Ready(pane_book)) =
                (status, &text)
            {
                let sections = || {
                    pane_book
                        .chapters
                        .iter()
                        .map(|(&c, m)| (c, m.sections.clone()))
                        .collect()
                };
                if exact_english_sections.is_none() && pin.same_identity(english_ult) {
                    exact_english_sections = Some(sections());
                }
            }
            let (dir, lang) = text_language(pins.as_ref(), status, identity.as_ref(), &gateways);
            LoadedPane {
                id,
                version,
                abbreviation: fallback_abbr
                    .or_else(|| identity.as_ref().and_then(|i| i.abbreviation.clone())),
                dir,
                lang,
                title: identity.and_then(|i| i.title),
                text,
            }
        })
        .collect();
    let original = resources
        .text(&TextRole::OriginalLanguage)
        .map(|status| LoadedPane {
            id: "orig".to_owned(),
            version: match status {
                TextStatus::Loaded { pin, .. }
                | TextStatus::Missing(Missing::NotInstalled(pin)) => {
                    pin.version.as_ref().map(|v| v.as_str().to_owned())
                }
                TextStatus::Missing(_) => None,
            },
            // The Greek and Hebrew tabs keep their own names.
            abbreviation: None,
            title: None,
            // The Hebrew Bible reads right to left (tC4's `SourceCell`).
            dir: match book.testament() {
                tc_core::Testament::Old => Direction::Rtl,
                tc_core::Testament::New => Direction::Ltr,
            },
            lang: Some(
                match book.testament() {
                    tc_core::Testament::Old => "hbo",
                    tc_core::Testament::New => "el",
                }
                .to_owned(),
            ),
            text: text_state(status),
        });
    // The tab is named after the text that loaded: a book the package's simplified Bible lacks
    // shows the English fallback's, which must not carry the package's name (#1048).
    let simplified_pin = match resources.text(&TextRole::Simplified) {
        Some(TextStatus::Loaded { pin, .. }) => Some(pin),
        _ => read_pins
            .set(Rung::Primary)
            .and_then(|set| set.pin(tc_resources::SetSlot::SimplifiedText))
            .or_else(|| {
                read_pins
                    .set(Rung::Fallback)
                    .and_then(|set| set.pin(tc_resources::SetSlot::SimplifiedText))
            }),
    }
    .map(|pin| pin.repo.name().as_str().to_owned());
    let simplified_identity = loaded_identity(store, resources.text(&TextRole::Simplified));
    // The text reads in its own direction and language, by the rule of the source panes
    // (#1139): its metadata's, else its package's.
    let (simplified_dir, simplified_lang) = text_language(
        pins.as_ref(),
        resources.text(&TextRole::Simplified),
        simplified_identity.as_ref(),
        &gateways,
    );
    let simplified_abbreviation = simplified_identity.and_then(|i| i.abbreviation);
    let (simplified, simplified_lang) = match resources.text(&TextRole::Simplified) {
        Some(TextStatus::Loaded { usfm, .. }) => (
            Slot::Ready(ReadySlot {
                items: vec![pane_book(usfm)],
                dir: Some(simplified_dir),
                lang: simplified_lang.clone(),
                fallback: false,
                skipped: 0,
            }),
            simplified_lang,
        ),
        Some(TextStatus::Missing(missing)) => (missing_slot(missing), None),
        None => (Slot::None, None),
    };
    let numbering = Numbering::of(register);
    let fallback_sections = if matches!(numbering, Numbering::Same) {
        exact_english_sections
            .or_else(|| {
                tc_resources::english_literal_book(store, book)
                    .map(|usfm| crate::sources::book_sections(&usfm))
            })
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    LoadedBook {
        book,
        stamp,
        pins,
        resources,
        panes,
        original,
        simplified,
        simplified_pin,
        simplified_abbreviation,
        simplified_lang,
        numbering,
        fallback_sections,
        door43: matches!(choice, HelpsChoice::Dcs),
        gateways,
    }
}

/// What the metadata of the text that loaded says it is: its abbreviation (`TPL`), the name its
/// labels show in place of GLT or GST (#1045), and its full name. Read with the book, from the
/// install the text came from, so a book that fell back to English is named after the English
/// text.
fn loaded_identity(store: &ResourceStore, status: Option<&TextStatus>) -> Option<ResourceIdentity> {
    let Some(TextStatus::Loaded { pin, .. }) = status else {
        return None;
    };
    Some(store.dcs(pin).ok()??.metadata()?.identity)
}

/// The direction and language of a source pane's text: its metadata's, else those of the
/// package it came from ([`rung_dir`], the registry's), else left to right; the helps read by
/// the same rule ([`helps_language`]). A pane's
/// own pin is the primary rung's; a book it lacks loads the fallback rung's English text.
fn text_language(
    pins: Option<&ProjectPins>,
    status: Option<&TextStatus>,
    identity: Option<&ResourceIdentity>,
    gateways: &[tc_resources::gateways::Gateway],
) -> (Direction, Option<String>) {
    use tc_helps::metadata::ScriptDirection;
    let rung = match status {
        Some(TextStatus::Loaded { rung, .. }) => rung.unwrap_or(Rung::Primary),
        _ => Rung::Primary,
    };
    let dir = match identity.and_then(|i| i.direction) {
        Some(ScriptDirection::Rtl) => Direction::Rtl,
        Some(ScriptDirection::Ltr) => Direction::Ltr,
        None => rung_dir(pins, Some(rung), gateways).unwrap_or(Direction::Ltr),
    };
    let lang = match identity {
        Some(identity) => Some(identity.language.clone()),
        None => package_gateway(pins, Some(rung), gateways).map(|g| g.language.as_ref().to_owned()),
    };
    (dir, lang)
}

impl App {
    /// The open session's resources of `book`, read at its first need and kept with the
    /// previous book's.
    pub(crate) async fn loaded_book(
        &self,
        session: &Arc<ProjectSession>,
        book: BookId,
    ) -> Result<Arc<LoadedBook>, ApiError> {
        let choice = helps_choice(&session.read());
        self.loaded_book_with(session, book, choice).await
    }

    /// The book's resources read with the Door43 helps, as the check lists derive from them
    /// (Q33): the screen's own when its helps setting is Door43.
    pub(crate) async fn loaded_book_for_checks(
        &self,
        session: &Arc<ProjectSession>,
        book: BookId,
    ) -> Result<Arc<LoadedBook>, ApiError> {
        self.loaded_book_with(session, book, HelpsChoice::Dcs).await
    }

    async fn loaded_book_with(
        &self,
        session: &Arc<ProjectSession>,
        book: BookId,
        choice: HelpsChoice,
    ) -> Result<Arc<LoadedBook>, ApiError> {
        let read = session.read();
        let stamp = resources_stamp(&read);
        let door43 = matches!(choice, HelpsChoice::Dcs);
        let mut books = session.books().books.lock().await;
        if let Some(found) = books
            .iter()
            .find(|b| b.book == book && b.stamp == stamp && b.door43 == door43)
        {
            return Ok(found.clone());
        }
        let pins = project_pins(&read).map_err(|reason| ApiError::BadRequest {
            field: "pins".to_owned(),
            reason,
        })?;
        let register = versification(&read);
        let app = self.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            load(book, stamp, pins, &choice, register.as_ref(), &app)
        })
        .await
        .map_err(|stopped| {
            self.internal(
                "a book's resources could not be read",
                crate::reports::facts(serde_json::json!({
                    "book": book.code(),
                    "stopped": crate::jobs::stop_reason(stopped),
                })),
            )
        })?;
        let loaded = Arc::new(loaded);
        books.retain(|b| b.book != book || b.door43 != door43);
        books.push(loaded.clone());
        let over = books.len().saturating_sub(BOOKS_KEPT);
        books.drain(..over);
        Ok(loaded)
    }
}

// ---------------------------------------------------------------------------------------
// session/open, session/close
// ---------------------------------------------------------------------------------------

impl Handle<Open> for App {
    async fn handle(&self, req: Open) -> Result<JobId, ApiError> {
        // Opening any project stops the Home summary that runs (§4.5).
        self.cancel_home_summary();
        let app = self.clone();
        let spec = JobSpec::new(JobKind::Open, Phase::Open(OpenPhase::FinishingWork))
            .project(req.project.clone());
        Ok(self
            .inner
            .jobs
            .start_typed::<Open, _, _>(
                spec,
                move |ctx| async move { app.open_job(req, ctx).await },
            ))
    }
}

impl App {
    async fn open_job(&self, req: Open, ctx: JobCtx) -> Result<Box<OpenedProject>, JobEnd> {
        #[cfg(feature = "test-hooks")]
        self.hold_at(tc_api::test::HoldPoint::Open).await;
        let session = self
            .inner
            .sessions
            .open_screen(&req.project, ctx.progress.clone())
            .await
            .map_err(|failure| JobEnd::Failed(crate::wire::error::open_failure(failure)))?;
        let now = self.inner.clock.now();
        self.inner.prefs.record_last_used(req.project.clone(), now);
        let store = self.inner.sessions.store().clone();
        let folder = req.project.clone();
        let peek = tokio::task::spawn_blocking(move || store.peek(&folder))
            .await
            .ok()
            .and_then(Result::ok);
        let opened = self.read(&session.at).map_err(JobEnd::Failed)?;
        let kind = crate::home::api_kind(opened.handle().facts().kind);
        // Installed-aware: a gateway kept only by its local install (dropped from the catalog
        // layers) must still adopt its installed Bibles on open (J13).
        let installed = self.installed_pins().await.unwrap_or_default();
        let known_gateways = self.inner.catalog.gateways(&installed);
        let adopt_gateway = project_pins(&opened.read())
            .ok()
            .flatten()
            .and_then(|pins| {
                let primary = pins.primary.as_ref()?;
                let gateway = tc_resources::gateways::of_set_in(&known_gateways, primary)?;
                if gateway.language == "en" {
                    return None;
                }
                let (en_lit, en_simp) = tc_resources::suite::english_bibles();
                let needs_pane = pins
                    .extra_scripture
                    .iter()
                    .any(|p| p.pin.repo == en_lit.repo || p.pin.repo == en_simp.repo);
                let needs_slot = !primary
                    .pins
                    .contains_key(&tc_resources::SetSlot::SimplifiedText);
                (needs_pane || needs_slot).then_some(gateway)
            });
        if let Some(gateway) = adopt_gateway {
            let _ = self.adopt_package_bibles_on_open(&opened, gateway).await;
        }
        let (metadata, text_direction) = match peek {
            Some(p) => (p.metadata, p.text_direction),
            None => (
                Err("the project's metadata could not be read".to_owned()),
                None,
            ),
        };
        let facts =
            crate::home::card_facts(&metadata, text_direction.as_deref(), &req.project, kind);
        let place = req.unit.and_then(|unit| {
            let key = match unit {
                OpenUnit::Book(book) => book.code().to_owned(),
                OpenUnit::Story(story) => format!("story:{}", story.get()),
            };
            self.inner
                .prefs
                .place(&session.id, &key)
                .map(|place| KeptPlace {
                    mode: place.mode,
                    chapter: place.chapter,
                    tool: place.tool,
                })
        });
        if let Some(OpenUnit::Book(book)) = req.unit {
            self.inner.prefs.record_place(
                session.id.clone(),
                tc_api::prefs::PlaceUpdate::BookOpened { book },
            );
        }
        self.inner.bts.cancel_other_projects(&session.id).await;
        Ok(Box::new(OpenedProject {
            draft_unit: self
                .inner
                .prefs
                .draft_unit(&session.id)
                .unwrap_or(DraftUnit::Section),
            name: facts.name,
            tag: facts.tag.unwrap_or_default(),
            dir: facts.dir,
            kind,
            books: facts.books.unwrap_or_default(),
            place,
            session,
        }))
    }
}

impl Handle<Close> for App {
    async fn handle(&self, req: Close) -> Result<(), ApiError> {
        if let Ok(session) = self.read(&req.at) {
            self.inner.bts.cancel_project(session.id()).await;
        }
        self.inner
            .sessions
            .leave_screen(&req.at)
            .map_err(|_| ApiError::NotSaved(NotSaved::StaleScope))
    }
}

/// The save indicator's Retry after a failed checkpoint (D1): the same checkpoint again.
impl Handle<tc_api::session::RetryCheckpoint> for App {
    async fn handle(
        &self,
        req: tc_api::session::RetryCheckpoint,
    ) -> Result<tc_api::event::CheckpointOutcome, ApiError> {
        let session = self.read(&req.at)?;
        Ok(self
            .inner
            .sessions
            .checkpoint(
                &session,
                crate::backend::CheckpointReason::Other("retry".to_owned()),
            )
            .await)
    }
}

/// A mode switch (D1, tC4 `go`): the checkpoint of the mode left, when the policy says so.
impl Handle<tc_api::session::LeaveMode> for App {
    async fn handle(&self, req: tc_api::session::LeaveMode) -> Result<(), ApiError> {
        use crate::backend::CheckpointReason;
        use tc_api::session::ScreenMode;
        let session = self.read(&req.at)?;
        let reason = match req.from {
            ScreenMode::Translate => CheckpointReason::LeavingTranslate,
            ScreenMode::Understand => CheckpointReason::LeavingMode("Understand".to_owned()),
            ScreenMode::Check => CheckpointReason::LeavingMode("Check".to_owned()),
            ScreenMode::CommunityChecking => {
                CheckpointReason::LeavingMode("Community Checking".to_owned())
            }
        };
        let sessions = self.inner.sessions.clone();
        // The switch does not wait for the commit: tC4 starts it and moves on.
        tokio::spawn(async move {
            sessions.mode_switch(&session, reason).await;
        });
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// D1: the question about changed books, and the kept copies
// ---------------------------------------------------------------------------------------

impl App {
    /// The lists after a store call, also told to every page of the session.
    fn outside_after(
        &self,
        session: &ProjectSession,
        done: Result<(), crate::backend::StoreError>,
    ) -> Result<tc_api::session::OutsideEdits, ApiError> {
        done.map_err(outside_refusal)?;
        Ok(self.inner.sessions.publish_outside(session))
    }
}

/// A refused answer about a kept copy: one imported or dismissed already is `NotKept`, never
/// a 0/0 report; any other is a disk refusal with the store's words.
fn outside_refusal(error: crate::backend::StoreError) -> ApiError {
    match error {
        crate::backend::StoreError::NotKept => {
            ApiError::NotSaved(NotSaved::Refused(tc_api::write::SaveRefusal::NotKept))
        }
        error => ApiError::NotSaved(NotSaved::Disk(error.to_string())),
    }
}

impl Handle<tc_api::session::Focus> for App {
    async fn handle(
        &self,
        req: tc_api::session::Focus,
    ) -> Result<tc_api::session::OutsideEdits, ApiError> {
        let session = self.write_session(&req.at)?;
        let done = session.handle().focus().await;
        self.outside_after(&session, done)
    }
}

impl Handle<tc_api::session::ImportKept> for App {
    async fn handle(
        &self,
        req: tc_api::session::ImportKept,
    ) -> Result<tc_api::session::KeptImported, ApiError> {
        let session = self.write_session(&req.at)?;
        let file = session
            .handle()
            .outside_edits()
            .kept
            .iter()
            .find(|k| k.copy == req.copy)
            .map(|k| k.file.clone())
            .ok_or(ApiError::NotSaved(NotSaved::Refused(
                tc_api::write::SaveRefusal::NotKept,
            )))?;
        let book = book_of_file(&file);
        let report = session.handle().import_kept(&req.copy).await;
        let report = report.map_err(outside_refusal)?;
        Ok(tc_api::session::KeptImported {
            file,
            book,
            imported: report.imported,
            to_review: report.to_review,
            book_added: report.book_added,
            outside: self.inner.sessions.publish_outside(&session),
        })
    }
}

impl Handle<tc_api::session::NotNow> for App {
    async fn handle(
        &self,
        req: tc_api::session::NotNow,
    ) -> Result<tc_api::session::OutsideEdits, ApiError> {
        let session = self.write_session(&req.at)?;
        let done = session.handle().not_now(&req.file).await;
        self.outside_after(&session, done)
    }
}

impl Handle<tc_api::session::DismissNotice> for App {
    async fn handle(
        &self,
        req: tc_api::session::DismissNotice,
    ) -> Result<tc_api::session::OutsideEdits, ApiError> {
        let session = self.write_session(&req.at)?;
        let done = session.handle().dismiss_kept(&req.copy).await;
        self.outside_after(&session, done)
    }
}

/// The book an `ingredients/<CODE>.usfm` path is.
fn book_of_file(file: &str) -> Option<BookId> {
    let code = file.strip_prefix("ingredients/")?.strip_suffix(".usfm")?;
    code.parse().ok()
}

// ---------------------------------------------------------------------------------------
// editor/book, editor/sources
// ---------------------------------------------------------------------------------------

impl Handle<Book> for App {
    async fn handle(&self, req: Book) -> Result<BookView, ApiError> {
        let session = self.read(&req.at)?;
        let read = session.read();
        let chapters = read.chapters_of(req.book);
        if chapters.is_empty() {
            return Err(not_found(req.book.code()));
        }
        let mut draft = crate::drafted::BookDraft::default();
        for &chapter in &chapters {
            for key in read.chapter_keys(req.book, chapter).verses {
                if let Some(Record::Verse { verse, value, .. }) = read.projected(&key) {
                    crate::drafted::count_verse(&mut draft, verse.get(), &value);
                }
            }
        }
        let mut comments = Vec::new();
        for key in read.comments_of(req.book) {
            let Some(Record::Comment { value, .. }) = read.projected(&key) else {
                continue;
            };
            let CommentTarget::Verse { chapter, verse, .. } = value.target else {
                continue;
            };
            comments.push(CommentView {
                token: self.shown_token(&read, &key)?,
                chapter: chapter.get(),
                verse: verse.get(),
                text: value.text,
                at: WallMs(read.written_at(&key).map_or(0, |at| at.0)),
            });
        }
        comments.sort_by_key(|c| c.at);
        let summary = self.inner.home.last_known(&session.scope().project);
        let rail = read
            .projected_books()
            .into_iter()
            .map(|book| RailBook {
                book,
                drafted: if book == req.book {
                    Known::Known(draft.percent())
                } else {
                    summary
                        .as_ref()
                        .and_then(|s| s.books.iter().find(|(b, _)| *b == book))
                        .and_then(|(_, d)| d.map(|d| Known::Known(d.percent())))
                        .unwrap_or(Known::Unknown)
                },
            })
            .collect();
        Ok(BookView {
            view: crate::wire::scope::view(read.seq()),
            book: req.book,
            chapters,
            rail,
            comments,
        })
    }
}

impl Handle<Sources> for App {
    async fn handle(&self, req: Sources) -> Result<SourcesView, ApiError> {
        let session = self.read(&req.at)?;
        let loaded = self.loaded_book(&session, req.book).await?;
        let frame = loaded.frame(&session.read(), req.chapter);
        let (books, primary_book) = match &frame {
            SourceFrame::Mapped { rows } => {
                let mut targets = BTreeSet::new();
                for row in rows {
                    if let RowSource::Verse { book, .. } = &row.source {
                        targets.insert(*book);
                    }
                }
                let mut books = BTreeMap::new();
                books.insert(req.book, loaded.clone());
                for &target in &targets {
                    if target != req.book {
                        books.insert(target, self.loaded_book(&session, target).await?);
                    }
                }
                let primary_book = if targets.len() == 1 {
                    targets.into_iter().next().unwrap_or(req.book)
                } else {
                    req.book
                };
                (books, primary_book)
            }
            SourceFrame::Same | SourceFrame::Unknown => (BTreeMap::new(), req.book),
        };
        let primary = books
            .get(&primary_book)
            .map_or(loaded.as_ref(), Arc::as_ref);
        let pane_view = |pane: &LoadedPane, text: PaneText| SourcePane {
            id: pane.id.clone(),
            abbreviation: pane.abbreviation.clone(),
            title: pane.title.clone(),
            version: pane.version.clone(),
            dir: pane.dir,
            lang: pane.lang.clone(),
            text,
        };
        let pane_text =
            |pane: &LoadedPane, ready: &dyn Fn(&PaneBook) -> PaneChapter| match &pane.text {
                LoadedText::Ready(book) => PaneText::Ready(ready(book)),
                LoadedText::NotInstalled => PaneText::NotInstalled,
                LoadedText::Missing => PaneText::Missing,
                LoadedText::Error(reason) => PaneText::Error {
                    reason: reason.clone(),
                },
            };
        let panes = primary
            .panes
            .iter()
            .enumerate()
            .map(|(idx, pane)| {
                let text = pane_text(pane, &|book| match &frame {
                    SourceFrame::Same => book
                        .chapters
                        .get(&req.chapter)
                        .map(ChapterModel::view)
                        .unwrap_or_default(),
                    SourceFrame::Mapped { rows } => mapped_chapter(
                        |b| {
                            books
                                .get(&b)
                                .and_then(|lb| lb.panes.get(idx))
                                .and_then(LoadedPane::ready_book)
                        },
                        rows,
                    ),
                    SourceFrame::Unknown => PaneChapter::default(),
                });
                pane_view(pane, text)
            })
            .collect();
        let original = primary.original.as_ref().map(|pane| {
            let text = pane_text(pane, &|book| match &frame {
                SourceFrame::Same => book
                    .chapters
                    .get(&req.chapter)
                    .map(ChapterModel::view)
                    .unwrap_or_default(),
                SourceFrame::Mapped { rows } => mapped_chapter(
                    |b| {
                        books
                            .get(&b)
                            .and_then(|lb| lb.original.as_ref())
                            .and_then(LoadedPane::ready_book)
                    },
                    rows,
                ),
                SourceFrame::Unknown => PaneChapter::default(),
            });
            pane_view(pane, text)
        });
        let fallback_sections = match &frame {
            SourceFrame::Same => loaded
                .fallback_sections
                .get(&req.chapter)
                .cloned()
                .unwrap_or_default(),
            SourceFrame::Mapped { .. } | SourceFrame::Unknown => Vec::new(),
        };
        Ok(SourcesView {
            panes,
            original,
            frame,
            fallback_sections,
            source_book: primary_book,
        })
    }
}

// ---------------------------------------------------------------------------------------
// helps/passage, helps/article
// ---------------------------------------------------------------------------------------

/// A help's reference as tC4's `contextId.reference` holds it: the chapter and verse parts
/// as written (`1:1`, `1:intro`, `front:intro`, `1:1-3`).
pub(crate) fn parts(reference: &HelpRef) -> Option<(RefPart, RefPart)> {
    let text = reference.tsv_text();
    let (chapter, verse) = text.split_once(':')?;
    Some((RefPart::parse(chapter).ok()?, RefPart::parse(verse).ok()?))
}

fn in_chapter(chapter: &RefPart, wanted: u16) -> bool {
    chapter.as_str().parse::<u16>().ok() == Some(wanted)
}

pub(crate) fn api_spans(spans: Vec<tc_helps::blocks::Span>) -> Vec<ArticleSpan> {
    spans
        .into_iter()
        // Every field named, so a mark tc-helps adds fails to compile here until it is sent.
        .map(|s| {
            let tc_helps::blocks::Span {
                text,
                bold,
                italic,
                sup,
                underline,
            } = s;
            ArticleSpan {
                text,
                bold,
                italic,
                sup,
                underline,
            }
        })
        .collect()
}

pub(crate) fn blocks(markdown: &str) -> Vec<ArticleBlock> {
    use tc_helps::blocks::BlockKind as Kind;
    tc_helps::blocks::render_article_blocks(markdown)
        .into_iter()
        .map(|b| ArticleBlock {
            kind: match b.kind {
                Kind::Heading => BlockKind::H,
                Kind::Item => BlockKind::Li,
                Kind::Numbered => BlockKind::Ol,
                Kind::Paragraph => BlockKind::P,
                Kind::Row => BlockKind::Tr,
            },
            quote: b.quote,
            spans: api_spans(b.spans),
            depth: b.depth,
            number: b.number,
            cells: b.cells.into_iter().map(api_spans).collect(),
            header: b.header,
        })
        .collect()
}

/// tC4's number for an occurrence: `-1` for every one, `0` for none, and 1 where the
/// resource records none.
pub(crate) fn occurrence(o: Occurrence) -> i32 {
    match o {
        Occurrence::NotTied => 0,
        Occurrence::Nth(n) => i32::try_from(n.get()).unwrap_or(i32::MAX),
        Occurrence::All => -1,
        Occurrence::Unrecorded => 1,
    }
}

pub(crate) fn item_id(id: &HelpItemId) -> String {
    match id {
        HelpItemId::Row(row) => row.as_str().to_owned(),
        HelpItemId::Aquifer(content) => content.as_str().to_owned(),
    }
}

/// A words article's name: its slug, or an Aquifer article's content id.
pub(crate) fn word_slug(id: &WordArticleId) -> String {
    match id {
        WordArticleId::Dcs { slug, .. } => slug.as_str().to_owned(),
        WordArticleId::Aquifer(content) => content.as_str().to_owned(),
    }
}

/// The manuals tC4 probes for a note's article, in its order (`TA_SECTIONS`,
/// `tC4:src/data/articles.ts:18`).
pub(crate) const MANUALS: [Manual; 4] = [
    Manual::Translate,
    Manual::Checking,
    Manual::Process,
    Manual::Intro,
];

impl LoadedBook {
    /// How the project numbers `chapter` against the sources.
    fn frame(&self, read: &CountingSnapshot, chapter: u16) -> SourceFrame {
        match self.numbering {
            Numbering::Same => SourceFrame::Same,
            Numbering::Unknown => SourceFrame::Unknown,
            Numbering::Other(scheme) => SourceFrame::Mapped {
                rows: numbering::rows(
                    scheme,
                    self.book,
                    chapter,
                    &project_verses(read, self.book, chapter),
                ),
            },
        }
    }

    /// Where a help of the sources stands in the project's `chapter`, if it is there.
    fn place(&self, frame: &SourceFrame, chapter: u16, reference: &HelpRef) -> Option<Placed> {
        let (c, v) = parts(reference)?;
        match (frame, self.numbering) {
            (SourceFrame::Same, _) => in_chapter(&c, chapter).then(|| Placed {
                source_chapter: chapter,
                source_verse: v.clone(),
                chapter: c,
                verse: v,
            }),
            (SourceFrame::Mapped { .. }, Numbering::Other(scheme)) => {
                let (at, verse) = numbering::place(scheme, self.book, &c, &v)?;
                (at == chapter).then_some(Placed {
                    source_chapter: c.as_str().parse().ok()?,
                    source_verse: v,
                    chapter: RefPart::parse(&chapter.to_string()).ok()?,
                    verse,
                })
            }
            _ => None,
        }
    }

    /// Each pane's rendering of a placed help's quote, its tokens under the verse keys the
    /// pane shows them at.
    fn placed_focus(
        &self,
        frame: &SourceFrame,
        placed: &Placed,
        quote: &Quote,
        occurrence: Occurrence,
    ) -> Vec<PaneFocus> {
        let mut focus = self.focus(
            placed.source_chapter,
            &placed.source_verse,
            quote,
            occurrence,
        );
        let SourceFrame::Mapped { rows } = frame else {
            return focus;
        };
        for pane in &mut focus {
            let Some(LoadedPane {
                text: LoadedText::Ready(book),
                ..
            }) = self
                .panes
                .iter()
                .chain(self.original.iter())
                .find(|p| p.id == pane.pane)
            else {
                continue;
            };
            pane.lit = std::mem::take(&mut pane.lit)
                .into_iter()
                .filter_map(|lit| {
                    let row = rows.iter().find(|row| {
                        matches!(row.source, RowSource::Verse { book: row_book, chapter, .. } if row_book == self.book && chapter == placed.source_chapter)
                            && row_verse(|b| (b == self.book).then_some(book), row)
                                .is_some_and(|m| m.key == lit.verse)
                    })?;
                    Some(LitVerse {
                        verse: row.verse.clone(),
                        tokens: lit.tokens,
                    })
                })
                .collect();
        }
        focus
    }

    /// Each ready pane's rendering of a quote and the tokens that render it.
    fn focus(
        &self,
        chapter: u16,
        verse: &RefPart,
        quote: &Quote,
        occurrence: Occurrence,
    ) -> Vec<PaneFocus> {
        self.panes
            .iter()
            .filter_map(|pane| {
                let LoadedText::Ready(book) = &pane.text else {
                    return None;
                };
                let (title, lit) = book
                    .chapters
                    .get(&chapter)
                    .map(|c| c.focus(verse.as_str(), quote, occurrence))
                    .unwrap_or_default();
                Some(PaneFocus {
                    pane: pane.id.clone(),
                    title,
                    lit,
                })
            })
            .chain(self.original.iter().filter_map(|pane| {
                let LoadedText::Ready(book) = &pane.text else {
                    return None;
                };
                Some(PaneFocus {
                    pane: pane.id.clone(),
                    title: None,
                    lit: book
                        .chapters
                        .get(&chapter)
                        .map(|c| c.original_focus(verse.as_str(), quote, occurrence))
                        .unwrap_or_default(),
                })
            }))
            .collect()
    }

    fn passage(&self, chapter: u16, frame: &SourceFrame) -> PassageView {
        let helps = &self.resources.helps;
        let parts_of = |part| self.resources.parts.get(&part);
        let resources = self.resources_ref();
        let language = |part| shown_language(&resources, part);
        let notes = slot(
            parts_of(HelpsPart::Notes),
            language(HelpsPart::Notes),
            || {
                helps
                    .notes()
                    .iter()
                    .filter_map(|note| {
                        let at = self.place(frame, chapter, &note.reference)?;
                        let academy = note
                            .support_reference
                            .as_ref()
                            .and_then(|a| a.slug())
                            .map(str::to_owned);
                        Some(NoteCard {
                            id: item_id(&note.id),
                            panes: self.placed_focus(frame, &at, &note.quote, note.occurrence),
                            chapter: at.chapter,
                            verse: at.verse,
                            quote: note.quote.as_str().to_owned(),
                            occurrence: occurrence(note.occurrence),
                            note: blocks(&note.text),
                            academy_title: academy
                                .as_deref()
                                .and_then(|slug| academy_title(helps, slug)),
                            academy,
                        })
                    })
                    .collect()
            },
        );
        let words = slot(
            parts_of(HelpsPart::WordLinks),
            language(HelpsPart::WordLinks),
            || {
                helps
                    .word_links()
                    .iter()
                    .filter_map(|link| {
                        let at = self.place(frame, chapter, &link.reference)?;
                        let category = link.article.category().map(|c| c.folder().to_owned());
                        let slug = word_slug(&link.article);
                        Some(WordCard {
                            id: item_id(&link.id),
                            panes: self.placed_focus(frame, &at, &link.orig_words, link.occurrence),
                            chapter: at.chapter,
                            verse: at.verse,
                            quote: link.orig_words.as_str().to_owned(),
                            occurrence: occurrence(link.occurrence),
                            intro: word_intro(helps, category.clone(), slug.clone()),
                            category,
                            slug,
                        })
                    })
                    .collect()
            },
        );
        let questions = slot(
            parts_of(HelpsPart::Questions),
            language(HelpsPart::Questions),
            || {
                helps
                    .questions()
                    .iter()
                    .filter_map(|q| {
                        let at = self.place(frame, chapter, &q.reference)?;
                        Some(QuestionCard {
                            id: item_id(&q.id),
                            chapter: at.chapter,
                            verse: at.verse,
                            question: q.question.clone(),
                            response: q.response.clone(),
                        })
                    })
                    .collect()
            },
        );
        let simplified = match &self.simplified {
            Slot::Ready(ready) => Slot::Ready(ReadySlot {
                items: ready
                    .items
                    .first()
                    .map(|book| simplified_verses(self.book, book, chapter, frame))
                    .unwrap_or_default(),
                dir: ready.dir,
                lang: ready.lang.clone(),
                fallback: ready.fallback,
                skipped: ready.skipped,
            }),
            Slot::None => Slot::None,
            Slot::Fetch => Slot::Fetch,
            Slot::Missing => Slot::Missing,
            Slot::OldTwl => Slot::OldTwl,
            Slot::Error { reason } => Slot::Error {
                reason: reason.clone(),
            },
        };
        let other_book = match frame {
            SourceFrame::Mapped { rows }
                if !rows.is_empty()
                    && rows.iter().all(|row| is_other_book(self.book, &row.source)) =>
            {
                rows.first()
                    .and_then(|row| other_book_ref(self.book, &row.source))
            }
            _ => None,
        };
        PassageView {
            notes,
            words,
            questions,
            simplified,
            simplified_pin: self.simplified_pin.clone(),
            simplified_abbreviation: self.simplified_abbreviation.clone(),
            simplified_lang: self.simplified_lang.clone(),
            other_book,
        }
    }
}

/// The simplified text's verses of a project chapter: under another numbering, each row's
/// source verse, labelled with its place in the sources (tC4's `simplifiedVerses`).
fn simplified_verses(
    open_book: BookId,
    book: &PaneBook,
    chapter: u16,
    frame: &SourceFrame,
) -> Vec<SimplifiedVerse> {
    match frame {
        SourceFrame::Same => book
            .chapters
            .get(&chapter)
            .map(|c| {
                c.verses
                    .iter()
                    .map(|v| SimplifiedVerse {
                        key: v.key.clone(),
                        text: v.view.text.clone(),
                        source: None,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        SourceFrame::Mapped { rows } => rows
            .iter()
            .filter_map(|row| {
                let RowSource::Verse {
                    book: source_book,
                    chapter,
                    verse,
                } = &row.source
                else {
                    return None;
                };
                if *source_book != open_book {
                    return None;
                }
                Some(SimplifiedVerse {
                    key: row.verse.clone(),
                    text: row_verse(|b| (b == open_book).then_some(book), row)?
                        .view
                        .text
                        .clone(),
                    source: Some(format!("{chapter}:{verse}")),
                })
            })
            .collect(),
        SourceFrame::Unknown => Vec::new(),
    }
}

impl Handle<Passage> for App {
    async fn handle(&self, req: Passage) -> Result<PassageView, ApiError> {
        let session = self.read(&req.at)?;
        let loaded = self.loaded_book(&session, req.book).await?;
        let frame = loaded.frame(&session.read(), req.chapter);
        let view = tokio::task::spawn_blocking(move || loaded.passage(req.chapter, &frame))
            .await
            .map_err(|stopped| {
                self.internal(
                    "a chapter's helps could not be made",
                    crate::reports::facts(serde_json::json!({
                        "stopped": crate::jobs::stop_reason(stopped),
                    })),
                )
            })?;
        Ok(view)
    }
}

/// A words article as tC4's pane draws it: the whole file, its `# Title` line included
/// (`readTwArticle`, `tC4:src/data/articles.ts:57-66`). tc-helps keeps the title apart; an
/// article whose file had no title line has the slug for its title, and gets no heading back.
pub(crate) fn word_body(title: &str, slug: &str, body: &str) -> String {
    if title == slug {
        body.to_owned()
    } else {
        format!("# {title}\n\n{body}")
    }
}

/// An article found: its title, its markdown and where it is in its repository, as tC4 names it
/// (`ArticleFile::ipath`).
struct Found<'a> {
    title: &'a str,
    body: &'a str,
    path: String,
}

/// The article `link` names, and the part its language comes from. Translation Academy's is
/// found by slug, a word's by folder and slug.
fn find_article<'a>(
    helps: &'a tc_helps::Helps,
    link: &ArticleLink,
    (academy, words): (HelpsPart, HelpsPart),
) -> (Option<Found<'a>>, HelpsPart) {
    match link {
        ArticleLink::Academy { slug } => (
            Slug::parse(slug).ok().and_then(|slug| {
                MANUALS.iter().find_map(|manual| {
                    let id = AcademyArticleId::Dcs {
                        manual: *manual,
                        slug: slug.clone(),
                    };
                    helps.academy_article(&id).map(|f| Found {
                        title: f.item.title.as_str(),
                        body: f.item.body.as_str(),
                        path: format!("{}/{}/01.md", manual.folder(), slug.as_str()),
                    })
                })
            }),
            academy,
        ),
        ArticleLink::Words { category, slug } => (
            category
                .as_deref()
                .and_then(WordCategory::parse)
                .zip(Slug::parse(slug).ok())
                .and_then(|(category, slug)| {
                    let path = format!("payload/{}/{}.md", category.folder(), slug.as_str());
                    helps
                        .word_article(&WordArticleId::Dcs { category, slug })
                        .map(|f| Found {
                            title: f.item.title.as_str(),
                            body: f.item.body.as_str(),
                            path,
                        })
                }),
            words,
        ),
    }
}

/// The article behind a check or a help, as the screens draw it.
pub(crate) fn article_view(loaded: &LoadedBook, link: &ArticleLink) -> ArticleView {
    resources_article_view(
        &loaded.resources_ref(),
        link,
        (HelpsPart::Notes, HelpsPart::WordLinks),
    )
}

/// What an article is read from: a book's or a story project's loaded helps.
pub(crate) struct BookResourcesRef<'a> {
    pub(crate) helps: &'a tc_helps::Helps,
    pub(crate) parts: &'a std::collections::BTreeMap<HelpsPart, PartStatus>,
    pub(crate) pins: Option<&'a ProjectPins>,
    pub(crate) gateways: &'a [tc_resources::gateways::Gateway],
}

/// The same article rendering for both resource kinds, retaining its repository path.
pub(crate) fn resources_article_view(
    resources: &BookResourcesRef<'_>,
    link: &ArticleLink,
    parts: (HelpsPart, HelpsPart),
) -> ArticleView {
    let (found, part) = find_article(resources.helps, link, parts);
    // The article reads in the language of the package it came from, else of the part that
    // links to it.
    let articles = match link {
        ArticleLink::Academy { .. } => HelpsPart::AcademyArticles,
        ArticleLink::Words { .. } => HelpsPart::WordArticles,
    };
    let status = resources
        .parts
        .get(&articles)
        .filter(|s| s.is_loaded())
        .or_else(|| resources.parts.get(&part));
    let language = helps_language(resources.pins, status, resources.gateways);
    match found {
        Some(Found { title, body, path }) => {
            let body = match link {
                ArticleLink::Academy { .. } => body.to_owned(),
                ArticleLink::Words { slug, .. } => word_body(title, slug, body),
            };
            ArticleView::Found {
                title: title.to_owned(),
                path,
                blocks: blocks(&body),
                dir: language.dir.unwrap_or(Direction::Ltr),
                lang: language.lang,
            }
        }
        None => ArticleView::Missing,
    }
}

/// The title of the article `link` names, when the resources carry it.
pub(crate) fn article_title(loaded: &LoadedBook, link: &ArticleLink) -> Option<String> {
    find_article(
        &loaded.resources.helps,
        link,
        (HelpsPart::Notes, HelpsPart::WordLinks),
    )
    .0
    .map(|found| found.title.to_owned())
}

/// The title of the Translation Academy article `slug` names, when the helps carry it.
pub(crate) fn academy_title(helps: &tc_helps::Helps, slug: &str) -> Option<String> {
    let link = ArticleLink::Academy {
        slug: slug.to_owned(),
    };
    find_article(helps, &link, (HelpsPart::Notes, HelpsPart::WordLinks))
        .0
        .map(|found| found.title.to_owned())
}

/// The first paragraph of a words article, which a word's card shows; empty when the helps do
/// not carry the article or it has no paragraph.
pub(crate) fn word_intro(
    helps: &tc_helps::Helps,
    category: Option<String>,
    slug: String,
) -> Vec<ArticleBlock> {
    let link = ArticleLink::Words { category, slug };
    let Some(found) = find_article(helps, &link, (HelpsPart::Notes, HelpsPart::WordLinks)).0 else {
        return Vec::new();
    };
    // Paragraph by paragraph, so a card reads only the top of a long article.
    found
        .body
        .split("\n\n")
        .flat_map(blocks)
        .find(|b| b.kind == BlockKind::P && b.quote == 0)
        .into_iter()
        .collect()
}

/// [`article_title`] in the helps of either resource kind.
pub(crate) fn resources_article_title(
    resources: &BookResourcesRef<'_>,
    link: &ArticleLink,
    parts: (HelpsPart, HelpsPart),
) -> Option<String> {
    find_article(resources.helps, link, parts)
        .0
        .map(|found| found.title.to_owned())
}

impl Handle<Article> for App {
    async fn handle(&self, req: Article) -> Result<ArticleView, ApiError> {
        let session = self.read(&req.at)?;
        let loaded = self.loaded_book(&session, req.book).await?;
        Ok(article_view(&loaded, &req.link))
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "test code: a failed unwrap is a failed test"
)]
mod tests {
    use super::*;

    /// #1137: a pane's text reads in its metadata's direction and language, else its
    /// package's: the primary set's for the pane's own text, the fallback set's for the English
    /// text of a book the pane lacks. A text with no metadata (a Resource Container) takes the
    /// set's language too.
    #[test]
    fn a_pane_reads_in_its_metadatas_else_its_packages_direction() {
        let mut pins = tc_resources::suite::project_pins();
        let primary = pins.primary.as_mut().unwrap();
        primary.gateway = tc_resources::SetGateway::Named {
            gateway: tc_resources::GatewayLanguage {
                language: "ar".to_owned(),
                owner: "BSOJ".parse().unwrap(),
            },
            extra: serde_json::Map::new(),
        };
        let loaded = |rung: Option<Rung>| TextStatus::Loaded {
            pin: tc_resources::ResourcePin::new(
                "git.door43.org/BSOJ/ar_avd".parse().unwrap(),
                "1".repeat(40).parse().unwrap(),
            ),
            rung,
            usfm: String::new(),
        };
        let pins = Some(&pins);
        let built_ins = &tc_resources::gateways::GATEWAYS;
        assert_eq!(
            text_language(pins, Some(&loaded(None)), None, built_ins),
            (Direction::Rtl, Some("ar".to_owned())),
            "the pane's own text, with no metadata"
        );
        assert_eq!(
            text_language(pins, Some(&loaded(Some(Rung::Fallback))), None, built_ins),
            (Direction::Ltr, Some("en".to_owned())),
            "a book the pane lacks: the fallback set's English"
        );
        let stated = tc_helps::metadata::parse_rc_manifest(
            "dublin_core:\n  identifier: avd\n  language:\n    identifier: ar\n    direction: ltr\n",
        )
        .unwrap()
        .identity;
        assert_eq!(
            text_language(pins, Some(&loaded(None)), Some(&stated), built_ins),
            (Direction::Ltr, Some("ar".to_owned())),
            "a stated direction wins"
        );
        assert_eq!(
            text_language(None, None, None, built_ins),
            (Direction::Ltr, None)
        );
    }

    /// tC4 #118: in `rsc`, Jonah 2:1 is the sources' 1:17. The pane shows that verse under the
    /// project's key, and the next under the next.
    #[test]
    fn a_pane_in_another_numbering_shows_the_source_verse_under_the_projects_key() {
        let usfm = "\\id JON\n\\c 1\n\\p\n\\v 16 The men feared.\n\\v 17 A great fish swallowed Jonah.\n\\c 2\n\\p\n\\v 1 Jonah prayed.\n";
        let pane = pane_book(usfm);
        let rsc = tc_versification::StandardScheme::Rsc.scheme();
        let rows = numbering::rows(rsc, BookId::Jonah, 2, &[(1, 1), (2, 2)]);
        let chapter = mapped_chapter(|b| (b == BookId::Jonah).then_some(&pane), &rows);
        assert_eq!(
            chapter.sections,
            vec![1, 2],
            "INV-CROSS-FRAME-SECTIONS: Jonah 2:1 (source 1:17) and 2:2 (source 2:1) stay in separate sections across source chapters"
        );
        let shown: Vec<(&str, &str)> = chapter
            .verses
            .iter()
            .map(|v| (v.key.as_str(), v.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("1", "A great fish swallowed Jonah."),
                ("2", "Jonah prayed.")
            ]
        );
        let simplified = simplified_verses(BookId::Jonah, &pane, 2, &SourceFrame::Mapped { rows });
        assert_eq!(simplified[0].source.as_deref(), Some("1:17"));
        assert_eq!(simplified[0].key.as_str(), "1");
    }

    #[test]
    fn mapped_chapter_preserves_source_ts_sections_across_chapters_fan_out_and_notices() {
        let rsc = tc_versification::StandardScheme::Rsc.scheme();
        // Real rsc Jonah 2: 2:1 -> source 1:17, 2:2..2:11 -> source 2:1..2:10.
        let jonah_usfm = "\
\\id JON\n\
\\c 1\n\\p\n\\ts\\*\n\\v 15 Threw Jonah.\n\\v 16 The men feared.\n\\v 17 A great fish.\n\
\\c 2\n\\p\n\\ts\\*\n\\v 1 One.\n\\v 2 Two.\n\\v 3 Three.\n\
\\ts\\*\n\\v 4 Four.\n\\v 5 Five.\n\\v 6 Six.\n\
\\ts\\*\n\\v 7 Seven.\n\\v 8 Eight.\n\\v 9 Nine.\n\
\\ts\\*\n\\v 10 Ten.\n";
        let jonah_pane = pane_book(jonah_usfm);
        let jonah_of = |b: BookId| (b == BookId::Jonah).then_some(&jonah_pane);
        let jonah_rows = numbering::rows(
            rsc,
            BookId::Jonah,
            2,
            &[
                (1, 1),
                (2, 2),
                (3, 3),
                (4, 4),
                (5, 5),
                (6, 6),
                (7, 7),
                (8, 8),
                (9, 9),
                (10, 10),
                (11, 11),
            ],
        );
        let jonah_mapped = mapped_chapter(jonah_of, &jonah_rows);
        assert_eq!(
            jonah_mapped.sections,
            vec![1, 2, 5, 8, 11],
            "INV-CROSS-FRAME-SECTIONS: source \\ts\\* sections mapped across source chapters"
        );

        // Source with no \\ts\\* markers still splits at the source chapter boundary.
        let jonah_plain =
            pane_book("\\id JON\n\\c 1\n\\p\n\\v 17 Fish.\n\\c 2\n\\p\n\\v 1 One.\n\\v 2 Two.\n");
        let plain_mapped = mapped_chapter(
            |b| (b == BookId::Jonah).then_some(&jonah_plain),
            &jonah_rows[..3],
        );
        assert_eq!(
            plain_mapped.sections,
            vec![1, 2],
            "INV-CROSS-FRAME-SECTIONS: source chapter boundary splits sections even without \\ts\\*"
        );

        // Real rsc Nehemiah 7 fan-out: 7:67 and 7:68 both map to source 7:67; 7:69 maps to 7:69.
        let neh_pane = pane_book(
            "\\id NEH\n\\c 7\n\\p\n\\ts\\*\n\\v 66 Sixty-six.\n\\v 67 Sixty-seven.\n\\v 69 Sixty-nine.\n",
        );
        let neh_rows = numbering::rows(
            rsc,
            BookId::Nehemiah,
            7,
            &[(66, 66), (67, 67), (68, 68), (69, 69)],
        );
        assert_eq!(
            mapped_chapter(|b| (b == BookId::Nehemiah).then_some(&neh_pane), &neh_rows).sections,
            vec![66],
            "INV-CROSS-FRAME-SECTIONS: fan-out rows in the same source section stay together"
        );

        // Interleaved OtherBook and Unmapped rows break the active section.
        let part = |s: &str| RefPart::parse(s).unwrap();
        let interleaved = vec![
            FrameRow {
                verse: part("2"),
                source: RowSource::Verse {
                    book: BookId::Jonah,
                    chapter: 2,
                    verse: part("1"),
                },
            },
            FrameRow {
                verse: part("3"),
                source: RowSource::OtherBook {
                    to: "DAG 13:1".into(),
                },
            },
            FrameRow {
                verse: part("4"),
                source: RowSource::Verse {
                    book: BookId::Jonah,
                    chapter: 2,
                    verse: part("2"),
                },
            },
            FrameRow {
                verse: part("5"),
                source: RowSource::Unmapped,
            },
            FrameRow {
                verse: part("6"),
                source: RowSource::Verse {
                    book: BookId::Jonah,
                    chapter: 2,
                    verse: part("3"),
                },
            },
        ];
        assert_eq!(
            mapped_chapter(jonah_of, &interleaved).sections,
            vec![2, 4, 6],
            "INV-CROSS-FRAME-SECTIONS: OtherBook and Unmapped rows split the active section"
        );

        // Source-book transition splits sections even when source chapter matches.
        let neh_ch2 = pane_book("\\id NEH\n\\c 2\n\\p\n\\ts\\*\n\\v 1 Neh two one.\n");
        let cross_book = vec![
            FrameRow {
                verse: part("1"),
                source: RowSource::Verse {
                    book: BookId::Jonah,
                    chapter: 2,
                    verse: part("1"),
                },
            },
            FrameRow {
                verse: part("2"),
                source: RowSource::Verse {
                    book: BookId::Nehemiah,
                    chapter: 2,
                    verse: part("1"),
                },
            },
        ];
        assert_eq!(
            mapped_chapter(
                |b| match b {
                    BookId::Jonah => Some(&jonah_pane),
                    BookId::Nehemiah => Some(&neh_ch2),
                    _ => None,
                },
                &cross_book
            )
            .sections,
            vec![1, 2],
            "INV-CROSS-FRAME-SECTIONS: source-book transition splits sections"
        );

        // Real rsc Psalm 3: 3:1 is the superscription, which the sources number nowhere.
        let psa_pane = pane_book("\\id PSA\n\\c 3\n\\p\n\\ts\\*\n\\v 1 One.\n\\v 2 Two.\n");
        let psa_rows = numbering::rows(rsc, BookId::Psalms, 3, &[(1, 1), (2, 2), (3, 3)]);
        assert_eq!(
            psa_rows[0].source,
            RowSource::Unmapped,
            "rsc Psalm 3:1 (the superscription) has no verse in the sources' numbering"
        );
        assert_eq!(
            mapped_chapter(|b| (b == BookId::Psalms).then_some(&psa_pane), &psa_rows).sections,
            vec![2],
            "INV-CROSS-FRAME-SECTIONS: an unmapped row starts no section; the next mapped verse does"
        );
    }

    /// tC4 #121: `lxx` Ezra 11:1 and 13:33 map into Nehemiah (`eng` 1:1 and 4:1).
    /// `mapped_chapter` reads Nehemiah's USFM, never Ezra's.
    #[test]
    fn mapped_chapter_reads_verses_from_the_mapped_book() {
        let ezr = pane_book(
            "\\id EZR\n\\c 11\n\\p\n\\v 1 Wrong Ezra 11:1.\n\\c 13\n\\p\n\\v 33 Wrong Ezra 13:33.\n",
        );
        let neh = pane_book(
            "\\id NEH\n\\c 1\n\\p\n\\v 1 The words of Nehemiah.\n\\c 4\n\\p\n\\v 1 Sanballat heard.\n",
        );
        let lxx = tc_versification::StandardScheme::Lxx.scheme();
        let rows_11 = numbering::rows(lxx, BookId::Ezra, 11, &[(1, 1)]);
        let ch_11 = mapped_chapter(
            |book| match book {
                BookId::Ezra => Some(&ezr),
                BookId::Nehemiah => Some(&neh),
                _ => None,
            },
            &rows_11,
        );
        assert_eq!(ch_11.verses.len(), 1);
        assert_eq!(ch_11.verses[0].key.as_str(), "1");
        assert_eq!(
            ch_11.verses[0].text, "The words of Nehemiah.",
            "INV-CROSS-BOOK-SOURCE-TEXT: Ezra 11:1 reads Nehemiah 1:1"
        );
        let rows_13 = numbering::rows(lxx, BookId::Ezra, 13, &[(33, 33)]);
        let ch_13 = mapped_chapter(
            |book| match book {
                BookId::Ezra => Some(&ezr),
                BookId::Nehemiah => Some(&neh),
                _ => None,
            },
            &rows_13,
        );
        assert_eq!(ch_13.verses.len(), 1);
        assert_eq!(ch_13.verses[0].key.as_str(), "33");
        assert_eq!(
            ch_13.verses[0].text, "Sanballat heard.",
            "INV-CROSS-BOOK-SOURCE-TEXT: Ezra 13:33 reads Nehemiah 4:1"
        );
    }
}
