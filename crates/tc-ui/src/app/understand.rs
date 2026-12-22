//! The decisions of the open overlay and the Understand screen (unit B3), the parts of tC4's
//! `OpenProgress.jsx`, `Understand.jsx`, `sections.js`, `SourceVerse.jsx`, `helpsFocus.js` and
//! `HelpsPanel.jsx` that are not drawing. Pure, so they are tested on the host.

use std::collections::BTreeMap;

use tc_api::editor::{CommentView, FrameRow, PaneChapter, PaneVerse, RowSource};
use tc_api::helps::{LitVerse, PaneFocus, Slot, WordCard};
use tc_api::jobs::{OpenPhase, Phase, Progress};
use tc_api::model::{ArticleBlock, ArticleSpan, js_len, take_spans};
use tc_api::token::ShownToken;
use tc_core::BookId;
use tc_core::js::is_space as js_space;

use crate::i18n::{Key, book_name, keys, t, t_dyn};

// ---------------------------------------------------------------------------------------
// The open overlay (S14)
// ---------------------------------------------------------------------------------------

/// How long an open may run before the overlay shows (`SHOW_THRESHOLD_MS`,
/// `tC4:src/views/OpenProgress.jsx:19`), counted from the person's action, whatever the
/// server has reported by then (A-22).
pub const SHOW_THRESHOLD_MS: f64 = 300.0;

/// tC4's three stages of an open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenStage {
    /// Reading the saved changes: tC4's journal.
    Journal,
    /// Checking the project's files.
    State,
    /// Preparing the screen: writing files, and reading the book after the open.
    Prepare,
}

impl OpenStage {
    /// tC4's `data-stage`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Journal => "journal",
            Self::State => "state",
            Self::Prepare => "prepare",
        }
    }

    pub fn caption_key(self) -> Key {
        match self {
            Self::Journal => keys::open::READING_JOURNAL,
            Self::State => keys::open::CHECKING_STATE,
            Self::Prepare => keys::open::PREPARING,
        }
    }

    /// STORAGE's five phases on tC4's three stages (Q-7): reading and folding the changes are
    /// tC4's journal, finishing earlier work and checking the files its state check, writing
    /// the files its preparing.
    pub fn of(phase: OpenPhase) -> Self {
        match phase {
            OpenPhase::ReadingChanges | OpenPhase::Folding => Self::Journal,
            OpenPhase::FinishingWork | OpenPhase::CheckingFiles => Self::State,
            OpenPhase::WritingFiles => Self::Prepare,
        }
    }
}

/// What the overlay shows of an open in flight: tC4's `s.opening`.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    /// When the person asked, in the page's milliseconds.
    pub started_at: f64,
    pub stage: OpenStage,
    pub done: u64,
    pub total: Option<u64>,
}

impl Opening {
    /// An open that has just been asked for: tC4 starts it in the journal stage.
    pub fn new(started_at: f64) -> Self {
        Self {
            started_at,
            stage: OpenStage::Journal,
            done: 0,
            total: None,
        }
    }

    /// The open job's report. Only the reading of the changes has a count tC4 draws.
    pub fn report(&mut self, progress: &Progress) {
        if let Phase::Open(phase) = progress.phase {
            self.stage = OpenStage::of(phase);
            let counted = phase == OpenPhase::ReadingChanges;
            self.done = if counted { progress.done } else { 0 };
            self.total = if counted { progress.total } else { None };
        }
    }

    /// The open ended and the screen reads its book.
    pub fn preparing(&mut self) {
        self.stage = OpenStage::Prepare;
        self.done = 0;
        self.total = None;
    }

    /// The wait left before the overlay shows, at `now`; 0 when it shows already.
    pub fn wait(&self, now: f64) -> f64 {
        (SHOW_THRESHOLD_MS - (now - self.started_at)).max(0.0)
    }

