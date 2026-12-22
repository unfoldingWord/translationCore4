//! The open overlay's and Understand's decisions (unit B3): tC4's `OpenProgressView` timer
//! and stages, the units, sections and paragraphs of a passage, the help focus, the comment
//! box's selection rule, and the note preview.

use tc_api::editor::{CommentView, FrameRow, PaneChapter, PaneVerse, RowSource};
use tc_api::helps::{LitVerse, PaneFocus, Slot, WordCard};
use tc_api::ids::{RefPart, WallMs};
use tc_api::jobs::{OpenPhase, Phase, Progress};
use tc_api::model::{ArticleBlock, ArticleSpan, BlockKind};
use tc_core::BookId;
use tc_ui::app::understand::{
    HelpFocus, OpenStage, Opening, PassageVerse, SHOW_THRESHOLD_MS, UnitMode, UnitNotice,
    bible_long_name, bible_name, clamp_helps, drag_width, frame_units, in_focus, key_carries,
    paragraphs, preview_blocks, ref_label, shown_comment, simplified_label, slot_state, units,
    word_panes,
};

fn progress(phase: OpenPhase, done: u64, total: Option<u64>) -> Progress {
    Progress {
        phase: Phase::Open(phase),
        done,
        total,
        item: None,
    }
}

#[test]
fn the_overlay_waits_300_ms_from_the_action_with_or_without_a_report() {
    let mut opening = Opening::new(1_000.0);
    assert_eq!(opening.wait(1_000.0), SHOW_THRESHOLD_MS);
    assert_eq!(opening.wait(1_200.0), 100.0);
    assert_eq!(opening.wait(1_300.0), 0.0, "shown at 300 ms with no event");
    // A report changes what it says, never when it shows.
    opening.report(&progress(OpenPhase::ReadingChanges, 10, Some(40)));
    assert_eq!(opening.wait(1_100.0), 200.0);
}

#[test]
fn the_five_phases_show_as_tc4s_three_stages() {
    let mut opening = Opening::new(0.0);
    assert_eq!(
        opening.stage,
        OpenStage::Journal,
        "tC4 starts in the journal stage"
    );
    assert_eq!(opening.percent(), None, "indeterminate until a count");
    for (phase, stage) in [
        (OpenPhase::FinishingWork, OpenStage::State),
        (OpenPhase::ReadingChanges, OpenStage::Journal),
        (OpenPhase::Folding, OpenStage::Journal),
        (OpenPhase::CheckingFiles, OpenStage::State),
        (OpenPhase::WritingFiles, OpenStage::Prepare),
    ] {
        opening.report(&progress(phase, 3, Some(7)));
        assert_eq!(opening.stage, stage, "{phase:?}");
        assert_eq!(
            opening.percent().is_some(),
            phase == OpenPhase::ReadingChanges,
            "{phase:?}: only the reading has a bar with a count"
        );
    }
    opening.report(&progress(OpenPhase::ReadingChanges, 199, Some(200)));
    assert_eq!(
        opening.percent(),
        Some(99),
        "floored: 100 means every file is read"
    );
    assert!(
        opening.caption().ends_with("199 of 200 files"),
        "{}",
        opening.caption()
    );
    opening.preparing();
    assert_eq!(
        (opening.stage, opening.percent()),
        (OpenStage::Prepare, None)
    );
    assert_eq!(opening.stage.as_str(), "prepare");
}

#[test]
fn a_verse_key_carries_the_verses_it_overlaps() {
    assert!(key_carries("4-5", "5"));
    assert!(key_carries("4", "3-4"));
    assert!(!key_carries("4", "5"));
    assert!(!key_carries("intro", "1"));
    assert!(in_focus("anything", None));
    let focus = vec!["1".to_owned(), "2".to_owned(), "3".to_owned()];
    assert!(
        in_focus("intro", Some(&focus)),
        "a chapter introduction goes with verse 1"
    );
    assert!(in_focus("2-4", Some(&focus)));
    assert!(!in_focus("4", Some(&focus)));
}

