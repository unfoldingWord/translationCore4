//! Home (APP-DESIGN §4.5, unit B2): the cards, their summaries, their order and the Resume
//! record, and the reads of Home's dialogs.
//!
//! A card's frame (name, language, books, Door43 place) comes from `ProjectStore::peek`, at
//! every read. Its counts (each book's drafted percentage, the stories, the verse conflicts)
//! come from a [`Summary`], computed off the request by one `HomeSummary` job at a time
//! (AD13) from the project's derived files, by the same functions for every backend, and
//! kept in memory under the [`SummaryStamp`] it was read at. A card whose summary is missing
//! or stale shows "—" (tC4 D30) and queues the job; the job's end tells that card to read
//! again (`Event::HomeCard`). A save gives a new stamp, so nothing is invalidated by hand. A
//! failed summary is not retried until the next Home visit (`home/list`), as tC4 reads a
//! card's progress again only at a new mount.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tc_api::event::Event;
use tc_api::home::{
    BookTileView, Card, Door43Card, HomeCard, HomeView, LanguageSuggestion, Languages,
    LanguagesView, LastEditView, List, ProjectKind, RepoPlace, ResumePlace, StartNotice,
    StoriesView, StoryTileView, UnusableCard, UnusableReason, Versifications, VersificationsView,
};
use tc_api::ids::{ProjectRef, StoryNo, WallMs};
use tc_api::jobs::{JobKind, JobOutcome, Phase};
use tc_api::shown::{Direction, Known};
use tc_api::{ApiError, Refusal};
use tc_core::BookId;
use tc_door43::ServerUrl;

use crate::app::{App, lock};
use crate::backend::{
    ProjectEntry, ProjectPeek, ProjectStore, StoreError, SummaryFiles, SummaryStamp, SummaryWatch,
};
use crate::counters::AppCounters;
use crate::dispatch::Handle;
use crate::drafted::BookDraft;
use crate::jobs::{CancelToken, JobEnd, JobRegistry, JobSpec};
use crate::language_search::{
    LanguageIndex, MAX_QUERY, Offer, SUGGESTION_LIMIT, language_name, offered_code,
};
use crate::prefs::{EditUnit, LastEdit};

// ---------------------------------------------------------------------------------------
// The summary
// ---------------------------------------------------------------------------------------

/// What a card's counts are made of. Serializable: C1a keeps it across launches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The asked books, in order; `None` for a book whose text could not be read.
    pub books: Vec<(BookId, Option<BookDraft>)>,
    pub stories: Option<StoriesSummary>,
    /// Verse conflicts by book; `None` when `conflicts.json` could not be read.
    pub verse_conflicts: Option<BTreeMap<BookId, u32>>,
    /// Frame conflicts, a story project's counterpart (J18, #761); `None` when
    /// `conflicts.json` could not be read, or by a summary kept from before they were counted.
    #[serde(default)]
    pub frame_conflicts: Option<u32>,
    /// Checked percentage per book (`tW` + `tN`), `None` when not computed yet (e.g. a kept
    /// summary from before #139, which triggers a recompute for Bible projects).
    #[serde(default)]
    pub checked: Option<BTreeMap<BookId, Option<u8>>>,
}

impl Summary {
    /// Whether this summary holds every count a card of `kind` shows. A Bible summary kept from
    /// before #139 lacks `checked`, and a story's summary kept from before frame conflicts were
    /// counted (#761) lacks `frame_conflicts`, so each is counted again.
    pub fn holds_counts_of(&self, kind: tc_journal::fold::ProjectKind) -> bool {
        match kind {
            tc_journal::fold::ProjectKind::Bible => self.checked.is_some(),
            tc_journal::fold::ProjectKind::Stories => {
                self.verse_conflicts.is_none() || self.frame_conflicts.is_some()
            }
        }
    }
}

/// A story project's progress (`obsStoryProgress`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoriesSummary {
    /// `None` when a story could not be read, or the stories could not be listed.
    pub percent: Option<u8>,
    pub stories: Vec<StorySummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorySummary {
    pub number: u8,
    /// The drafted title, else the gateway's, else empty. Kept, so a persisted summary
    /// spares a later launch every resource read.
    pub title: String,
    pub percent: Option<u8>,
}

/// Verse conflicts by book (tC4 #679; `ConflictKind::is_verse`) and frame conflicts, from
/// `conflicts.json`.
fn text_conflicts(bytes: &[u8]) -> Option<(BTreeMap<BookId, u32>, u32)> {
    use tc_journal::fold::{ConflictKind, kind_name};
    #[derive(Deserialize)]
    struct File {
        conflicts: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        key: Value,
        kind: String,
    }
    let file: File = serde_json::from_slice(bytes).ok()?;
    let mut counts = BTreeMap::new();
    let mut frames = 0u32;
    for entry in file.conflicts {
        if entry.kind == kind_name(&ConflictKind::Frame) {
            frames = frames.saturating_add(1);
            continue;
        }
        if !ConflictKind::VERSE
            .iter()
            .any(|kind| kind_name(kind) == entry.kind)
        {
            continue;
        }
        let key = serde_json::to_vec(&entry.key).ok()?;
        let key = tc_journal::json::parse(&key).ok()?;
        let book = tc_journal::canon::decode_key(&key).ok()?.book()?;
        *counts.entry(book).or_insert(0) += 1;
    }
    Some((counts, frames))
}

