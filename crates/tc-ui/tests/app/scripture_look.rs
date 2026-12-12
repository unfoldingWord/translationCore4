//! INV-SCRIPTURE-TEXT-HAS-ONE-LOOK (#1166): the direction, language and face of a scripture text
//! come from one look, built from what is known about the text.

use tc_api::check::Testament as CheckTestament;
use tc_api::editor::{PaneChapter, PaneText, PaneVerse, SourcePane};
use tc_api::ids::{Epoch, ProjectId, ProjectRef, RefPart, Scope};
use tc_api::shown::Direction;
use tc_core::Testament;
use tc_ui::app::shell::{CurrentProject, ProjectFlavor};
use tc_ui::ds::{
    PhraseDir, ScriptureLook, ScriptureStep, ScriptureTone, scripture_family_plain,
    scripture_plain_css,
};

fn pane(dir: Direction, lang: Option<&str>, verses: &[&str]) -> SourcePane {
    SourcePane {
        id: "glt".into(),
        abbreviation: None,
        title: None,
        version: None,
        dir,
        lang: lang.map(str::to_owned),
        text: PaneText::Ready(PaneChapter {
            sections: vec![1],
            verses: verses
                .iter()
                .enumerate()
                .map(|(i, text)| PaneVerse {
                    key: RefPart::parse(&(i + 1).to_string()).unwrap(),
                    text: (*text).to_owned(),
                    tokens: vec![(*text).to_owned()],
                    lead: None,
                    before: None,
                })
                .collect(),
        }),
    }
}

fn project(tag: &str, dir: Direction) -> CurrentProject {
    CurrentProject {
        at: Scope {
            project: ProjectRef::parse("sample_burrito").unwrap(),
            epoch: Epoch::new(1),
        },
        id: ProjectId::parse("6f1c0e9a-2b7d-4c3e-8a5f-0b1d2c3e4f50").unwrap(),
        name: "Sample".to_owned(),
        language_tag: tag.to_owned(),
        dir,
        flavor: ProjectFlavor::TextTranslation,
    }
}

fn style(look: &ScriptureLook) -> String {
    look.css(ScriptureStep::Lg, ScriptureTone::Scripture)
        .to_style()
}

fn adjust(look: &ScriptureLook) -> Option<String> {
    look.css(ScriptureStep::Lg, ScriptureTone::Scripture)
        .get("font-size-adjust")
}

/// #1137: an Arabic Bible pane reads right to left, under its own `lang`, in the design system's
/// Arabic face, judged by its first verse with words (an empty verse does not decide); an
/// English one keeps Charis; a pane that did not load is Latin.
#[test]
fn a_pane_reads_in_its_direction_language_and_face() {
    let arabic = ScriptureLook::of_pane(&pane(Direction::Rtl, Some("ar"), &["", "بولس، عبد الله"]));
    assert_eq!(arabic.dir_attr(), "rtl");
    assert_eq!(arabic.lang(), Some("ar"));
    assert!(arabic.joins_letters());
    let face = style(&arabic);
    assert!(face.contains("var(--font-arabic)"), "{face}");
    assert!(face.contains("font-size-adjust"), "{face}");

    let english = ScriptureLook::of_pane(&pane(Direction::Ltr, Some("en"), &["Paul, a servant"]));
    assert_eq!(english.dir_attr(), "ltr");
    assert!(style(&english).contains("var(--font-scripture)"));
    assert!(!style(&english).contains("font-size-adjust"));

    let not_ready = SourcePane {
        text: PaneText::Missing,
        ..pane(Direction::Rtl, None, &[])
    };
    assert!(style(&ScriptureLook::of_pane(&not_ready)).contains("var(--font-scripture)"));
}

/// Every screen that shows the original text gets the same look for a testament: Hebrew reads
/// right to left under `hbo`, Greek left to right under `el`, both sized to Charis's x-height.
#[test]
fn the_original_text_has_one_look_per_testament() {
    let hebrew = ScriptureLook::original(Testament::Old);
    assert_eq!((hebrew.dir_attr(), hebrew.lang()), ("rtl", Some("hbo")));
    assert!(style(&hebrew).contains("var(--font-hebrew)"));
    assert_eq!(
        adjust(&hebrew).as_deref(),
        Some("var(--fs-adjust-scripture)")
    );
    assert!(hebrew.is_rtl());

    let greek = ScriptureLook::original(Testament::New);
    assert_eq!((greek.dir_attr(), greek.lang()), ("ltr", Some("el")));
    assert!(style(&greek).contains("var(--font-greek)"));
    assert_eq!(adjust(&greek), adjust(&hebrew));

    assert_eq!(ScriptureLook::original(CheckTestament::Ot), hebrew);
    assert_eq!(ScriptureLook::original(CheckTestament::Nt), greek);
    assert_eq!(
        ScriptureLook::original(tc_api::align::Testament::Ot),
        hebrew
    );
    assert_eq!(ScriptureLook::original(tc_api::align::Testament::Nt), greek);
}