fn verse(key: &str, lead: Option<u8>, before: Option<u8>) -> PaneVerse {
    PaneVerse {
        key: RefPart::parse(key).unwrap(),
        text: format!("text {key}"),
        tokens: vec![format!("text {key}")],
        lead,
        before,
    }
}

fn titus_1() -> PaneChapter {
    PaneChapter {
        sections: vec![1, 4, 6],
        verses: vec![
            verse("1", None, None),
            verse("2", None, None),
            verse("3", None, None),
            verse("4", None, Some(0)),
            verse("5", None, Some(0)),
            verse("6", Some(1), None),
            verse("7-8", None, Some(2)),
        ],
    }
}

#[test]
fn units_follow_the_sections_or_the_verses() {
    let pane = titus_1();
    let sections = units(UnitMode::Section, BookId::Titus, 1, Some(&pane), &[], &[]);
    let shown: Vec<(&str, &str)> = sections
        .iter()
        .map(|u| (u.key.as_str(), u.label.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("s1", "Titus 1:1–3"),
            ("s4", "Titus 1:4–5"),
            ("s6", "Titus 1:6–8")
        ]
    );
    let verses = units(UnitMode::Verse, BookId::Titus, 1, Some(&pane), &[], &[]);
    assert_eq!(verses.len(), 7);
    assert_eq!(verses[6].label, "Titus 1:7–8", "a bridge's own label");
    assert_eq!(verses[0].key, "v1");
    let whole = units(
        UnitMode::Section,
        BookId::Titus,
        2,
        Some(&PaneChapter {
            sections: vec![],
            ..titus_1()
        }),
        &[],
        &[],
    );
    assert_eq!(whole.len(), 1);
    assert_eq!(
        (whole[0].key.as_str(), whole[0].label.as_str()),
        ("whole", "Titus 2")
    );
    assert!(units(UnitMode::Section, BookId::Titus, 1, None, &[], &[]).is_empty());
    assert_eq!(
        ref_label(BookId::Jonah, 1, &["17-18".to_owned()]),
        "Jonah 1:17–18"
    );
}

#[test]
fn units_fall_back_to_translation_then_english_sections_when_source_marks_none() {
    let unmarked = PaneChapter {
        sections: vec![1],
        ..titus_1()
    };
    let labels = |list: Vec<tc_ui::app::understand::Unit>| -> Vec<(String, String)> {
        list.into_iter().map(|u| (u.key, u.label)).collect()
    };
    // Gateway marks `\ts\*` -> source wins even if translation and English differ (AC2).
    assert_eq!(
        labels(units(
            UnitMode::Section,
            BookId::Titus,
            1,
            Some(&titus_1()),
            &[1, 5],
            &[1, 3, 5]
        )),
        [
            ("s1".into(), "Titus 1:1–3".into()),
            ("s4".into(), "Titus 1:4–5".into()),
            ("s6".into(), "Titus 1:6–8".into()),
        ]
    );
    // Gateway marks nothing, translation marks `\ts\*` -> translation wins over English (AC3).
    assert_eq!(
        labels(units(
            UnitMode::Section,
            BookId::Titus,
            1,
            Some(&unmarked),
            &[1, 5],
            &[1, 4, 6]
        )),
        [
            ("s1".into(), "Titus 1:1–4".into()),
            ("s5".into(), "Titus 1:5–8".into()),
        ]
    );
    // Neither gateway nor translation marks `\ts\*` -> English fallback supplies breaks (AC1).
    assert_eq!(
        labels(units(
            UnitMode::Section,
            BookId::Titus,
            1,
            Some(&unmarked),
            &[1],
            &[1, 4, 6]
        )),
        [
            ("s1".into(), "Titus 1:1–3".into()),
            ("s4".into(), "Titus 1:4–5".into()),
            ("s6".into(), "Titus 1:6–8".into()),
        ]
    );
    // Neither marks `\ts\*` and English fallback is absent -> stays one section (AC6).
    assert_eq!(
        labels(units(
            UnitMode::Section,
            BookId::Titus,
            1,
            Some(&unmarked),
            &[1],
            &[]
        )),
        [("s1".into(), "Titus 1:1–8".into())]
    );
}