/// Resources and scopes needed to compute per-book check percentages for a Bible summary.
pub struct CheckContext<'a> {
    pub store: &'a tc_resources::ResourceStore,
    pub installed: &'a [tc_check::fix::Installed],
    pub book_scopes: &'a BTreeMap<BookId, Vec<tc_burrito::ScopeRange>>,
    pub cancel: &'a CancelToken,
}

fn book_verse_content(
    parts: &tc_usfm::codec::BookParts,
    target: &tc_check::CheckTarget,
) -> Option<String> {
    use tc_usfm::codec::VersePart;
    let tc_check::CheckTarget::Verse { chapter, verse, .. } = target else {
        return None;
    };
    let ch = chapter.number()?;
    let ch_parts = parts.chapters.get(&ch)?;
    let vt = match verse.number() {
        Some(v) => match ch_parts.verses.get(&v)? {
            VersePart::Text(vt) => vt,
            VersePart::Covered { by } => match ch_parts.verses.get(by)? {
                VersePart::Text(vt) => vt,
                VersePart::Covered { .. } => return None,
            },
        },
        None => {
            let (first, last) = verse.span()?;
            let VersePart::Text(vt) = ch_parts.verses.get(&first)? else {
                return None;
            };
            if vt.last != last || tc_usfm::codec::label(first, vt.last) != verse.as_str() {
                return None;
            }
            vt
        }
    };
    crate::drafted::words_drafted(&vt.words).then(|| format!("{}{}", vt.words, vt.layout))
}

fn tw_articles_pin(
    pins: Option<&tc_resources::ProjectPins>,
    rung: tc_check::Rung,
) -> Option<tc_journal::record::ResourceRef> {
    let pins = pins?;
    let r = match rung {
        tc_check::Rung::Primary => tc_resources::Rung::Primary,
        tc_check::Rung::Fallback => tc_resources::Rung::Fallback,
    };
    pins.set(r)
        .and_then(|set| set.pin(tc_resources::SetSlot::TranslationWords))
        .or_else(|| {
            tc_resources::Rung::LADDER
                .into_iter()
                .find_map(|r| pins.set(r)?.pin(tc_resources::SetSlot::TranslationWords))
        })
        .map(tc_resources::ResourcePin::resource)
}

/// Per-book check percentages, or `None` when a file or resource could not be read: a read
/// that failed is not an answer to keep, so the next Home visit derives them again. Files
/// that are absent or do not parse are a settled `None` per book.
fn compute_book_checked(
    files: &SummaryFiles,
    parsed_books: &[(BookId, Option<tc_usfm::codec::BookParts>)],
    ctx: &CheckContext<'_>,
) -> Option<BTreeMap<BookId, Option<u8>>> {
    use crate::plans::{ListSource, PlanSources, TOOLS, UnitSpec};
    use tc_check::fix::{Machine, PreflightState, preflight};
    use tc_check::{CheckTarget, Collection, Ladder};
    use tc_journal::decision::{TargetText, assess};
    use tc_journal::fold::{ProjectedDecision, decode_decisions};
    use tc_journal::record::{CheckValue, Record, VersificationValue};

    let mut out: BTreeMap<BookId, Option<u8>> =
        parsed_books.iter().map(|(b, _)| (*b, None)).collect();
    if parsed_books.is_empty() {
        return Some(out);
    }
    let pins: Option<tc_resources::ProjectPins> = match &files.resources {
        None => None,
        Some(Ok(bytes)) => {
            let Ok(json) = serde_json::from_slice::<Value>(bytes) else {
                return Some(out);
            };
            let Ok(pins) = tc_resources::ProjectPins::from_resources_json(&json) else {
                return Some(out);
            };
            Some(pins)
        }
        Some(Err(_)) => return None,
    };
    let numbering = match &files.versification {
        Ok(Some(bytes)) => {
            let Ok(text) = String::from_utf8(bytes.clone()) else {
                return Some(out);
            };
            crate::numbering::Numbering::of(Some(&VersificationValue {
                name: None,
                bytes: text,
            }))
        }
        Ok(None) => return Some(out),
        Err(_) => return None,
    };
    let Some(project_frame) = numbering.project_scheme() else {
        return Some(out);
    };
    let sources = crate::upgrades::StoreSources::new(ctx.store);
    let machine = Machine {
        installed: ctx.installed,
        online: true,
    };

    for (book, parts) in parsed_books {
        if ctx.cancel.is_cancelled() {
            break;
        }
        let Some(parts) = parts.as_ref() else {
            continue;
        };
        let scope = ctx.book_scopes.get(book).map(Vec::as_slice).unwrap_or(&[]);
        let spec = UnitSpec {
            frame: project_frame,
            scope,
        };
        let mut decided_sum: u64 = 0;
        let mut total_sum: u64 = 0;
        let mut counted_tools = 0usize;
        let mut unknown = false;

        for tool in TOOLS {
            let pre = preflight(
                pins.as_ref().map(|p| p as &dyn Ladder),
                tool,
                Collection::Book(*book),
                &machine,
            );
            match (&pre.state, &pre.resolution) {
                (PreflightState::NotCovered, _) => continue,
                (PreflightState::Ready, Some(res)) => {
                    let articles = if tool == tc_journal::ToolId::TranslationWords {
                        tw_articles_pin(pins.as_ref(), res.rung)
                    } else {
                        None
                    };
                    let list_source = ListSource {
                        list: res.pin.resource.clone(),
                        articles,
                    };
                    let Ok(list) = sources.list(tool, Collection::Book(*book), &list_source, &spec)
                    else {
                        return None;
                    };
                    let records = match files.check_decisions.get(&(*book, tool)) {
                        Some(Err(_)) => return None,
                        Some(Ok(Some(bytes))) => match decode_decisions(tool, Some(*book), bytes) {
                            Ok(records) => records,
                            Err(_) => {
                                unknown = true;
                                break;
                            }
                        },
                        Some(Ok(None)) | None => Vec::new(),
                    };
                    let mut target_map: HashMap<CheckTarget, usize> = HashMap::new();
                    for item in &list.items {
                        let next = target_map.len();
                        target_map.entry(item.key.target.clone()).or_insert(next);
                    }
                    let cells: Vec<OnceCell<Option<Arc<TargetText>>>> =
                        (0..target_map.len()).map(|_| OnceCell::new()).collect();
                    let text_of = |target: &CheckTarget| {
                        let i = *target_map.get(target)?;
                        cells
                            .get(i)?
                            .get_or_init(|| {
                                book_verse_content(parts, target)
                                    .map(|c| Arc::new(TargetText::new(c)))
                            })
                            .as_deref()
                    };
                    let mut projected: Vec<ProjectedDecision> = records
                        .into_iter()
                        .filter_map(|record| match record {
                            Record::Check {
                                key,
                                value: CheckValue::Decision(decision),
                            } => {
                                let text = text_of(&key.target);
                                let assessment = assess(&decision, Some(&res.pin.resource), text);
                                Some(ProjectedDecision {
                                    key,
                                    assessment,
                                    detached: false,
                                    record: decision,
                                })
                            }
                            _ => None,
                        })
                        .collect();
                    projected.sort_by(|a, b| a.key.cmp(&b.key));
                    let session = tc_check::session::open(
                        list.items,
                        &projected,
                        Some(&res.pin.resource),
                        text_of,
                    );
                    let progress = session.progress();
                    decided_sum += progress.decided as u64;
                    total_sum += progress.total as u64;
                    counted_tools += 1;
                }
                _ => {
                    unknown = true;
                    break;
                }
            }
        }
        let pct = if unknown || counted_tools == 0 {
            None
        } else if total_sum == 0 {
            Some(0)
        } else {
            let raw = (decided_sum as f64) / (total_sum as f64) * 100.0;
            Some(crate::js::round(raw).clamp(0.0, 100.0) as u8)
        };
        out.insert(*book, pct);
    }
    Some(out)
}