    /// The bar's percentage: floored, so 100 means every file is read; none (tC4's
    /// indeterminate bar) until the stage has a count.
    pub fn percent(&self) -> Option<u8> {
        let total = self
            .total
            .filter(|t| *t > 0 && self.stage == OpenStage::Journal)?;
        let pct = self.done.min(total).saturating_mul(100) / total;
        u8::try_from(pct).ok()
    }

    /// The caption: the stage, and while the changes are read, the count of files.
    pub fn caption(&self) -> String {
        let stage = t(self.stage.caption_key(), &[]);
        match (self.percent(), self.total) {
            (Some(_), Some(total)) => format!(
                "{stage} · {}",
                t(
                    keys::open::CHANGE_FILES,
                    &[
                        ("done", &self.done.to_string()),
                        ("total", &total.to_string())
                    ]
                )
            ),
            _ => stage,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Verse keys and focus
// ---------------------------------------------------------------------------------------

/// `4` → (4, 4), `4-5` → (4, 5); anything else is none.
fn range(text: &str) -> Option<(u32, u32)> {
    let (from, to) = text.split_once('-').unwrap_or((text, text));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(from) || !digits(to) {
        return None;
    }
    Some((from.parse().ok()?, to.parse().ok()?))
}

/// Whether a verse key carries the verse a help names: both read as ranges, and they overlap
/// (tC4's `keyCarries`).
pub fn key_carries(key: &str, verse: &str) -> bool {
    match (range(key), range(verse)) {
        (Some((k_from, k_to)), Some((v_from, v_to))) => v_from <= k_to && k_from <= v_to,
        _ => false,
    }
}

/// The leading verse number of a key (`17-18` → 17), as JavaScript's `Number` reads it: a
/// key that is not a number is none.
pub fn leading_num(key: &str) -> Option<u32> {
    key.split('-').next()?.parse().ok()
}

fn trailing_num(key: &str) -> Option<u32> {
    key.rsplit('-').next()?.parse().ok()
}

/// Whether a help at `verse` is in focus (tC4's `inFocus`): every help with no focus; a
/// chapter's introduction when verse 1 is.
pub fn in_focus(verse: &str, focus: Option<&[String]>) -> bool {
    let Some(focus) = focus else {
        return true;
    };
    if verse == "intro" {
        return focus.iter().any(|k| key_carries(k, "1"));
    }
    focus.iter().any(|k| key_carries(k, verse))
}

/// The card in focus: its id, and where it lights each pane.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpFocus {
    pub id: String,
    pub panes: Vec<PaneFocus>,
}

impl HelpFocus {
    /// The tokens of `pane`'s verse `key` the help lights; empty when it lights none there.
    pub fn lit(&self, pane: &str, key: &str) -> Vec<usize> {
        self.panes
            .iter()
            .find(|p| p.pane == pane)
            .and_then(|p| p.lit.iter().find(|l| l.verse.as_str() == key))
            .map(|l| {
                l.tokens
                    .iter()
                    .filter_map(|t| usize::try_from(*t).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The card's title in `pane`'s words.
    pub fn title(panes: &[PaneFocus], pane: &str) -> Option<String> {
        panes.iter().find(|p| p.pane == pane)?.title.clone()
    }
}

/// The index of the first of `sections` whose verse keys carry `verse`.
pub fn section_of(sections: &[Vec<String>], verse: &str) -> Option<usize> {
    sections
        .iter()
        .position(|s| s.iter().any(|k| key_carries(k, verse)))
}

/// Where each word card lights the panes, in the order of `cards`: every instance of its
/// article in its section, each at its own occurrence, so a word reads as one across the verses
/// of the section (owner, 2026-11-05). A card outside every section lights only its own.
pub fn word_panes(cards: &[WordCard], sections: &[Vec<String>]) -> Vec<Vec<PaneFocus>> {
    let mut groups: BTreeMap<(Option<&str>, &str, usize), Vec<&WordCard>> = BTreeMap::new();
    let keys: Vec<_> = cards
        .iter()
        .map(|w| {
            let key = section_of(sections, w.verse.as_str())
                .map(|at| (w.category.as_deref(), w.slug.as_str(), at));
            if let Some(key) = key {
                groups.entry(key).or_default().push(w);
            }
            key
        })
        .collect();
    cards
        .iter()
        .zip(keys)
        .map(|(card, key)| {
            let Some(same) = key.and_then(|k| groups.get(&k)) else {
                return card.panes.clone();
            };
            card.panes
                .iter()
                .map(|pane| PaneFocus {
                    lit: merged_lit(same, &pane.pane),
                    ..pane.clone()
                })
                .collect()
        })
        .collect()
}

/// The lit tokens of `pane` across `cards`, one entry for each verse.
fn merged_lit(cards: &[&WordCard], pane: &str) -> Vec<LitVerse> {
    let mut lit: Vec<LitVerse> = Vec::new();
    for l in cards
        .iter()
        .flat_map(|w| w.panes.iter().filter(|p| p.pane == pane))
        .flat_map(|p| &p.lit)
    {
        match lit.iter_mut().find(|m| m.verse == l.verse) {
            Some(m) => {
                for t in &l.tokens {
                    if !m.tokens.contains(t) {
                        m.tokens.push(*t);
                    }
                }
            }
            None => lit.push(l.clone()),
        }
    }
    lit
}

// ---------------------------------------------------------------------------------------
// Units, sections and paragraphs
// ---------------------------------------------------------------------------------------

/// Section or Verse: how Understand groups a chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitMode {
    Section,
    Verse,
}

/// One verse shown inside a unit's passage: the key to look up in `PaneChapter::verses` and
/// the verse number displayed beside it (in another numbering, the source verse number).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageVerse {
    pub key: String,
    pub number: String,
}

/// One unit of the passage: a section, a verse, or the whole chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// `s4`, `v4` or `whole`; in another numbering `ms2:1`, `m2:1`, `x2:1` or `u2:1`.
    pub key: String,
    /// Its first verse key.
    pub head: String,
    /// "Titus 1:1–3"; in another numbering, the source verse or range label.
    pub label: String,
    pub verses: Vec<String>,
    /// The pane verses rendered for this unit, each paired with its displayed verse number.
    pub passage: Vec<PassageVerse>,
    /// In another numbering, why the unit has no passage.
    pub notice: Option<UnitNotice>,
}

fn same_passage(verses: &[String]) -> Vec<PassageVerse> {
    verses
        .iter()
        .map(|k| PassageVerse {
            key: k.clone(),
            number: k.clone(),
        })
        .collect()
}

/// Why a unit of another numbering shows no passage (tC4's `unitNotice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitNotice {
    /// The project verse (`2:1`) has no place in the sources' numbering.
    Unmapped { at: String },
    /// The sources have it in a book outside the 66-book canon (`DAG 13:1`), whose text cannot
    /// be loaded as a canonical book.
    OtherBook { at: String, to: String },
}

/// The design's unit label (tC4's `refLabel`): "John 1:1–2".
pub fn ref_label(book: BookId, chapter: u16, keys: &[String]) -> String {
    let (Some(from), Some(to)) = (keys.first(), keys.last()) else {
        return format!("{} {chapter}", book_name(book));
    };
    let span = if keys.len() > 1 || from.contains('-') {
        let end = match to.split_once('-') {
            Some((_, end)) => end.to_owned(),
            None => leading_num(to).map_or_else(String::new, |n| n.to_string()),
        };
        format!(
            "{}–{end}",
            leading_num(from).map_or_else(String::new, |n| n.to_string())
        )
    } else {
        from.clone()
    };
    format!("{} {chapter}:{span}", book_name(book))
}

/// The chapter's verse keys in order of their first verse (tC4 sorts `Object.keys`).
fn verse_keys(pane: &PaneChapter) -> Vec<String> {
    let mut keys: Vec<&PaneVerse> = pane
        .verses
        .iter()
        .filter(|v| range(v.key.as_str()).is_some())
        .collect();
    keys.sort_by_key(|v| leading_num(v.key.as_str()));
    keys.into_iter()
        .map(|v| v.key.as_str().to_owned())
        .collect()
}

/// tC4's `understandUnits` for a project in the source's numbering: one unit per section in
/// Section view (falling back to the translation's own sections, then the pinned English ULT's,
/// else the whole chapter when none marks more than one start; #1050), one per verse in Verse
/// view. No pane, or a pane with no chapter: no unit.
pub fn units(
    mode: UnitMode,
    book: BookId,
    chapter: u16,
    pane: Option<&PaneChapter>,
    translation_sections: &[u16],
    fallback_sections: &[u16],
) -> Vec<Unit> {
    let Some(pane) = pane else {
        return Vec::new();
    };
    let keys = verse_keys(pane);
    match mode {
        UnitMode::Verse => keys
            .iter()
            .map(|k| {
                let verses = vec![k.clone()];
                Unit {
                    key: format!("v{k}"),
                    head: k.clone(),
                    label: ref_label(book, chapter, std::slice::from_ref(k)),
                    passage: same_passage(&verses),
                    verses,
                    notice: None,
                }
            })
            .collect(),
        UnitMode::Section => {
            let starts = crate::app::translate::section_starts(
                Some(pane),
                translation_sections,
                fallback_sections,
            );
            if starts.is_empty() {
                return keys
                    .first()
                    .map(|head| {
                        let (key, label) = match pane.sections.first() {
                            Some(first) => (format!("s{first}"), ref_label(book, chapter, &keys)),
                            None => ("whole".to_owned(), format!("{} {chapter}", book_name(book))),
                        };
                        Unit {
                            key,
                            head: head.clone(),
                            label,
                            passage: same_passage(&keys),
                            verses: keys.clone(),
                            notice: None,
                        }
                    })
                    .into_iter()
                    .collect();
            }
            crate::app::translate::section_ranges(starts, &keys)
                .into_iter()
                .filter_map(|within| {
                    let head = within.first()?.clone();
                    let from = leading_num(&head).unwrap_or(0);
                    Some(Unit {
                        key: format!("s{from}"),
                        head,
                        label: ref_label(book, chapter, &within),
                        passage: same_passage(&within),
                        verses: within,
                        notice: None,
                    })
                })
                .collect()
        }
    }
}

fn notice_unit(chapter: u16, row: &FrameRow, source: &RowSource) -> Option<Unit> {
    let verse = row.verse.as_str().to_owned();
    let at = format!("{chapter}:{verse}");
    let (key, notice) = match source {
        RowSource::OtherBook { to } => (
            format!("x{at}"),
            UnitNotice::OtherBook { at, to: to.clone() },
        ),
        RowSource::Unmapped => (format!("u{at}"), UnitNotice::Unmapped { at }),
        RowSource::Verse { .. } => return None,
    };
    Some(Unit {
        key,
        head: verse.clone(),
        label: String::new(),
        verses: vec![verse],
        passage: Vec::new(),
        notice: Some(notice),
    })
}

fn mapped_section_unit(chapter: u16, group: Vec<(&FrameRow, BookId, u16, &str)>) -> Option<Unit> {
    let (first, src_book, src_chapter, _) = group.first()?;
    let head = first.verse.as_str().to_owned();
    let (src_book, src_chapter) = (*src_book, *src_chapter);
    let verses: Vec<String> = group
        .iter()
        .map(|(row, _, _, _)| row.verse.as_str().to_owned())
        .collect();
    let mut passage = Vec::new();
    let mut src_keys: Vec<String> = Vec::new();
    for (row, _, _, src_v) in group {
        if !src_keys.iter().any(|k| k == src_v) {
            src_keys.push(src_v.to_owned());
            passage.push(PassageVerse {
                key: row.verse.as_str().to_owned(),
                number: src_v.to_owned(),
            });
        }
    }
    Some(Unit {
        key: format!("ms{chapter}:{head}"),
        head,
        label: ref_label(src_book, src_chapter, &src_keys),
        verses,
        passage,
        notice: None,
    })
}

/// In another numbering (#118, #121), groups consecutive mapped rows by the source's `\ts\*`
/// sections (across source-book and source-chapter boundaries) in Section view, or returns one
/// unit per project verse in Verse view. Comments always keep the project's verbatim verse keys.
pub fn frame_units(
    mode: UnitMode,
    chapter: u16,
    rows: &[FrameRow],
    pane: Option<&PaneChapter>,
) -> Vec<Unit> {
    match mode {
        UnitMode::Verse => rows
            .iter()
            .filter_map(|row| match &row.source {
                RowSource::Verse {
                    book,
                    chapter: c,
                    verse: v,
                } => {
                    let verse = row.verse.as_str().to_owned();
                    let number = v.as_str().to_owned();
                    Some(Unit {
                        key: format!("m{chapter}:{verse}"),
                        head: verse.clone(),
                        label: ref_label(*book, *c, std::slice::from_ref(&number)),
                        verses: vec![verse.clone()],
                        passage: vec![PassageVerse { key: verse, number }],
                        notice: None,
                    })
                }
                other => notice_unit(chapter, row, other),
            })
            .collect(),
        UnitMode::Section => {
            let starts = pane.map_or(&[][..], |p| p.sections.as_slice());
            let mut out = Vec::new();
            let mut current: Vec<(&FrameRow, BookId, u16, &str)> = Vec::new();
            let mut prev: Option<u32> = None;
            for row in rows {
                let RowSource::Verse {
                    book: src_book,
                    chapter: src_ch,
                    verse: src_v,
                } = &row.source
                else {
                    if let Some(unit) = mapped_section_unit(chapter, std::mem::take(&mut current)) {
                        out.push(unit);
                    }
                    prev = None;
                    if let Some(notice) = notice_unit(chapter, row, &row.source) {
                        out.push(notice);
                    }
                    continue;
                };
                let n = leading_num(row.verse.as_str());
                let starts_here = n.is_some_and(|n| {
                    starts.iter().any(|&s| {
                        let s = u32::from(s);
                        match prev {
                            Some(p) => p < s && s <= n,
                            None => s == n,
                        }
                    })
                });
                let head = current
                    .first()
                    .and_then(|(r, _, _, _)| leading_num(r.verse.as_str()));
                let book_or_ch_changed = current
                    .first()
                    .is_some_and(|(_, b, c, _)| *b != *src_book || *c != *src_ch);
                if !current.is_empty()
                    && (book_or_ch_changed || (starts_here && n != head))
                    && let Some(unit) = mapped_section_unit(chapter, std::mem::take(&mut current))
                {
                    out.push(unit);
                }
                if n.is_some() {
                    prev = n;
                }
                current.push((row, *src_book, *src_ch, src_v.as_str()));
            }
            if let Some(unit) = mapped_section_unit(chapter, current) {
                out.push(unit);
            }
            out
        }
    }
}

/// A unit's display paragraphs (tC4's `paragraphsOf` and `paragraphLevel`): a verse opens a
/// paragraph when it is the unit's first, or a paragraph marker ends the verse before it or
/// opens its own text. Each paragraph is its `(verse, displayed_number)` pairs with its poetry
/// level.
pub fn paragraphs<'a>(
    unit: &'a Unit,
    pane: &'a PaneChapter,
) -> Vec<(Vec<(&'a PaneVerse, &'a str)>, u8)> {
    let verses: Vec<(&PaneVerse, &str)> = unit
        .passage
        .iter()
        .filter_map(|p| {
            let verse = pane.verses.iter().find(|v| v.key.as_str() == p.key)?;
            Some((verse, p.number.as_str()))
        })
        .collect();
    let mut out: Vec<(Vec<(&PaneVerse, &str)>, u8)> = Vec::new();
    for (i, (verse, number)) in verses.into_iter().enumerate() {
        let opens = i == 0 || verse.before.is_some() || verse.lead.is_some();
        if opens || out.is_empty() {
            // The previous paragraph's last verse is in the unit only after the first.
            let before = if out.is_empty() { None } else { verse.before };
            let level = verse.lead.or(before).unwrap_or(0);
            out.push((vec![(verse, number)], level));
        } else if let Some((para, _)) = out.last_mut() {
            para.push((verse, number));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// The comment box (read)
// ---------------------------------------------------------------------------------------

/// What a unit's comment box shows (tC4's `displayedUnitNote`, A-18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownComment {
    pub text: String,
    /// The verse the box's comment is on (the unit's head when none is shown).
    pub target: String,
    /// Some verse of the unit has a comment: the unit's dot.
    pub any: bool,
    /// Comments on other verses of the unit that the box does not show.
    pub hidden: usize,
    pub token: Option<ShownToken>,
}

/// The newest comment of each verse of `chapter`, as (verse, text), in verse order.
fn newest_by_verse(comments: &[CommentView], chapter: u16) -> Vec<(u16, &CommentView)> {
    let mut out: Vec<(u16, &CommentView)> = Vec::new();
    for comment in comments.iter().filter(|c| c.chapter == chapter) {
        match out.iter_mut().find(|(v, _)| *v == comment.verse) {
            Some((_, kept)) if kept.at <= comment.at => *kept = comment,
            Some(_) => {}
            None => out.push((comment.verse, comment)),
        }
    }
    out.sort_by_key(|(v, _)| *v);
    out
}

/// The comment a unit's box shows: the one at its head verse, else its only one, else none
/// when several verses have one; the newest when a verse has several.
pub fn shown_comment(comments: &[CommentView], chapter: u16, unit: &Unit) -> ShownComment {
    let lo = unit.verses.first().and_then(|k| leading_num(k));
    let hi = unit.verses.last().and_then(|k| trailing_num(k));
    let entries: Vec<(u16, &CommentView)> = match (lo, hi) {
        (Some(lo), Some(hi)) => newest_by_verse(comments, chapter)
            .into_iter()
            .filter(|(v, _)| (lo..=hi).contains(&u32::from(*v)))
            .collect(),
        _ => Vec::new(),
    };
    let head_num = leading_num(&unit.head);
    let exact = entries
        .iter()
        .find(|(v, _)| head_num == Some(u32::from(*v)));
    let shown = exact.or(if entries.len() == 1 {
        entries.first()
    } else {
        None
    });
    ShownComment {
        text: shown.map_or_else(String::new, |(_, comment)| comment.text.clone()),
        target: shown.map_or_else(|| unit.head.clone(), |(v, _)| v.to_string()),
        any: !entries.is_empty(),
        hidden: entries.len() - usize::from(shown.is_some()),
        token: shown.map(|(_, comment)| comment.token.clone()),
    }
}

// ---------------------------------------------------------------------------------------
// The helps panel
// ---------------------------------------------------------------------------------------

/// How much of a long note shows before "Show more" (`PREVIEW_CHARS`).
pub const PREVIEW_CHARS: usize = 400;

/// The first `units` UTF-16 code units of `text`, never half a character.
fn js_slice(text: &str, units: usize) -> &str {
    let mut used = 0;
    for (at, c) in text.char_indices() {
        if used + c.len_utf16() > units {
            return text.get(..at).unwrap_or(text);
        }
        used += c.len_utf16();
    }
    text
}

fn ellipsis() -> ArticleSpan {
    ArticleSpan {
        text: "…".to_owned(),
        ..ArticleSpan::default()
    }
}

/// A long note's preview, cut between words of the rendered blocks (tC4's `previewBlocks`),
/// with "…" where more follows.
pub fn preview_blocks(blocks: &[ArticleBlock], limit: usize) -> Vec<ArticleBlock> {
    let mut out: Vec<ArticleBlock> = Vec::new();
    let mut used = 0;
    for block in blocks {
        let room = limit.saturating_sub(used);
        if room == 0 {
            break;
        }
        let text = block.text();
        let len = js_len(&text);
        if len <= room {
            out.push(block.clone());
            used += len;
            continue;
        }
        let slice = js_slice(&text, room);
        // A budget that cannot hold the block's first whole word stops before the block.
        if !slice.chars().any(js_space) {
            break;
        }
        // `slice.replace(/\s+\S*$/, '')`: the last space run and the part word after it go.
        let trimmed = slice.trim_end_matches(|c| !js_space(c));
        let cut = trimmed.trim_end_matches(js_space);
        let mut spans = take_spans(&block.spans, js_len(cut));
        spans.push(ellipsis());
        out.push(ArticleBlock {
            spans,
            ..block.clone()
        });
        break;
    }
    let cut_short = out.len() < blocks.len();
    if let Some(last) = out.last_mut()
        && cut_short
        && !last.text().ends_with('…')
    {
        last.spans.push(ellipsis());
    }
    out
}

/// The total length of a note's blocks, as tC4 counts it.
pub fn blocks_len(blocks: &[ArticleBlock]) -> usize {
    blocks.iter().map(|b| js_len(&b.text())).sum()
}

/// A source Bible's name on a tab, a chip or a card: the abbreviation in its metadata (`TPL`),
/// else what the app showed before, the pane's catalog name (`ULT`) or its id uppercased
/// (`GLT`), #1045.
pub fn bible_name(abbreviation: Option<&str>, pane: &str) -> String {
    abbreviation.map_or_else(
        || t_dyn(&format!("source.{pane}"), &[], Some(&pane.to_uppercase())),
        str::to_owned,
    )
}

/// A source Bible's name under Translate's tabs and over Understand's passage: the catalog's
/// long name for the English Bibles (`unfoldingWord Literal Text`, in the app's language), else
/// the full name in the Bible's metadata (`Texto Puente Literal`), else its [`bible_name`].
pub fn bible_long_name(abbreviation: Option<&str>, title: Option<&str>, pane: &str) -> String {
    let name = title.map_or_else(|| bible_name(abbreviation, pane), str::to_owned);
    t_dyn(&format!("source.{pane}.name"), &[], Some(&name))
}

/// The simplified tab's name when its text gives no abbreviation: the pinned text's
/// repository suffix (`en_ust` → UST), else "UST" (tC4's `simplifiedLabel`).
pub fn simplified_label(pin: Option<&str>) -> String {
    pin.and_then(|repo| {
        let (_, abbreviation) = repo.rsplit_once('_')?;
        (!abbreviation.is_empty() && abbreviation.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| abbreviation.to_uppercase())
    })
    .unwrap_or_else(|| t(keys::source::UST, &[]))
}

/// A slot's state for tC4's `data-testid` (`helps-state-<state>`) and its sentence.
pub fn slot_state<T>(slot: &Slot<T>) -> Option<(&'static str, Key)> {
    match slot {
        Slot::Ready(_) | Slot::Error { .. } => None,
        Slot::None => Some(("none", keys::understand::HELP_NONE)),
        Slot::Fetch => Some(("fetch", keys::understand::HELP_FETCH)),
        Slot::Missing => Some(("missing", keys::understand::HELP_MISSING)),
        Slot::OldTwl => Some(("old-twl", keys::check::OLD_TWL)),
    }
}

/// The pane a project's passage shows when the chosen tab is not one of its panes: its
/// literal Bible (`ult`, else `glt`), else its first pane (tC4's `literalPaneId`).
pub fn literal_pane(ids: &[String]) -> Option<String> {
    ["ult", "glt"]
        .into_iter()
        .find(|id| ids.iter().any(|i| i == id))
        .map(str::to_owned)
        .or_else(|| ids.first().cloned())
}

/// The source tab a passage shows: the chosen one when present, its English/gateway
/// counterpart when a book fell back to English (#1048), else [`literal_pane`].
pub fn shown_source_tab(ids: &[String], tab: &str) -> Option<String> {
    if ids.iter().any(|id| id == tab) {
        return Some(tab.to_owned());
    }
    let counterpart = match tab {
        "glt" => Some("ult"),
        "ult" => Some("glt"),
        "gst" => Some("ust"),
        "ust" => Some("gst"),
        _ => None,
    };
    if let Some(paired) = counterpart.filter(|id| ids.iter().any(|i| i == *id)) {
        return Some(paired.to_owned());
    }
    literal_pane(ids)
}

/// The helps panel's tabs (tC4's `helpsTab`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpsTab {
    Notes,
    Words,
    Questions,
    Simplified,
    /// Translate's own tab (#252): the user comments of the chapter, or of the story.
    Comments,
    /// Ask BT Servant about the verse or frame in focus (J33, #1116).
    BtServant,
}

impl HelpsTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Notes => "notes",
            Self::Words => "words",
            Self::Questions => "questions",
            Self::Simplified => "simplified",
            Self::Comments => "comments",
            Self::BtServant => "btServant",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Notes,
            Self::Words,
            Self::Questions,
            Self::Simplified,
            Self::Comments,
            Self::BtServant,
        ]
        .into_iter()
        .find(|tab| tab.as_str() == text)
    }

    /// The tab a panel shows when the one chosen is not among its own (tC4's `shownTab`):
    /// Comments is Translate's only, so a panel with no comments shows Notes in its place, a
    /// story has no simplified text, and BT Servant waits on its gate for stories.
    pub fn shown(self, comments: bool, story: bool, bts: bool) -> Self {
        match self {
            Self::Comments if !comments => Self::Notes,
            Self::Simplified if story => Self::Notes,
            Self::BtServant if !bts => Self::Notes,
            tab => tab,
        }
    }
}