#[test]
fn a_paragraph_mark_opens_a_paragraph_with_its_level() {
    let pane = titus_1();
    let sections = units(UnitMode::Section, BookId::Titus, 1, Some(&pane), &[], &[]);
    let shape = |i: usize| -> Vec<(Vec<String>, u8)> {
        paragraphs(&sections[i], &pane)
            .into_iter()
            .map(|(vs, level)| {
                (
                    vs.iter().map(|(v, _)| v.key.as_str().to_owned()).collect(),
                    level,
                )
            })
            .collect()
    };
    assert_eq!(
        shape(0),
        vec![(vec!["1".into(), "2".into(), "3".into()], 0)]
    );
    assert_eq!(shape(1), vec![(vec!["4".into()], 0), (vec!["5".into()], 0)]);
    // A unit's first paragraph takes only its own leading marker's level; a later one the
    // marker before it.
    assert_eq!(
        shape(2),
        vec![(vec!["6".into()], 1), (vec!["7-8".into()], 2)]
    );
}

fn comment(chapter: u16, verse: u16, text: &str, at: i64) -> CommentView {
    CommentView {
        chapter,
        verse,
        text: text.into(),
        at: WallMs(at),
        token: super::save_kit::tok(at.unsigned_abs()),
    }
}

#[test]
fn the_box_shows_the_head_comment_or_the_only_one_and_counts_the_rest() {
    let pane = titus_1();
    let sections = units(UnitMode::Section, BookId::Titus, 1, Some(&pane), &[], &[]);
    let unit = &sections[0];
    assert_eq!(shown_comment(&[], 1, unit).text, "");
    // One comment in the unit, not at its head: shown, and saved on its own verse.
    let only = shown_comment(&[comment(1, 2, "only", 1)], 1, unit);
    assert_eq!(
        (only.text.as_str(), only.target.as_str(), only.hidden),
        ("only", "2", 0)
    );
    // A teammate's comment on verse 3 beside one at the head: the head's shows, one is
    // counted, and none is hidden away.
    let two = shown_comment(
        &[comment(1, 1, "head", 1), comment(1, 3, "mate", 2)],
        1,
        unit,
    );
    assert_eq!((two.text.as_str(), two.hidden, two.any), ("head", 1, true));
    // Several comments elsewhere and none at the head: the box shows none.
    let none = shown_comment(&[comment(1, 2, "a", 1), comment(1, 3, "b", 2)], 1, unit);
    assert_eq!(
        (none.text.as_str(), none.hidden, none.target.as_str()),
        ("", 2, "1")
    );
    // A verse with two comments shows its newest; another chapter's are not the unit's.
    let newest = shown_comment(
        &[
            comment(1, 1, "new", 9),
            comment(1, 1, "old", 3),
            comment(2, 1, "other", 1),
        ],
        1,
        unit,
    );
    assert_eq!((newest.text.as_str(), newest.hidden), ("new", 0));
    assert_eq!(
        newest.token,
        Some(super::save_kit::tok(9)),
        "the editable token belongs to exactly the text the box selected"
    );
}