/// A summary of `files`. `gateway_title` gives the gateway's title of a story with no
/// drafted title (tC4 #328).
pub fn summary_of(
    files: &SummaryFiles,
    gateway_title: impl FnMut(u8) -> Option<String>,
) -> Summary {
    summary_of_with_checks(files, gateway_title, None)
}

/// A summary of `files`, also computing per-book check percentages when `check_ctx` is given.
pub fn summary_of_with_checks(
    files: &SummaryFiles,
    gateway_title: impl FnMut(u8) -> Option<String>,
    check_ctx: Option<&CheckContext<'_>>,
) -> Summary {
    let parsed_books: Vec<(BookId, Option<tc_usfm::codec::BookParts>)> = files
        .books
        .iter()
        .map(|(book, usfm)| {
            let parts = usfm
                .as_ref()
                .ok()
                .and_then(|usfm| tc_usfm::codec::decompose(usfm).ok());
            (*book, parts)
        })
        .collect();
    let books = parsed_books
        .iter()
        .map(|(book, parts)| (*book, parts.as_ref().map(crate::drafted::book_draft)))
        .collect();
    let checked = check_ctx
        .filter(|_| files.stories.is_none())
        .and_then(|ctx| compute_book_checked(files, &parsed_books, ctx));
    let stories = files.stories.as_ref().map(|listing| match listing {
        Err(_) => StoriesSummary {
            percent: None,
            stories: Vec::new(),
        },
        Ok(stories) => {
            let parsed: Vec<(u8, Option<_>)> = stories
                .iter()
                .map(|(n, text)| {
                    let story = text
                        .as_ref()
                        .ok()
                        .and_then(|text| tc_obs::story::parse_story(text).ok());
                    (*n, story)
                })
                .collect();
            let progress = tc_obs::progress::obs_progress(
                parsed.iter().map(|(n, story)| (*n, story.as_ref())),
                gateway_title,
            );
            StoriesSummary {
                percent: progress.percent,
                stories: progress
                    .stories
                    .into_iter()
                    .map(|tile| StorySummary {
                        number: tile.number,
                        title: tile.title,
                        percent: tile.percent,
                    })
                    .collect(),
            }
        }
    });
    let (verse_conflicts, frame_conflicts) = match &files.conflicts {
        Ok(None) => (Some(BTreeMap::new()), Some(0)),
        Ok(Some(bytes)) => text_conflicts(bytes).unzip(),
        Err(_) => (None, None),
    };
    Summary {
        books,
        stories,
        verse_conflicts,
        frame_conflicts,
        checked,
    }
}

// ---------------------------------------------------------------------------------------
// The card
// ---------------------------------------------------------------------------------------

/// What a card's frame shows, read from `metadata.json` as tC4's platform summary reads it
/// (the mock's `summaryOf`, `toProjectSummary`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFacts {
    pub name: String,
    /// `None` when `metadata.json` could not be read.
    pub tag: Option<String>,
    pub dir: Direction,
    /// `meta.dateCreated` in milliseconds; 0 when it is missing or does not parse
    /// (`Date.parse(generated_date) || 0`).
    pub created: i64,
    /// A Bible's books in canonical order; empty for a story project; `None` when
    /// `metadata.json` could not be read.
    pub books: Option<Vec<BookId>>,
    /// Per-book scope ranges from `type.flavorType.currentScope`.
    pub book_scopes: BTreeMap<BookId, Vec<tc_burrito::ScopeRange>>,
}

