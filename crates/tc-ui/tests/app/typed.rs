//! INV-TYPED-TEXT-HAS-ONE-FIELD (#1167): the key rule of the scripture editor, by the format
//! of the text it edits. The rules of the text itself have their own tests
//! (`crates/tc-api/tests/section.rs`, `crates/tc-usfm/tests/poem.rs`).

use tc_ui::app::typed::{KeyAct, Pressed, ScriptureFormat, Typeable};
use tc_ui::ds::ScriptureStep;

fn section() -> ScriptureFormat {
    ScriptureFormat::Section {
        pins: vec!["9".to_owned(), "10".to_owned()],
    }
}

#[test]
fn tab_sets_a_poetry_level_in_a_verse_and_a_section_and_leaves_a_story_field() {
    for format in [ScriptureFormat::Verse, section()] {
        assert_eq!(
            format.key(Pressed::of("Tab", false, false), Typeable::Open),
            KeyAct::Indent(1)
        );
        assert_eq!(
            format.key(Pressed::of("Tab", true, false), Typeable::Open),
            KeyAct::Indent(-1)
        );
        assert_eq!(
            format.key(Pressed::of("Enter", false, false), Typeable::Open),
            KeyAct::Pass
        );
    }
    for format in [ScriptureFormat::Frame, ScriptureFormat::Line] {
        assert_eq!(
            format.key(Pressed::of("Tab", false, false), Typeable::Open),
            KeyAct::Pass
        );
        assert_eq!(
            format.key(Pressed::of("Tab", true, false), Typeable::Open),
            KeyAct::Pass
        );
    }
}

#[test]
fn tab_is_the_input_methods_while_it_composes() {
    for format in [ScriptureFormat::Verse, section()] {
        assert_eq!(
            format.key(Pressed::of("Tab", false, true), Typeable::Open),
            KeyAct::Pass
        );
        assert_eq!(
            format.key(Pressed::of("Tab", true, true), Typeable::Open),
            KeyAct::Pass
        );
    }
}

#[test]
fn tab_stays_and_changes_nothing_in_a_field_that_takes_no_typing() {
    for format in [ScriptureFormat::Verse, section()] {
        assert_eq!(
            format.key(Pressed::of("Tab", false, false), Typeable::Held),
            KeyAct::Hold
        );
    }
    assert_eq!(
        ScriptureFormat::Frame.key(Pressed::of("Tab", false, false), Typeable::Held),
        KeyAct::Pass
    );
}

#[test]
fn a_verses_first_line_takes_no_level_and_an_inner_line_three_at_most() {
    let verse = ScriptureFormat::Verse;
    let text = "first\nsecond";
    assert_eq!(verse.indent(text, 0, 1), Some((text.to_owned(), 0)));
    let mut now = (text.to_owned(), 6);
    for _ in 0..4 {
        now = verse.indent(&now.0, now.1, 1).expect("a verse has levels");
    }
    assert_eq!(now.0, "first\n\t\t\tsecond");
}

#[test]
fn a_sections_verse_line_takes_two_levels_and_a_line_inside_a_verse_three() {
    let format = section();
    let text = "9 uno\ndos\n10 tres";
    let mut verse_line = (text.to_owned(), 0);
    let mut inner_line = (text.to_owned(), 6);
    for _ in 0..4 {
        verse_line = format
            .indent(&verse_line.0, verse_line.1, 1)
            .expect("levels");
        inner_line = format
            .indent(&inner_line.0, inner_line.1, 1)
            .expect("levels");
    }
    assert_eq!(verse_line.0, "\t\t9 uno\ndos\n10 tres");
    assert_eq!(inner_line.0, "9 uno\n\t\t\tdos\n10 tres");
}

#[test]
fn a_story_field_has_no_levels_and_is_tidied_before_it_saves() {
    assert_eq!(ScriptureFormat::Frame.indent("a\nb", 2, 1), None);
    assert_eq!(
        ScriptureFormat::Frame.stored("one\n\n two \n"),
        Some("one\n two ".to_owned())
    );
    assert_eq!(
        ScriptureFormat::Line.stored("  A title \n"),
        Some("A title".to_owned())
    );
    assert_eq!(ScriptureFormat::Verse.stored("a\n\nb"), None);
    assert_eq!(section().stored("9 a"), None);
}

#[test]
fn a_section_is_typed_one_step_down_and_only_a_title_is_one_line() {
    assert_eq!(section().step(), ScriptureStep::Edit);
    assert_eq!(ScriptureFormat::Verse.step(), ScriptureStep::Lg);
    assert_eq!(ScriptureFormat::Frame.step(), ScriptureStep::Lg);
    assert!(ScriptureFormat::Frame.multiline());
    assert!(!ScriptureFormat::Line.multiline());
    assert!(ScriptureFormat::Verse.draws_tabs() && !ScriptureFormat::Frame.draws_tabs());
}
