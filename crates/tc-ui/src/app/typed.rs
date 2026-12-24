//! What a key means in a scripture editor, by the format of the text it edits (#1167). The
//! rules of the text itself are `tc-api`'s (`model::section`, `story`); this is the one place
//! in the interface that calls them for a field a person types into.

use tc_api::model::section::{indent_line, indent_verse_line};
use tc_api::story::{StoryLine, stored_text};

use crate::ds::ScriptureStep;

/// The text a scripture editor edits. A comment has no format: its field takes no key rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptureFormat {
    /// One verse: an empty line is a paragraph, a leading tab a poetry level.
    Verse,
    /// A section, one verse a line, each begun by one of `pins`.
    Section { pins: Vec<String> },
    /// A story frame: one paragraph.
    Frame,
    /// A story's title or reference: one line.
    Line,
}

/// What a key press does in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAct {
    /// The browser's own: the key is not the editor's.
    Pass,
    /// The key stays in the field and changes nothing.
    Hold,
    /// One poetry level more (`1`) or less (`-1`) on the caret's line.
    Indent(i32),
}

/// The key of a keydown, as the editor's rule reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Tab,
    ShiftTab,
    /// Any other key, and every key while an input method composes.
    Other,
}

impl Pressed {
    /// From the event's `key`, `shiftKey` and `isComposing`.
    pub fn of(key: &str, shift: bool, composing: bool) -> Self {
        match (key, composing, shift) {
            ("Tab", false, false) => Self::Tab,
            ("Tab", false, true) => Self::ShiftTab,
            _ => Self::Other,
        }
    }
}

/// Whether the field takes typing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typeable {
    Open,
    /// Its card's save runs, or the project cannot be written.
    Held,
}

impl ScriptureFormat {
    /// Tab and Shift+Tab (#54, tC4 #829). In a verse or a section every Tab stays in the field;
    /// in a story Tab leaves it. An input method may pick a candidate with Tab, so the key is
    /// its own until the composition ends. A field that takes no typing (the section card while
    /// its save runs, D7) keeps the key and changes nothing.
    pub fn key(&self, pressed: Pressed, typing: Typeable) -> KeyAct {
        let indents = matches!(self, Self::Verse | Self::Section { .. });
        match (pressed, typing) {
            (Pressed::Other, _) => KeyAct::Pass,
            _ if !indents => KeyAct::Pass,
            (_, Typeable::Held) => KeyAct::Hold,
            (Pressed::Tab, Typeable::Open) => KeyAct::Indent(1),
            (Pressed::ShiftTab, Typeable::Open) => KeyAct::Indent(-1),
        }
    }

    /// `text` with the caret's line one level in or out, and the new caret (UTF-16 offsets).
    /// None where the format has no levels.
    pub fn indent(&self, text: &str, caret: usize, delta: i32) -> Option<(String, usize)> {
        match self {
            Self::Verse => Some(indent_verse_line(text, caret, delta)),
            Self::Section { pins } => Some(indent_line(text, caret, delta, pins)),
            Self::Frame | Self::Line => None,
        }
    }

    /// The form `typed` is stored in, where the editor tidies before a save: a story's text
    /// (tC4's `normalizeStoryUnit`). A title and a reference are stored alike. None where the
    /// server alone turns the text into its stored form.
    pub fn stored(&self, typed: &str) -> Option<String> {
        match self {
            Self::Frame => Some(stored_text(StoryLine::Frame, typed)),
            Self::Line => Some(stored_text(StoryLine::Title, typed)),
            Self::Verse | Self::Section { .. } => None,
        }
    }

    /// Whether the field has more than one line.
    pub fn multiline(&self) -> bool {
        !matches!(self, Self::Line)
    }

    /// The type size the format is typed at (tC4): a section one step down, at the reading
    /// leading.
    pub fn step(&self) -> ScriptureStep {
        match self {
            Self::Section { .. } => ScriptureStep::Edit,
            Self::Verse | Self::Frame | Self::Line => ScriptureStep::Lg,
        }
    }

    /// Whether a tab is drawn two characters wide (APP-DESIGN 6.10).
    pub fn draws_tabs(&self) -> bool {
        matches!(self, Self::Verse | Self::Section { .. })
    }
}