/// The project's own text reads in the project's direction under the project's language tag, in
/// the face of the script its words are written in.
#[test]
fn the_projects_text_reads_as_the_project_does() {
    let arabic = ScriptureLook::target(&project("apd", Direction::Rtl), "في البدء");
    assert_eq!((arabic.dir_attr(), arabic.lang()), ("rtl", Some("apd")));
    assert!(style(&arabic).contains("var(--font-arabic)"));

    let spanish = ScriptureLook::target(&project("es-419", Direction::Ltr), "En el principio");
    assert_eq!(
        (spanish.dir_attr(), spanish.lang()),
        ("ltr", Some("es-419"))
    );
    assert!(style(&spanish).contains("var(--font-scripture)"));

    // No words yet: the project's direction and language still hold; the face is Latin.
    let empty = ScriptureLook::target(&project("apd", Direction::Rtl), "");
    assert_eq!((empty.dir_attr(), empty.lang()), ("rtl", Some("apd")));
    assert!(style(&empty).contains("var(--font-scripture)"));

    // A project with no tag leaves the element its parent's language.
    let untagged = ScriptureLook::target(&project("", Direction::Ltr), "abc");
    assert_eq!(untagged.lang(), None);
}

/// A text the server sent with its direction and language (a gateway story, a check's source
/// text) takes both, and the face of its words.
#[test]
fn a_served_text_takes_the_servers_direction_and_language() {
    let story = ScriptureLook::of(Direction::Rtl, Some("ar"), "هكذا خلق الله");
    assert_eq!((story.dir_attr(), story.lang()), ("rtl", Some("ar")));
    assert!(style(&story).contains("var(--font-arabic)"));

    let hindi = ScriptureLook::of(Direction::Ltr, Some("hi"), "आदि में");
    assert_eq!((hindi.dir_attr(), hindi.lang()), ("ltr", Some("hi")));
    assert!(!hindi.joins_letters());
}

/// A quoted phrase takes the face of its first letter. Between quotation marks the app sets its
/// direction; a word alone leaves it to the browser.
#[test]
fn a_phrase_takes_the_face_of_its_first_letter() {
    let quoted = ScriptureLook::of_phrase("“بولس”", None, PhraseDir::FirstLetter);
    assert_eq!((quoted.dir_attr(), quoted.lang()), ("rtl", None));
    assert!(style(&quoted).contains("var(--font-arabic)"));

    let latin = ScriptureLook::of_phrase("“Paul”", Some("en"), PhraseDir::FirstLetter);
    assert_eq!((latin.dir_attr(), latin.lang()), ("ltr", Some("en")));

    let word = ScriptureLook::of_phrase("λόγος", None, PhraseDir::Auto);
    assert_eq!(word.dir_attr(), "auto");
    assert!(!word.is_rtl());
    assert!(style(&word).contains("var(--font-greek)"));
}

/// A text that did not load is Latin, left to right, with no language.
#[test]
fn a_text_that_did_not_load_is_plain() {
    let look = ScriptureLook::unknown();
    assert_eq!((look.dir_attr(), look.lang()), ("ltr", None));
    assert_eq!(
        style(&look),
        scripture_plain_css(ScriptureStep::Lg, ScriptureTone::Scripture).to_style()
    );
    assert_eq!(scripture_family_plain(), "var(--font-scripture)");
}