/// tC4 #118 and #121: in another numbering each project verse is a unit labelled with the
/// source verse it shows (`rsc` Jonah 2:1 is the sources' 1:17; `lxx` Ezra 11:1 is the sources'
/// Nehemiah 1:1); one the sources have in a book outside the 66-book canon, or nowhere, is a
/// statement and never this book's text; the comment box keeps the project's verse.
#[test]
fn cross_book_verse_shows_the_statement_and_keys_comments_to_the_project_verse() {
    let part = |s: &str| RefPart::parse(s).unwrap();
    let rows = [
        FrameRow {
            verse: part("1"),
            source: RowSource::Verse {
                book: BookId::Jonah,
                chapter: 1,
                verse: part("17"),
            },
        },
        FrameRow {
            verse: part("2"),
            source: RowSource::Verse {
                book: BookId::Nehemiah,
                chapter: 1,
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
            source: RowSource::Unmapped,
        },
    ];
    let units = frame_units(UnitMode::Verse, 11, &rows, None);
    let keys: Vec<&str> = units.iter().map(|u| u.key.as_str()).collect();
    assert_eq!(keys, ["m11:1", "m11:2", "x11:3", "u11:4"]);
    assert_eq!(units[0].label, "Jonah 1:17");
    assert_eq!(
        units[0].passage,
        [PassageVerse {
            key: "1".into(),
            number: "17".into(),
        }]
    );
    assert_eq!(units[0].notice, None);
    assert_eq!(
        units[1].label, "Nehemiah 1:1",
        "INV-CROSS-BOOK-SOURCE-TEXT: mapped canonical book labels with the target book"
    );
    assert_eq!(
        units[1].passage,
        [PassageVerse {
            key: "2".into(),
            number: "1".into(),
        }]
    );
    assert_eq!(units[1].notice, None);
    assert_eq!(
        units[2].notice,
        Some(UnitNotice::OtherBook {
            at: "11:3".into(),
            to: "DAG 13:1".into()
        })
    );
    assert_eq!(
        units[3].notice,
        Some(UnitNotice::Unmapped { at: "11:4".into() })
    );
    let shown = shown_comment(
        &[
            comment(11, 2, "mine on ezra 11:2", 1),
            comment(1, 1, "the source's number", 2),
        ],
        11,
        &units[1],
    );
    assert_eq!(
        (shown.text.as_str(), shown.target.as_str()),
        ("mine on ezra 11:2", "2")
    );
}

/// #118: in another numbering, Section view groups consecutive mapped rows by source section
/// boundaries across source chapters, renders each verse's source number, splits on
/// OtherBook/Unmapped notices, and deduplicates fan-out source verses; Verse view keeps every
/// project verse separate.
#[test]
fn cross_frame_section_view_groups_by_source_sections_and_verse_view_keeps_them_separate() {
    let part = |s: &str| RefPart::parse(s).unwrap();
    let vrow = |proj: &str, book: BookId, ch: u16, src: &str| FrameRow {
        verse: part(proj),
        source: RowSource::Verse {
            book,
            chapter: ch,
            verse: part(src),
        },
    };
    let jonah_rows = [
        vrow("1", BookId::Jonah, 1, "17"),
        vrow("2", BookId::Jonah, 2, "1"),
        vrow("3", BookId::Jonah, 2, "2"),
        vrow("4", BookId::Jonah, 2, "3"),
        vrow("5", BookId::Jonah, 2, "4"),
        vrow("6", BookId::Jonah, 2, "5"),
    ];
    let pane = PaneChapter {
        sections: vec![1, 2, 5],
        verses: vec![
            verse("1", None, None),
            verse("2", None, None),
            verse("3", None, None),
            verse("4", None, None),
            verse("5", None, None),
            verse("6", None, None),
        ],
    };
    let grouped = frame_units(UnitMode::Section, 2, &jonah_rows, Some(&pane));
    assert_eq!(
        grouped
            .iter()
            .map(|u| (u.key.as_str(), u.label.as_str(), u.verses.as_slice()))
            .collect::<Vec<_>>(),
        vec![
            ("ms2:1", "Jonah 1:17", &["1".to_owned()][..]),
            (
                "ms2:2",
                "Jonah 2:1–3",
                &["2".to_owned(), "3".to_owned(), "4".to_owned()][..]
            ),
            (
                "ms2:5",
                "Jonah 2:4–5",
                &["5".to_owned(), "6".to_owned()][..]
            ),
        ]
    );
    let numbers: Vec<&str> = paragraphs(&grouped[1], &pane)
        .into_iter()
        .flat_map(|(vs, _)| vs.into_iter().map(|(_, n)| n))
        .collect();
    assert_eq!(numbers, ["1", "2", "3"]);

    let separate = frame_units(UnitMode::Verse, 2, &jonah_rows, Some(&pane));
    assert_eq!(separate.len(), 6);
    assert_eq!(
        separate.iter().map(|u| u.key.as_str()).collect::<Vec<_>>(),
        ["m2:1", "m2:2", "m2:3", "m2:4", "m2:5", "m2:6"]
    );

    // Source-book transition splits sections even when source chapter matches.
    let cross_book = [
        vrow("1", BookId::Jonah, 1, "17"),
        vrow("2", BookId::Nehemiah, 1, "1"),
    ];
    let cross_split = frame_units(
        UnitMode::Section,
        2,
        &cross_book,
        Some(&PaneChapter {
            sections: vec![1, 2],
            ..pane.clone()
        }),
    );
    assert_eq!(
        cross_split
            .iter()
            .map(|u| (u.key.as_str(), u.label.as_str()))
            .collect::<Vec<_>>(),
        [("ms2:1", "Jonah 1:17"), ("ms2:2", "Nehemiah 1:1")]
    );

    // Interleaved OtherBook and Unmapped rows split the active section.
    let interleaved = [
        vrow("2", BookId::Jonah, 2, "1"),
        FrameRow {
            verse: part("3"),
            source: RowSource::OtherBook {
                to: "DAG 13:1".into(),
            },
        },
        vrow("4", BookId::Jonah, 2, "2"),
        FrameRow {
            verse: part("5"),
            source: RowSource::Unmapped,
        },
        vrow("6", BookId::Jonah, 2, "3"),
    ];
    let split = frame_units(
        UnitMode::Section,
        2,
        &interleaved,
        Some(&PaneChapter {
            sections: vec![2, 4, 6],
            ..pane.clone()
        }),
    );
    assert_eq!(
        split.iter().map(|u| u.key.as_str()).collect::<Vec<_>>(),
        ["ms2:2", "x2:3", "ms2:4", "u2:5", "ms2:6"]
    );

    // Real rsc Nehemiah 7 fan-out: 7:67 and 7:68 both map to source 7:67; 7:69 maps to 7:69.
    let neh_rows = [
        vrow("66", BookId::Nehemiah, 7, "66"),
        vrow("67", BookId::Nehemiah, 7, "67"),
        vrow("68", BookId::Nehemiah, 7, "67"),
        vrow("69", BookId::Nehemiah, 7, "69"),
    ];
    let neh_pane = PaneChapter {
        sections: vec![66],
        verses: vec![
            verse("66", None, None),
            verse("67", None, None),
            verse("68", None, None),
            verse("69", None, None),
        ],
    };
    let neh_sections = frame_units(UnitMode::Section, 7, &neh_rows, Some(&neh_pane));
    assert_eq!(neh_sections.len(), 1);
    assert_eq!(neh_sections[0].key, "ms7:66");
    assert_eq!(neh_sections[0].label, "Nehemiah 7:66–69");
    assert_eq!(neh_sections[0].verses, ["66", "67", "68", "69"]);
    assert_eq!(
        neh_sections[0].passage,
        [
            PassageVerse {
                key: "66".into(),
                number: "66".into(),
            },
            PassageVerse {
                key: "67".into(),
                number: "67".into(),
            },
            PassageVerse {
                key: "69".into(),
                number: "69".into(),
            },
        ],
        "INV-CROSS-FRAME-SECTIONS: fan-out source verse 7:67 is rendered once in Section view"
    );
    let neh_verses = frame_units(UnitMode::Verse, 7, &neh_rows, Some(&neh_pane));
    assert_eq!(
        neh_verses
            .iter()
            .map(|u| u.key.as_str())
            .collect::<Vec<_>>(),
        ["m7:66", "m7:67", "m7:68", "m7:69"]
    );
}

/// #118: multi-verse cross-frame units extend M2 exact-identity display over verbatim project
/// references (I1) and keep fan-out units' notes distinct (J2).
#[test]
fn cross_frame_note_identity_keeps_m2_over_project_refs_and_distinct_fan_out_notes() {
    let part = |s: &str| RefPart::parse(s).unwrap();
    let vrow = |proj: &str, book: BookId, ch: u16, src: &str| FrameRow {
        verse: part(proj),
        source: RowSource::Verse {
            book,
            chapter: ch,
            verse: part(src),
        },
    };
    let jonah_rows = [
        vrow("1", BookId::Jonah, 1, "17"),
        vrow("2", BookId::Jonah, 2, "1"),
        vrow("3", BookId::Jonah, 2, "2"),
        vrow("4", BookId::Jonah, 2, "3"),
    ];
    let pane = PaneChapter {
        sections: vec![1, 2],
        verses: vec![
            verse("1", None, None),
            verse("2", None, None),
            verse("3", None, None),
            verse("4", None, None),
        ],
    };
    let grouped = frame_units(UnitMode::Section, 2, &jonah_rows, Some(&pane));

    // ms2:1 (source 1:17) shows only project 2:1, never source 1:17.
    let s1 = shown_comment(
        &[comment(2, 1, "proj 2:1", 1), comment(1, 17, "src 1:17", 2)],
        2,
        &grouped[0],
    );
    assert_eq!(
        (s1.text.as_str(), s1.target.as_str(), s1.hidden),
        ("proj 2:1", "1", 0)
    );

    // ms2:2 (project 2..4, source 2:1..3) never shows project 2:1 even though it renders source 2:1.
    let no_leak = shown_comment(&[comment(2, 1, "proj 2:1", 1)], 2, &grouped[1]);
    assert_eq!(
        (no_leak.text.as_str(), no_leak.any, no_leak.hidden),
        ("", false, 0)
    );

    // Single in-range note continues its own project verse target.
    let only = shown_comment(&[comment(2, 3, "only 2:3", 1)], 2, &grouped[1]);
    assert_eq!(
        (only.text.as_str(), only.target.as_str(), only.hidden),
        ("only 2:3", "3", 0)
    );

    // Head match wins over later note, counting the hidden note.
    let head_wins = shown_comment(
        &[comment(2, 2, "head 2:2", 1), comment(2, 4, "later 2:4", 2)],
        2,
        &grouped[1],
    );
    assert_eq!(
        (
            head_wins.text.as_str(),
            head_wins.target.as_str(),
            head_wins.hidden,
            head_wins.any
        ),
        ("head 2:2", "2", 1, true)
    );

    // Several notes with no head match show empty and count both.
    let none = shown_comment(
        &[comment(2, 3, "a", 1), comment(2, 4, "b", 2)],
        2,
        &grouped[1],
    );
    assert_eq!(
        (
            none.text.as_str(),
            none.target.as_str(),
            none.hidden,
            none.any
        ),
        ("", "2", 2, true)
    );

    // Span head ("9-10") matches a comment saved on its leading verse (9).
    let span_rows = [
        vrow("9-10", BookId::Jonah, 2, "8-9"),
        vrow("11", BookId::Jonah, 2, "10"),
    ];
    let span_pane = PaneChapter {
        sections: vec![9],
        verses: vec![verse("9-10", None, None), verse("11", None, None)],
    };
    let span_units = frame_units(UnitMode::Section, 2, &span_rows, Some(&span_pane));
    let span_head = shown_comment(
        &[comment(2, 9, "span head", 1), comment(2, 11, "after", 2)],
        2,
        &span_units[0],
    );
    assert_eq!(
        (
            span_head.text.as_str(),
            span_head.target.as_str(),
            span_head.hidden
        ),
        ("span head", "9", 1)
    );

    // Fan-out units (7:67 and 7:68 both mapping to source 7:67) keep distinct notes in Verse view
    // and never overwrite each other in Section view.
    let neh_rows = [
        vrow("66", BookId::Nehemiah, 7, "66"),
        vrow("67", BookId::Nehemiah, 7, "67"),
        vrow("68", BookId::Nehemiah, 7, "67"),
        vrow("69", BookId::Nehemiah, 7, "69"),
    ];
    let neh_pane = PaneChapter {
        sections: vec![66],
        verses: vec![
            verse("66", None, None),
            verse("67", None, None),
            verse("68", None, None),
            verse("69", None, None),
        ],
    };
    let fan_comments = [comment(7, 67, "note 67", 1), comment(7, 68, "note 68", 2)];
    let neh_verses = frame_units(UnitMode::Verse, 7, &neh_rows, Some(&neh_pane));
    let c67 = shown_comment(&fan_comments, 7, &neh_verses[1]);
    let c68 = shown_comment(&fan_comments, 7, &neh_verses[2]);
    assert_eq!((c67.text.as_str(), c67.target.as_str()), ("note 67", "67"));
    assert_eq!((c68.text.as_str(), c68.target.as_str()), ("note 68", "68"));

    let neh_sections = frame_units(UnitMode::Section, 7, &neh_rows, Some(&neh_pane));
    let in_big_sec = shown_comment(&fan_comments, 7, &neh_sections[0]);
    assert_eq!(
        (
            in_big_sec.text.as_str(),
            in_big_sec.target.as_str(),
            in_big_sec.any,
            in_big_sec.hidden
        ),
        ("", "66", true, 2)
    );
    let solo_fan = frame_units(
        UnitMode::Section,
        7,
        &neh_rows[1..3],
        Some(&PaneChapter {
            sections: vec![67],
            verses: vec![verse("67", None, None), verse("68", None, None)],
        }),
    );
    let in_solo_fan = shown_comment(&fan_comments, 7, &solo_fan[0]);
    assert_eq!(
        (
            in_solo_fan.text.as_str(),
            in_solo_fan.target.as_str(),
            in_solo_fan.hidden
        ),
        ("note 67", "67", 1)
    );
}

fn block(text: &str) -> ArticleBlock {
    ArticleBlock::new(
        BlockKind::P,
        0,
        vec![ArticleSpan {
            text: text.into(),
            ..ArticleSpan::default()
        }],
    )
}

#[test]
fn a_long_note_is_cut_between_words_with_an_ellipsis() {
    let blocks = vec![block("one two three"), block("four five six")];
    let cut = preview_blocks(&blocks, 18);
    assert_eq!(cut.len(), 2);
    assert_eq!(cut[1].text(), "four…", "cut on a word boundary");
    // A budget that cannot hold the next block's first word stops before it, with "…".
    let before = preview_blocks(&[block("one two"), block("seventeen")], 9);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].text(), "one two…");
    assert_eq!(
        preview_blocks(&blocks, 400),
        blocks,
        "a short note is whole"
    );
}

