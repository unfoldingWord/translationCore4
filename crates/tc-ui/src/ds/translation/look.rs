//! How one scripture text reads: its direction, its language and the script it is written in
//! (INV-SCRIPTURE-TEXT-HAS-ONE-LOOK, #1166). Only this module turns a look into a face, a `dir`
//! and a `lang`. It compiles on the host too, so its rules are tested there.

use tc_api::editor::{PaneText, SourcePane};
use tc_api::shown::Direction;

use crate::app::shell::CurrentProject;
use crate::css::Css;
use crate::tokens::Script;

/// The `dir` of a scripture text. `Auto` is for a phrase whose direction the browser takes from
/// its first letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookDir {
    Ltr,
    Rtl,
    Auto,
}

impl From<Direction> for LookDir {
    fn from(dir: Direction) -> Self {
        match dir {
            Direction::Ltr => Self::Ltr,
            Direction::Rtl => Self::Rtl,
        }
    }
}

/// The language of the original text of a book: Hebrew for the Old Testament, Greek for the New.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Original {
    Hebrew,
    Greek,
}

impl From<tc_core::Testament> for Original {
    fn from(testament: tc_core::Testament) -> Self {
        match testament {
            tc_core::Testament::Old => Self::Hebrew,
            tc_core::Testament::New => Self::Greek,
        }
    }
}

impl From<tc_api::align::Testament> for Original {
    fn from(testament: tc_api::align::Testament) -> Self {
        match testament {
            tc_api::align::Testament::Ot => Self::Hebrew,
            tc_api::align::Testament::Nt => Self::Greek,
        }
    }
}

impl From<tc_api::check::Testament> for Original {
    fn from(testament: tc_api::check::Testament) -> Self {
        match testament {
            tc_api::check::Testament::Ot => Self::Hebrew,
            tc_api::check::Testament::Nt => Self::Greek,
        }
    }
}

/// Who decides which way a quoted phrase reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhraseDir {
    /// The app, from the phrase's first letter (`crate::quotation::direction_of`): a phrase
    /// between quotation marks, whose marks were ordered for that direction.
    FirstLetter,
    /// The browser (`dir="auto"`): a word shown alone.
    Auto,
}

/// The size and leading of a scripture text. They travel together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptureStep {
    /// 22/36: the reading step.
    #[default]
    Lg,
    /// 19.5/32.
    Md,
    /// 16/24.
    Sm,
    /// 17.5/28: Align's reference band, the helps, History.
    Verse,
    /// 17.5/32: Check's source cards.
    Compare,
    /// 19.5/36: the section card.
    Edit,
    /// Check's line of word buttons.
    Words,
    /// The size and leading of the element the text is in (a heading, a chip).
    Inherit,
}

/// The colour of a scripture text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptureTone {
    #[default]
    Scripture,
    Secondary,
    Heading,
    /// A version that is not the selected one.
    Faded,
    /// The colour of the element the text is in.
    Inherit,
}

/// The direction, language and script of one scripture text. A view cannot draw scripture
/// without one, and builds one only through the constructors below, each from what is known
/// about the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptureLook {
    dir: LookDir,
    lang: Option<String>,
    script: Script,
}

impl ScriptureLook {
    /// A text the server sent with its direction and language, whose words include `sample`.
    pub fn of(dir: Direction, lang: Option<&str>, sample: &str) -> Self {
        Self {
            dir: dir.into(),
            lang: lang.map(str::to_owned),
            script: Script::of_text(sample),
        }
    }

    /// A pane's text, judged by its chapter's first verse that has words.
    pub fn of_pane(pane: &SourcePane) -> Self {
        let sample = match &pane.text {
            PaneText::Ready(chapter) => {
                first_with_letters(chapter.verses.iter().map(|v| v.text.as_str()))
            }
            _ => "",
        };
        Self::of(pane.dir, pane.lang.as_deref(), sample)
    }

    /// The original text of a book: Hebrew reads right to left, Greek left to right.
    pub fn original(of: impl Into<Original>) -> Self {
        match of.into() {
            Original::Hebrew => Self {
                dir: LookDir::Rtl,
                lang: Some("hbo".to_owned()),
                script: Script::Hebrew,
            },
            Original::Greek => Self {
                dir: LookDir::Ltr,
                lang: Some("el".to_owned()),
                script: Script::Greek,
            },
        }
    }

    /// The project's own text: the project's direction and language tag, and the script of
    /// `sample`. For a text with no letters yet, give the first drafted text the screen holds.
    pub fn target(project: &CurrentProject, sample: &str) -> Self {
        Self {
            dir: project.dir.into(),
            lang: Some(project.language_tag.clone()).filter(|tag| !tag.is_empty()),
            script: Script::of_text(sample),
        }
    }