/// tC4's helps-panel width limits, in px (#602).
pub const HELPS_MIN: f64 = 280.0;
pub const HELPS_MAX: f64 = 720.0;

/// The dragged width, clamped and rounded (tC4's `clampHelps`).
pub fn clamp_helps(width: f64) -> f64 {
    width.clamp(HELPS_MIN, HELPS_MAX).round()
}

/// The panel's width while dragging (tC4's `widthAt`): it grows toward the editing pane.
pub fn drag_width(start_x: f64, start_width: f64, rtl: bool, x: f64) -> f64 {
    clamp_helps(start_width + if rtl { x - start_x } else { start_x - x })
}

/// Banner message when rows in a helps table could not be parsed and were skipped.
pub fn skipped_rows_message(skipped: u32) -> Option<String> {
    match skipped {
        0 => None,
        1 => Some(t(keys::helps::SKIPPED_ROWS_ONE, &[])),
        n => {
            let count = n.to_string();
            Some(t(keys::helps::SKIPPED_ROWS_MANY, &[("count", &count)]))
        }
    }
}

#[cfg(test)]
mod shown_tab_tests {
    use super::shown_source_tab;

    #[test]
    fn shown_source_tab_keeps_the_kind_across_english_fallback_books() {
        let russian = ["glt".to_owned(), "gst".to_owned()];
        let fallback = ["ult".to_owned(), "ust".to_owned()];
        assert_eq!(
            shown_source_tab(&fallback, "gst").as_deref(),
            Some("ust"),
            "INV-PANE-BOOK-FALLBACK: simplified tab stays on simplified when falling back to UST"
        );
        assert_eq!(
            shown_source_tab(&russian, "ust").as_deref(),
            Some("gst"),
            "INV-PANE-BOOK-FALLBACK: simplified tab returns to GST on a covered book"
        );
        assert_eq!(shown_source_tab(&fallback, "glt").as_deref(), Some("ult"));
        assert_eq!(shown_source_tab(&russian, "ult").as_deref(), Some("glt"));
    }
}