#[test]
fn the_focus_lights_only_a_verse_that_carries_the_help() {
    let focus = HelpFocus {
        id: "abcd".into(),
        panes: vec![PaneFocus {
            pane: "ult".into(),
            title: Some("of God".into()),
            lit: vec![LitVerse {
                verse: RefPart::parse("1").unwrap(),
                tokens: vec![6, 8],
            }],
        }],
    };
    assert_eq!(focus.lit("ult", "1"), vec![6, 8]);
    assert!(focus.lit("ult", "2").is_empty());
    assert!(focus.lit("ust", "1").is_empty());
    assert_eq!(
        HelpFocus::title(&focus.panes, "ult").as_deref(),
        Some("of God")
    );
}

fn word(id: &str, verse: &str, slug: &str, lit: &[(&str, &[u32])]) -> WordCard {
    WordCard {
        id: id.into(),
        chapter: RefPart::parse("1").unwrap(),
        verse: RefPart::parse(verse).unwrap(),
        quote: String::new(),
        occurrence: 1,
        category: Some("kt".into()),
        slug: slug.into(),
        intro: Vec::new(),
        panes: vec![PaneFocus {
            pane: "ult".into(),
            title: Some(slug.into()),
            lit: lit
                .iter()
                .map(|(verse, tokens)| LitVerse {
                    verse: RefPart::parse(verse).unwrap(),
                    tokens: tokens.to_vec(),
                })
                .collect(),
        }],
    }
}