    /// A quoted phrase, in the script of its first letter. `lang` is the server's when it sent
    /// one; with none the element inherits its card's.
    pub fn of_phrase(text: &str, lang: Option<&str>, reads: PhraseDir) -> Self {
        let dir = match reads {
            PhraseDir::FirstLetter => match crate::quotation::direction_of(text) {
                Some(crate::i18n::TextDir::Rtl) => LookDir::Rtl,
                Some(crate::i18n::TextDir::Ltr) | None => LookDir::Ltr,
            },
            PhraseDir::Auto => LookDir::Auto,
        };
        Self {
            dir,
            lang: lang.map(str::to_owned),
            script: Script::of_text(text),
        }
    }

    /// A text that did not load: Latin, left to right, no language.
    pub fn unknown() -> Self {
        Self {
            dir: LookDir::Ltr,
            lang: None,
            script: Script::Latin,
        }
    }

    /// For the component gallery only: a script and a direction that come from no text. `dir` is
    /// `rtl`, `ltr` or `auto`; with none, the script's own direction.
    pub fn of_script(script: Script, dir: Option<&str>) -> Self {
        let dir = match dir {
            Some("rtl") => LookDir::Rtl,
            Some("auto") => LookDir::Auto,
            Some(_) => LookDir::Ltr,
            None if script.is_rtl() => LookDir::Rtl,
            None => LookDir::Ltr,
        };
        Self {
            dir,
            lang: None,
            script,
        }
    }

    /// The `dir` attribute.
    pub fn dir_attr(&self) -> &'static str {
        match self.dir {
            LookDir::Ltr => "ltr",
            LookDir::Rtl => "rtl",
            LookDir::Auto => "auto",
        }
    }

    /// The `lang` attribute; none leaves the element its parent's language.
    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// Whether the text reads right to left. A phrase the browser judges (`auto`) does not say.
    pub fn is_rtl(&self) -> bool {
        self.dir == LookDir::Rtl
    }

    /// Whether the script joins its letters, so that tracking would pull a word apart.
    pub fn joins_letters(&self) -> bool {
        matches!(self.script, Script::Arabic | Script::Nastaliq)
    }

    /// The face of the script alone: the family, and its size adjustment where the face is not
    /// drawn to Charis's x-height. For the design system's own components.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn face(&self) -> Css {
        self.script.face()
    }

    /// The inline style of a scripture text of this look at `step` in `tone`: the face of its
    /// script, the step's size and leading, the tone's colour, and `text-align: start`.
    pub fn css(&self, step: ScriptureStep, tone: ScriptureTone) -> Css {
        let mut s = crate::css! { "text-align": "start", "font-family": self.script.family() };
        s.set_opt(
            "font-size-adjust",
            self.script
                .is_size_adjusted()
                .then_some("var(--fs-adjust-scripture)"),
        );
        // Nastaliq keeps its own size and leading at every step.
        let sizes = if self.script == Script::Nastaliq {
            Some(("var(--fs-verse-nastaliq)", "var(--lh-nastaliq)"))
        } else {
            match step {
                ScriptureStep::Lg => Some(("var(--fs-verse-lg)", "var(--lh-verse-lg)")),
                ScriptureStep::Md => Some(("var(--fs-verse-md)", "var(--lh-verse-md)")),
                ScriptureStep::Sm => Some(("var(--fs-verse-sm)", "var(--lh-verse-sm)")),
                ScriptureStep::Verse => Some(("var(--fs-verse)", "var(--lh-verse)")),
                ScriptureStep::Compare => Some(("var(--fs-verse)", "var(--lh-verse-md)")),
                ScriptureStep::Edit => Some(("var(--fs-verse-md)", "var(--lh-verse-lg)")),
                ScriptureStep::Words => Some(("var(--fs-title-lg)", "1.9")),
                ScriptureStep::Inherit => None,
            }
        };
        if let Some((size, leading)) = sizes {
            s.set("font-size", size);
            s.set("line-height", leading);
        }
        s.set_opt(
            "color",
            match tone {
                ScriptureTone::Scripture => Some("var(--text-scripture)"),
                ScriptureTone::Secondary => Some("var(--text-secondary)"),
                ScriptureTone::Heading => Some("var(--text-heading)"),
                ScriptureTone::Faded => Some("var(--uw-slate)"),
                ScriptureTone::Inherit => None,
            },
        );
        s
    }
}

/// The first of `texts` that has a letter, or nothing: the sample a look judges a text's script
/// by. An empty verse, a number or a mark does not decide.
pub fn first_with_letters<'a>(texts: impl IntoIterator<Item = &'a str>) -> &'a str {
    texts
        .into_iter()
        .find(|t| t.chars().any(char::is_alphabetic))
        .unwrap_or_default()
}

/// The Latin scripture face for text that is not scripture and keeps that face today (a
/// reference heading, a comment version): #1175 lists these for the owner.
pub fn scripture_family_plain() -> &'static str {
    Script::Latin.family()
}

/// The style of such text at a scripture step and tone: the Latin scripture face, the step's
/// size and leading and the tone's colour, with no direction and no language of a Bible.
pub fn scripture_plain_css(step: ScriptureStep, tone: ScriptureTone) -> Css {
    ScriptureLook::unknown().css(step, tone)
}