/// Size and leading travel together in a step, the tone is the colour, and every scripture text
/// aligns to its own start.
#[test]
fn a_step_sets_size_and_leading_and_a_tone_sets_the_colour() {
    let look = ScriptureLook::unknown();
    let steps = [
        (
            ScriptureStep::Lg,
            "var(--fs-verse-lg)",
            "var(--lh-verse-lg)",
        ),
        (
            ScriptureStep::Md,
            "var(--fs-verse-md)",
            "var(--lh-verse-md)",
        ),
        (
            ScriptureStep::Sm,
            "var(--fs-verse-sm)",
            "var(--lh-verse-sm)",
        ),
        (ScriptureStep::Verse, "var(--fs-verse)", "var(--lh-verse)"),
        (
            ScriptureStep::Compare,
            "var(--fs-verse)",
            "var(--lh-verse-md)",
        ),
        (
            ScriptureStep::Edit,
            "var(--fs-verse-md)",
            "var(--lh-verse-lg)",
        ),
        (ScriptureStep::Words, "var(--fs-title-lg)", "1.9"),
    ];
    for (step, size, leading) in steps {
        let css = look.css(step, ScriptureTone::Scripture);
        assert_eq!(css.get("font-size").as_deref(), Some(size), "{step:?}");
        assert_eq!(css.get("line-height").as_deref(), Some(leading), "{step:?}");
        assert_eq!(css.get("text-align").as_deref(), Some("start"), "{step:?}");
    }
    let inherit = look.css(ScriptureStep::Inherit, ScriptureTone::Inherit);
    assert_eq!(inherit.get("font-size"), None);
    assert_eq!(inherit.get("line-height"), None);
    assert_eq!(inherit.get("color"), None);

    let tones = [
        (ScriptureTone::Scripture, "var(--text-scripture)"),
        (ScriptureTone::Secondary, "var(--text-secondary)"),
        (ScriptureTone::Heading, "var(--text-heading)"),
        (ScriptureTone::Faded, "var(--uw-slate)"),
    ];
    for (tone, colour) in tones {
        let css = look.css(ScriptureStep::Lg, tone);
        assert_eq!(css.get("color").as_deref(), Some(colour), "{tone:?}");
    }
    assert_eq!(ScriptureStep::default(), ScriptureStep::Lg);
    assert_eq!(ScriptureTone::default(), ScriptureTone::Scripture);
}

fn source(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// The declaration of `name` up to its closing line.
fn declaration<'a>(text: &'a str, head: &str, end: &str) -> &'a str {
    let start = text.find(head).unwrap_or_else(|| panic!("no `{head}`"));
    let rest = &text[start..];
    &rest[..rest.find(end).unwrap()]
}

/// A view cannot draw scripture without a look, and cannot make one from nothing: the look's
/// fields are private, it has no default, its constructors are the listed ones, and each piece
/// requires it. A new constructor is added here with the fact it is built from.
#[test]
fn a_look_cannot_be_skipped_or_made_from_nothing() {
    let look = source("ds/translation/look.rs");
    let lines: Vec<&str> = look.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "pub struct ScriptureLook {")
        .unwrap();
    assert_eq!(
        lines[at - 1],
        "#[derive(Debug, Clone, PartialEq, Eq)]",
        "ScriptureLook has no Default"
    );
    assert!(!look.contains("impl Default for ScriptureLook"));
    let fields = declaration(&look, "pub struct ScriptureLook {\n", "\n}");
    assert!(
        !fields.lines().skip(1).any(|l| l.contains("pub")),
        "a public field: {fields}"
    );

    let body = declaration(&look, "impl ScriptureLook {", "\n}\n");
    let makers: Vec<&str> = body
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pub fn "))
        .filter(|l| l.contains("-> Self"))
        .map(|l| &l[..l.find('(').unwrap()])
        .collect();
    assert_eq!(
        makers,
        [
            "of",
            "of_pane",
            "original",
            "target",
            "of_phrase",
            "unknown",
            "of_script"
        ]
    );

    let pieces = [
        ("ds/translation/text.rs", "pub fn ScriptureText("),
        ("ds/translation/text.rs", "pub fn Paragraph("),
        ("ds/translation/mod.rs", "pub fn ScripturePassage("),
        ("ds/translation/mod.rs", "pub fn WordChip("),
    ];
    for (path, head) in pieces {
        let text = source(path);
        let props = declaration(&text, head, ") -> impl IntoView");
        let props: Vec<&str> = props.lines().map(str::trim).collect();
        let at = props
            .iter()
            .position(|l| *l == "look: ScriptureLook,")
            .unwrap_or_else(|| panic!("{head} takes no look"));
        assert!(
            !props[at - 1].starts_with("#[prop("),
            "{head}: the look is optional"
        );
    }
}