/// Owner, 2026-11-05: a word card lights every instance of its article in its section.
#[test]
fn a_word_card_lights_every_instance_of_its_article_in_its_section() {
    let cards = [
        word("a", "1", "god", &[("1", &[4])]),
        word("b", "1", "god", &[("1", &[16])]),
        word("c", "2", "faith", &[("2", &[3])]),
        word("d", "3", "god", &[("3", &[9])]),
        word("e", "4", "god", &[("4", &[2])]),
        word("f", "9", "god", &[("9", &[1])]),
    ];
    let sections = [
        vec!["1".to_owned(), "2".to_owned(), "3".to_owned()],
        vec!["4".to_owned()],
    ];
    let panes = word_panes(&cards, &sections);
    let focus = |at: usize| HelpFocus {
        id: cards[at].id.clone(),
        panes: panes[at].clone(),
    };
    // Both occurrences in verse 1 and the one in verse 3, from any of the three cards.
    for at in [0, 1, 3] {
        assert_eq!(focus(at).lit("ult", "1"), vec![4, 16]);
        assert_eq!(focus(at).lit("ult", "3"), vec![9]);
        assert!(
            focus(at).lit("ult", "4").is_empty(),
            "not the next section's"
        );
    }
    assert!(focus(0).lit("ult", "2").is_empty(), "not another article");
    assert_eq!(focus(2).lit("ult", "2"), vec![3]);
    assert!(focus(2).lit("ult", "1").is_empty());
    assert_eq!(focus(4).lit("ult", "4"), vec![2]);
    assert!(focus(4).lit("ult", "1").is_empty());
    // A card outside every section lights only its own.
    assert_eq!(panes[5], cards[5].panes);
    // Each card keeps its own title.
    assert_eq!(HelpFocus::title(&panes[2], "ult").as_deref(), Some("faith"));
}