/// The facts of a card from its `metadata.json`. A file that cannot be read still gives a
/// card, named after its folder: the project opens, and its open writes the file again.
pub fn card_facts(
    metadata: &Result<Value, String>,
    text_direction: Option<&str>,
    folder: &ProjectRef,
    kind: ProjectKind,
) -> CardFacts {
    let Ok(meta) = metadata else {
        return CardFacts {
            name: folder.to_string(),
            tag: None,
            dir: Direction::Ltr,
            created: 0,
            books: None,
            book_scopes: BTreeMap::new(),
        };
    };
    let locale = meta
        .pointer("/meta/defaultLocale")
        .and_then(Value::as_str)
        .unwrap_or("en");
    let names = meta.pointer("/identification/name");
    let name = names
        .and_then(|names| names.get(locale))
        .or_else(|| names.and_then(Value::as_object)?.values().next())
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map_or_else(|| folder.to_string(), str::to_owned);
    let language = meta.pointer("/languages/0");
    let tag = language
        .and_then(|l| l.get("tag"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let dir = crate::direction::project_direction(
        crate::direction::script_direction(meta),
        text_direction,
    );
    let created = meta
        .pointer("/meta/dateCreated")
        .and_then(Value::as_str)
        .and_then(crate::js::parse_utc_millis)
        .unwrap_or(0);
    let (books, book_scopes) = match kind {
        ProjectKind::Stories => (Vec::new(), BTreeMap::new()),
        ProjectKind::Bible => {
            let scope = meta.pointer("/type/flavorType/currentScope");
            let mut books: Vec<BookId> = Vec::new();
            let mut book_scopes = BTreeMap::new();
            if let Some(entries) = scope.and_then(Value::as_object) {
                for (code, ranges) in entries {
                    let Ok(book) = code.parse::<BookId>() else {
                        continue;
                    };
                    books.push(book);
                    if let Some(arr) = ranges.as_array() {
                        let parsed: Vec<tc_burrito::ScopeRange> = arr
                            .iter()
                            .filter_map(|v| v.as_str()?.parse().ok())
                            .collect();
                        if !parsed.is_empty() {
                            book_scopes.insert(book, parsed);
                        }
                    }
                }
            }
            books.sort();
            books.dedup();
            (books, book_scopes)
        }
    };
    CardFacts {
        name,
        tag: Some(tag),
        dir,
        created,
        books: Some(books),
        book_scopes,
    }
}

/// Where a shared project is, for its card. The server is named only when the app talks
/// to a server other than production and the repository is on it (tC4 #506).
fn door43_card(peek: &ProjectPeek, door43: &ServerUrl) -> Door43Card {
    let Some(remote) = &peek.remote else {
        return Door43Card::Local;
    };
    let ours = door43.as_url().host_str().map(str::to_owned);
    let production = ServerUrl::production()
        .as_url()
        .host_str()
        .map(str::to_owned);
    let server = (ours != production && ours.as_deref() == Some(remote.host.as_str()))
        .then(|| remote.host.clone());
    Door43Card::Shared {
        place: RepoPlace {
            owner: remote.owner.clone(),
            name: remote.repo.clone(),
            server,
        },
    }
}

fn known<T>(value: Option<T>) -> Known<T> {
    value.map_or(Known::Unknown, Known::Known)
}

/// A card from its facts and, when it is known, its summary.
pub fn card(
    entry: &ProjectEntry,
    facts: &CardFacts,
    peek: &ProjectPeek,
    summary: Option<&Summary>,
    door43: &ServerUrl,
) -> HomeCard {
    let kind = api_kind(entry.kind);
    let drafted_of = |book: BookId| -> Option<u8> {
        summary?
            .books
            .iter()
            .find(|(b, _)| *b == book)
            .and_then(|(_, draft)| draft.map(BookDraft::percent))
    };
    let checked_of =
        |book: BookId| -> Option<u8> { summary?.checked.as_ref()?.get(&book).copied().flatten() };
    let conflicts = summary.and_then(|s| s.verse_conflicts.as_ref());
    let books = facts.books.as_ref().map(|books| {
        books
            .iter()
            .map(|book| BookTileView {
                book: *book,
                drafted: known(drafted_of(*book)),
                checked: known(checked_of(*book)),
                conflicts: conflicts.and_then(|c| c.get(book)).copied().unwrap_or(0),
            })
            .collect()
    });
    let stories = (kind == ProjectKind::Stories).then(|| {
        let stories = summary.and_then(|s| s.stories.as_ref());
        StoriesView {
            drafted: known(stories.and_then(|s| s.percent)),
            stories: stories
                .map(|s| {
                    s.stories
                        .iter()
                        .filter_map(|story| {
                            Some(StoryTileView {
                                story: StoryNo::new(story.number)?,
                                title: story.title.clone(),
                                drafted: known(story.percent),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            // B7 and C3 record the stories a person edits; until then none is recent.
            recent: Vec::new(),
        }
    });
    HomeCard {
        project: entry.folder.clone(),
        name: facts.name.clone(),
        tag: known(facts.tag.clone()),
        dir: facts.dir,
        kind,
        door43: door43_card(peek, door43),
        books: known(books),
        stories,
        // tC4 draws no conflict chip on a story project (`performLoadConflicts`); the rebuild
        // counts its frame conflicts (J18, #761; DIFFERENCES.md).
        conflicts: match kind {
            ProjectKind::Bible => known(conflicts.map(|c| c.values().sum())),
            ProjectKind::Stories => known(summary.and_then(|s| s.frame_conflicts)),
        },
    }
}

pub(crate) fn api_kind(kind: tc_journal::fold::ProjectKind) -> ProjectKind {
    match kind {
        tc_journal::fold::ProjectKind::Bible => ProjectKind::Bible,
        tc_journal::fold::ProjectKind::Stories => ProjectKind::Stories,
    }
}

/// Newest first by the later of the project's last use and `meta.dateCreated`, either
/// missing as 0 (`refreshProjects`, `tC4:src/state.jsx:3925-3929`); ties by folder name.
pub fn order(cards: &mut [(HomeCard, i64)], last_used: impl Fn(&ProjectRef) -> Option<WallMs>) {
    cards.sort_by(|(a, a_created), (b, b_created)| {
        let at = |card: &HomeCard, created: i64| {
            last_used(&card.project).map_or(0, |at| at.0).max(created)
        };
        at(b, *b_created)
            .cmp(&at(a, *a_created))
            .then_with(|| a.project.cmp(&b.project))
    });
}

/// The Resume card, only while its project is on Home and holds its place
/// (`resumeRecordHolds`): a book of a Bible project, or a story of a story project.
pub fn resume(edit: Option<LastEdit>, cards: &[HomeCard]) -> Option<LastEditView> {
    let edit = edit?;
    let card = cards.iter().find(|card| card.project == edit.project)?;
    let place = match edit.unit {
        EditUnit::Book {
            book,
            chapter,
            verse,
        } => {
            let Known::Known(books) = &card.books else {
                return None;
            };
            if card.kind != ProjectKind::Bible || !books.iter().any(|b| b.book == book) {
                return None;
            }
            ResumePlace::Book {
                book,
                chapter,
                verse,
            }
        }
        EditUnit::Story { story, frame } => {
            if card.kind != ProjectKind::Stories {
                return None;
            }
            ResumePlace::Story { story, frame }
        }
    };
    Some(LastEditView {
        project: edit.project,
        place,
        mode: edit.mode,
        tool: edit.tool,
        snippet: edit.snippet,
    })
}

// ---------------------------------------------------------------------------------------
// The cache and its job
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Kept {
    Ready(Arc<Summary>),
    Failed,
}

struct Queued {
    folder: ProjectRef,
    /// The project's id, which the kept summary names.
    project: tc_journal::ProjectId,
    books: Vec<BookId>,
    book_scopes: BTreeMap<BookId, Vec<tc_burrito::ScopeRange>>,
    /// The stamp read before the summary's files: a save meanwhile gives a newer one, so
    /// the next card sees this summary stale.
    stamp: SummaryStamp,
}

#[derive(Default)]
struct CacheState {
    /// By folder: the project and the stamp each summary was computed of.
    kept: HashMap<ProjectRef, (tc_journal::ProjectId, SummaryStamp, Kept)>,
    /// The projects of the last listing, so a card's own read needs no listing of its own.
    listed: HashMap<ProjectRef, ProjectEntry>,
    queue: VecDeque<Queued>,
    running: Option<(ProjectRef, CancelToken)>,
    /// Raised by a reset: a job of an earlier generation stores nothing.
    generation: u64,
    /// Cached SHA-256 over installed DCS resource pins (receipts only, cleared on install).
    resources_stamp: Option<[u8; 32]>,
    /// Raised by each clearing of `resources_stamp`: a fingerprint listed across one is not
    /// kept, so an install meanwhile is not covered by the digest from before it.
    resources_epoch: u64,
}

/// The summaries of this launch, over those app data keeps across launches (§4.4, C1a's D7).
/// One job at a time.
#[derive(Default)]
pub(crate) struct SummaryCache {
    state: Mutex<CacheState>,
}

/// What the cache holds for a folder at a stamp.
#[derive(Debug, Clone)]
pub(crate) enum Lookup {
    Ready(Arc<Summary>),
    Failed,
    Missing,
}

/// What a summary job needs, cloned out of the app.
#[derive(Clone)]
struct JobDeps {
    app: App,
    store: Arc<dyn ProjectStore>,
    counters: Arc<AppCounters>,
    jobs: JobRegistry,
}

impl SummaryCache {
    /// What is kept for `entry`'s folder, when it was computed of `entry`'s project at `stamp`.
    pub(crate) fn get(&self, entry: &ProjectEntry, stamp: SummaryStamp) -> Lookup {
        match lock(&self.state).kept.get(&entry.folder) {
            Some((project, kept, summary)) if *project == entry.id && *kept == stamp => {
                match summary {
                    Kept::Ready(summary) => Lookup::Ready(summary.clone()),
                    Kept::Failed => Lookup::Failed,
                }
            }
            _ => Lookup::Missing,
        }
    }

    /// The last summary of `folder` this launch computed or read, whatever its stamp: the
    /// book rail shows it for the books that are not open, as tC4's rail shows the progress
    /// Home loaded (`progressByProject`).
    pub(crate) fn last_known(&self, folder: &ProjectRef) -> Option<Arc<Summary>> {
        match lock(&self.state).kept.get(folder) {
            Some((_, _, Kept::Ready(summary))) => Some(summary.clone()),
            _ => None,
        }
    }

    /// Keeps `summary` as this launch's for `entry`'s folder at `stamp`.
    fn keep(&self, entry: &ProjectEntry, stamp: SummaryStamp, summary: Arc<Summary>) {
        lock(&self.state).kept.insert(
            entry.folder.clone(),
            (entry.id, stamp, Kept::Ready(summary)),
        );
    }

    /// The projects of the last listing.
    fn remember_listing(&self, entries: &[ProjectEntry]) {
        lock(&self.state).listed = entries
            .iter()
            .map(|entry| (entry.folder.clone(), entry.clone()))
            .collect();
    }

    pub(crate) fn listed(&self, folder: &ProjectRef) -> Option<ProjectEntry> {
        lock(&self.state).listed.get(folder).cloned()
    }

    /// Queues one summary of `entry`'s folder unless one is queued or running.
    fn ensure(
        &self,
        deps: &JobDeps,
        entry: &ProjectEntry,
        books: Vec<BookId>,
        book_scopes: BTreeMap<BookId, Vec<tc_burrito::ScopeRange>>,
        stamp: SummaryStamp,
    ) {
        let mut state = lock(&self.state);
        let folder = &entry.folder;
        let busy = state.running.as_ref().is_some_and(|(f, _)| f == folder)
            || state.queue.iter().any(|q| q.folder == *folder);
        if busy {
            return;
        }
        state.queue.push_back(Queued {
            folder: folder.clone(),
            project: entry.id,
            books,
            book_scopes,
            stamp,
        });
        Self::start_next(&mut state, deps);
    }

    /// A new Home visit tries a failed summary again, and a Bible summary whose check
    /// percentages could not be read.
    pub(crate) fn forget_failures(&self) {
        lock(&self.state).kept.retain(|_, (_, _, kept)| match kept {
            Kept::Ready(summary) => summary.stories.is_some() || summary.checked.is_some(),
            Kept::Failed => false,
        });
    }

    /// Stops the running summary: opening a project cancels it (AD13; B3 calls it through
    /// [`App::cancel_home_summary`]). The card stays "—" until the next Home visit.
    fn cancel_running(&self) {
        if let Some((_, cancel)) = &lock(&self.state).running {
            cancel.cancel();
        }
    }

    /// `test/reset`: the running job stops and every summary and failure is forgotten.
    #[cfg(feature = "test-hooks")]
    pub(crate) fn reset(&self) {
        let mut state = lock(&self.state);
        if let Some((_, cancel)) = state.running.take() {
            cancel.cancel();
        }
        state.queue.clear();
        state.kept.clear();
        state.resources_stamp = None;
        state.resources_epoch += 1;
        state.generation += 1;
    }

    fn start_next(state: &mut CacheState, deps: &JobDeps) {
        if state.running.is_some() {
            return;
        }
        let Some(next) = state.queue.pop_front() else {
            return;
        };
        let generation = state.generation;
        let cancel = CancelToken::default();
        state.running = Some((next.folder.clone(), cancel.clone()));
        let job_deps = deps.clone();
        let spec = JobSpec::new(JobKind::HomeSummary, Phase::Summary).project(next.folder.clone());
        deps.jobs.start_blocking(spec, move |ctx| {
            let watch = SummaryWatch {
                cancel: cancel.clone(),
                counters: job_deps.counters.clone(),
            };
            // The job's own cancel (`jobs/cancel`) stops it as the cache's does.
            let job_cancel = ctx.cancel.clone();
            let outcome = job_deps
                .store
                .summary_files(&next.folder, &next.books, &watch)
                .ok()
                .filter(|_| !cancel.is_cancelled() && !job_cancel.is_cancelled())
                .map(|files| {
                    let mut titles = GatewayTitles::new(&job_deps.app, &files);
                    // A store that cannot be listed is never read as "nothing installed": the
                    // summary leaves `checked` out, and the next Home visit derives it again.
                    let installed =
                        crate::check::installed_for_preflight(&job_deps.app.inner.resources).ok();
                    let ctx = installed.as_deref().map(|installed| CheckContext {
                        store: &job_deps.app.inner.resources,
                        installed,
                        book_scopes: &next.book_scopes,
                        cancel: &cancel,
                    });
                    summary_of_with_checks(&files, |n| titles.title(n), ctx.as_ref())
                })
                .filter(|_| !cancel.is_cancelled() && !job_cancel.is_cancelled());
            job_deps
                .counters
                .add(crate::counters::AppCounter::SummariesComputed, 1);
            job_deps.app.summary_done(generation, &next, outcome);
            if cancel.is_cancelled() || job_cancel.is_cancelled() {
                Err(JobEnd::Cancelled)
            } else {
                Ok(JobOutcome::Finished)
            }
        });
    }
}

/// The gateway's story titles of a story project (tC4 #328): from the project's `obs` pin,
/// when the pinned story resource is on this computer. Read once per summary, lazily.
struct GatewayTitles<'a> {
    app: &'a App,
    resources: Option<&'a Vec<u8>>,
    installed: Option<Option<tc_resources::Installed>>,
}

impl<'a> GatewayTitles<'a> {
    fn new(app: &'a App, files: &'a SummaryFiles) -> Self {
        Self {
            app,
            resources: files.resources.as_ref().and_then(|r| r.as_ref().ok()),
            installed: None,
        }
    }

    fn resolve(&self) -> Option<tc_resources::Installed> {
        let json: Value = serde_json::from_slice(self.resources?).ok()?;
        let pins = tc_resources::ProjectPins::from_resources_json(&json).ok()?;
        let store = &self.app.inner.resources;
        let resolution = tc_resources::resolve::resolve_slot(
            &pins,
            tc_resources::SetSlot::Obs,
            tc_resources::Collection::Stories,
            store,
        )?
        .usable()?;
        store.dcs(&resolution.pin).ok()?
    }

    fn title(&mut self, story: u8) -> Option<String> {
        if self.installed.is_none() {
            self.installed = Some(self.resolve());
        }
        let installed = self.installed.as_ref()?.as_ref()?;
        let wanted = format!("content/{story:02}.md");
        let path = installed
            .files()
            .find(|path| path.strip_prefix("ingredients/").unwrap_or(path) == wanted)?
            .to_owned();
        let text = installed.read_text(&path).ok()?;
        let title = tc_obs::story::parse_story(&text).ok()?.title;
        (!title.is_empty()).then_some(title)
    }
}

impl App {
    /// Stops the running Home summary: opening a project cancels it (AD13).
    pub fn cancel_home_summary(&self) {
        self.inner.home.cancel_running();
    }

    /// Clears the cached fingerprint of installed checking resources so the next Home visit
    /// recomputes check percentages when new resources are installed.
    pub fn invalidate_home_resources(&self) {
        let mut state = lock(&self.inner.home.state);
        state.resources_stamp = None;
        state.resources_epoch += 1;
    }

    fn resources_fingerprint(&self) -> [u8; 32] {
        let epoch = {
            let state = lock(&self.inner.home.state);
            if let Some(cached) = state.resources_stamp {
                return cached;
            }
            state.resources_epoch
        };
        // A listing that fails gives this visit a digest of no pins, never a kept one: the
        // next visit lists again.
        let listed = self.inner.resources.installed_dcs_pins();
        let keep = listed.is_ok();
        let mut items: Vec<(String, String)> = listed
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.repo.to_string(), p.sha.to_hex()))
            .collect();
        items.sort();
        let mut context = ring::digest::Context::new(&ring::digest::SHA256);
        context.update(b"tc4-home-resources\0");
        for (repo, sha) in &items {
            context.update(repo.as_bytes());
            context.update(b"\0");
            context.update(sha.as_bytes());
            context.update(b"\0");
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(context.finish().as_ref());
        let mut state = lock(&self.inner.home.state);
        if keep && state.resources_epoch == epoch {
            state.resources_stamp = Some(out);
        }
        out
    }

    fn job_deps(&self) -> JobDeps {
        JobDeps {
            app: self.clone(),
            store: self.inner.sessions.store().clone(),
            counters: self.inner.counters.clone(),
            jobs: self.inner.jobs.clone(),
        }
    }

    /// A summary job ended: its summary is kept (or its failure, until the next Home visit),
    /// its card is told to read again, and the next queued job starts.
    fn summary_done(&self, generation: u64, job: &Queued, summary: Option<Summary>) {
        let cache = &self.inner.home;
        let mut state = lock(&cache.state);
        if state.generation != generation {
            return;
        }
        state.running = None;
        let summary = summary.map(Arc::new);
        let kept = summary.clone().map_or(Kept::Failed, Kept::Ready);
        state
            .kept
            .insert(job.folder.clone(), (job.project, job.stamp, kept));
        SummaryCache::start_next(&mut state, &self.job_deps());
        drop(state);
        if let Some(summary) = summary {
            // App data keeps it for the next launch (C1a's D7).
            if let Ok(value) = serde_json::to_value(&*summary) {
                self.inner.prefs.record_summary(
                    job.folder.clone(),
                    crate::prefs::StoredSummary {
                        project: job.project,
                        stamp: job.stamp,
                        summary: value,
                    },
                );
            }
            self.inner.bus.publish(Event::HomeCard {
                project: job.folder.clone(),
            });
        }
    }

    /// The summary app data keeps for `entry`'s folder, when it was computed of `entry`'s
    /// project at `stamp` and reads as a summary: what a launch shows with no job (C1a's D7).
    /// A kept summary that does not read is no summary.
    fn kept_summary(&self, entry: &ProjectEntry, stamp: SummaryStamp) -> Option<Arc<Summary>> {
        let stored = self.inner.prefs.summary(&entry.folder)?;
        if stored.project != entry.id || stored.stamp != stamp {
            return None;
        }
        let summary: Summary = serde_json::from_value(stored.summary).ok()?;
        if !summary.holds_counts_of(entry.kind) {
            return None;
        }
        let summary = Arc::new(summary);
        self.inner.home.keep(entry, stamp, summary.clone());
        Some(summary)
    }

    /// One card: its frame now, its counts from the kept summary, and a summary queued when
    /// there is none for this stamp.
    fn home_card(&self, entry: &ProjectEntry, peek: &ProjectPeek) -> (HomeCard, i64) {
        let kind = api_kind(entry.kind);
        let facts = card_facts(
            &peek.metadata,
            peek.text_direction.as_deref(),
            &entry.folder,
            kind,
        );
        // With no stamp no summary can be said to be the folder's, and none could be kept.
        // `session/close` answers before its leave writes the derived files, so a summary
        // read meanwhile would show the progress from before the last edits as known; the
        // leave's end sends `Event::HomeCard`, and `home/card` reads after it.
        let leaving = self.inner.sessions.leaving().contains(&entry.folder);
        let resources_fp = self.resources_fingerprint();
        let summary = peek
            .stamp
            .filter(|_| !leaving)
            .map(|stamp| stamp.with_resources(resources_fp))
            .and_then(|stamp| match self.inner.home.get(entry, stamp) {
                Lookup::Ready(summary) => Some(summary),
                Lookup::Failed => None,
                Lookup::Missing => {
                    let kept = self.kept_summary(entry, stamp);
                    if kept.is_none() {
                        self.inner.home.ensure(
                            &self.job_deps(),
                            entry,
                            facts.books.clone().unwrap_or_default(),
                            facts.book_scopes.clone(),
                            stamp,
                        );
                    }
                    kept
                }
            });
        let card = card(
            entry,
            &facts,
            peek,
            summary.as_deref(),
            &self.inner.config.door43,
        );
        (card, facts.created)
    }

    /// Runs `f` with the store on the blocking pool: the store's reads read files.
    pub(crate) async fn with_store<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn ProjectStore) -> T + Send + 'static,
    ) -> Result<T, ApiError> {
        let store = self.inner.sessions.store().clone();
        tokio::task::spawn_blocking(move || f(store.as_ref()))
            .await
            .map_err(|e| {
                self.internal(
                    "Home's read of the projects folder stopped",
                    crate::reports::facts(serde_json::json!({"reason": e.to_string()})),
                )
            })
    }
}

impl Handle<List> for App {
    async fn handle(&self, _req: List) -> Result<HomeView, ApiError> {
        self.inner.home.forget_failures();
        let read = self
            .with_store(|store| {
                let listing = store.list()?;
                let peeks: Vec<_> = listing
                    .projects
                    .iter()
                    .map(|entry| (entry.clone(), store.peek(&entry.folder)))
                    .collect();
                let removed_open = store.removed_an_open_at_start();
                Ok::<_, StoreError>((peeks, listing.unusable, listing.others, removed_open))
            })
            .await?;
        let (peeks, unusable, others, removed_open) = read.map_err(|e| {
            self.internal(
                "the projects folder could not be listed",
                crate::reports::facts(serde_json::json!({"reason": e.to_string()})),
            )
        })?;
        let entries: Vec<ProjectEntry> = peeks.iter().map(|(entry, _)| entry.clone()).collect();
        self.inner.home.remember_listing(&entries);
        let mut unusable: Vec<UnusableCard> = unusable
            .into_iter()
            .map(|folder| UnusableCard {
                name: folder.name,
                reason: folder.reason.to_api(),
            })
            .collect();
        let mut cards: Vec<(HomeCard, i64)> = Vec::new();
        for (entry, peek) in &peeks {
            match peek {
                Ok(peek) => cards.push(self.home_card(entry, peek)),
                // The folder went away between the listing and its peek.
                Err(StoreError::NotAProject) => {}
                Err(error @ (StoreError::Other(_) | StoreError::NotKept)) => {
                    unusable.push(UnusableCard {
                        name: entry.folder.to_string(),
                        reason: UnusableReason::FolderUnreadable {
                            reason: error.to_string(),
                        },
                    });
                }
            }
        }
        unusable.sort_by(|a, b| a.name.cmp(&b.name));
        let prefs = &self.inner.prefs;
        order(&mut cards, |folder| prefs.last_used(folder));
        let cards: Vec<HomeCard> = cards.into_iter().map(|(card, _)| card).collect();
        Ok(HomeView {
            resume: resume(prefs.last_edit(), &cards),
            cards,
            unusable,
            others,
            notices: removed_open
                .then_some(StartNotice::OpenDoor43Removed)
                .into_iter()
                .collect(),
            import_removed: self
                .inner
                .import_removed
                .swap(false, std::sync::atomic::Ordering::SeqCst),
        })
    }
}

impl Handle<Card> for App {
    async fn handle(&self, req: Card) -> Result<HomeCard, ApiError> {
        let folder = req.project;
        self.inner.sessions.settled(&folder).await;
        // The card's project as the last listing named it, so a card's read costs its own
        // files and no listing (§8.2); a folder Home has not listed yet is looked for.
        let listed = self.inner.home.listed(&folder);
        let read = self
            .with_store(move |store| {
                let entry = match listed {
                    Some(entry) => entry,
                    None => store
                        .list()
                        .ok()?
                        .projects
                        .into_iter()
                        .find(|e| e.folder == folder)?,
                };
                let peek = store.peek(&entry.folder).ok()?;
                Some((entry, peek))
            })
            .await?;
        let (entry, peek) = read.ok_or(ApiError::Refused(Refusal::Open(
            tc_api::refusal::OpenRefusal::NotAProject,
        )))?;
        Ok(self.home_card(&entry, &peek).0)
    }
}

impl Handle<Versifications> for App {
    async fn handle(&self, _req: Versifications) -> Result<VersificationsView, ApiError> {
        // `eng` first, as tC4's platform lists them.
        Ok(VersificationsView {
            names: tc_versification::StandardScheme::ALL
                .iter()
                .map(|scheme| scheme.name().to_owned())
                .collect(),
        })
    }
}

impl Handle<Languages> for App {
    async fn handle(&self, req: Languages) -> Result<LanguagesView, ApiError> {
        if req.query.chars().count() > MAX_QUERY {
            return Ok(LanguagesView {
                suggestions: Vec::new(),
            });
        }
        let index = LanguageIndex::shared().map_err(|e| {
            self.internal(
                "the language list does not read",
                crate::reports::facts(serde_json::json!({"reason": e.to_string()})),
            )
        })?;
        let suggestions = index
            .suggest(&req.query, SUGGESTION_LIMIT)
            .into_iter()
            .map(|row| {
                let name = language_name(row).to_owned();
                let code = match offered_code(&row.lc) {
                    Offer::Same => Some(row.lc.clone()),
                    Offer::Adjusted(code) => Some(code),
                    Offer::Unusable => None,
                };
                LanguageSuggestion {
                    own: (row.ln != name).then(|| row.ln.clone()),
                    door43: (code.as_deref() != Some(row.lc.as_str())).then(|| row.lc.clone()),
                    name,
                    code,
                    dir: row.ld,
                }
            })
            .collect();
        Ok(LanguagesView { suggestions })
    }
}