/// #1045: a source Bible is named by the abbreviation in its metadata wherever the app showed
/// GLT or GST, and as before when it gives none: the catalog's ULT, or the pane's id. The long
/// name under the tabs is the catalog's for the English Bibles, else the full name in the
/// metadata, else the short one.
#[test]
fn a_source_bible_is_named_by_its_abbreviation_else_as_before() {
    assert_eq!(bible_name(Some("TPL"), "glt"), "TPL");
    assert_eq!(bible_name(Some("AVD"), "glt"), "AVD");
    assert_eq!(bible_name(None, "glt"), "GLT");
    assert_eq!(bible_name(None, "gst"), "GST");
    assert_eq!(bible_name(None, "ult"), "ULT");
    assert_eq!(bible_name(Some("ULT"), "ult"), "ULT");
    // The long name: the full name in the metadata, else the short one; the English Bibles
    // keep the catalog's name, in the app's language.
    assert_eq!(
        bible_long_name(Some("TPL"), Some("Texto Puente Literal"), "glt"),
        "Texto Puente Literal"
    );
    assert_eq!(bible_long_name(Some("TPL"), None, "glt"), "TPL");
    assert_eq!(bible_long_name(None, None, "gst"), "GST");
    assert_eq!(
        bible_long_name(Some("ULT"), Some("unfoldingWord® Literal Text"), "ult"),
        "unfoldingWord Literal Text"
    );
}

#[test]
fn the_simplified_tab_is_named_after_its_pin() {
    assert_eq!(simplified_label(Some("en_ust")), "UST");
    assert_eq!(simplified_label(Some("es-419_tps")), "TPS");
    assert_eq!(simplified_label(None), "UST");
    assert_eq!(slot_state::<()>(&Slot::Fetch).unwrap().0, "fetch");
    assert_eq!(slot_state::<()>(&Slot::OldTwl).unwrap().0, "old-twl");
}

#[test]
fn helps_panel_width_follows_the_divider_drag() {
    // tC4 #602: the panel grows toward the editing pane and stays within 280 to 720 px.
    assert_eq!(drag_width(500.0, 360.0, false, 450.0), 410.0);
    assert_eq!(drag_width(500.0, 360.0, true, 450.0), 310.0);
    assert_eq!(drag_width(500.0, 360.0, false, -900.0), 720.0);
    assert_eq!(clamp_helps(100.4), 280.0);
}

#[test]
fn skipped_rows_message_states_the_count_when_nonzero() {
    use tc_ui::app::understand::skipped_rows_message;

    assert_eq!(skipped_rows_message(0), None);
    let one = skipped_rows_message(1).unwrap();
    assert!(one.contains("1"), "{one:?}");
    let many = skipped_rows_message(3).unwrap();
    assert!(many.contains("3"), "{many:?}");
    assert_ne!(one, many);
}
