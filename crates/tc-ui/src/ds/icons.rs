//! 16 px icons for design-system controls (`Switcher` tabs in the helps panel, #1052).
//!
//! Built with `leptos::svg` and [`crate::ds::fixed`] rather than `view!` so tachys mounts each
//! `<svg>` directly without wrapping children in an extra `<g>`.

use leptos::prelude::*;
use leptos::svg;

use crate::ds::fixed;

/// The six helps-panel tab icons (#1052), drawn on a 16 px grid with a 1.5 px stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpsTabIcon {
    Notes,
    Words,
    Questions,
    Simplified,
    Comments,
    BtServant,
}

impl HelpsTabIcon {
    /// Resolves a gallery or config name (`"notes"`, `"words"`, `"questions"`, `"simplified"`,
    /// `"comments"`, `"bt-servant"`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "notes" => Some(Self::Notes),
            "words" => Some(Self::Words),
            "questions" => Some(Self::Questions),
            "simplified" => Some(Self::Simplified),
            "comments" => Some(Self::Comments),
            "bt-servant" => Some(Self::BtServant),
            _ => None,
        }
    }

    /// Renders this icon as a 16 px SVG element.
    #[must_use]
    pub fn view(self) -> AnyView {
        match self {
            Self::Notes => notes_icon(),
            Self::Words => words_icon(),
            Self::Questions => questions_icon(),
            Self::Simplified => simplified_icon(),
            Self::Comments => comments_icon(),
            Self::BtServant => bt_servant_icon(),
        }
    }
}

fn icon_svg<C: IntoView + 'static>(children: C) -> AnyView {
    svg::svg()
        .add_any_attr(fixed(&[
            ("width", "16"),
            ("height", "16"),
            ("viewBox", "0 0 16 16"),
            ("fill", "none"),
            ("aria-hidden", "true"),
            ("style", "flex: none; display: block;"),
        ]))
        .child(children)
        .into_any()
}

fn stroke_path(d: &'static str) -> impl IntoView {
    svg::path().add_any_attr(fixed(&[
        ("d", d),
        ("stroke", "currentColor"),
        ("stroke-width", "1.5"),
        ("stroke-linecap", "round"),
        ("stroke-linejoin", "round"),
    ]))
}

/// Notes tab: a document page with lines.
#[must_use]
pub fn notes_icon() -> AnyView {
    icon_svg((
        svg::rect().add_any_attr(fixed(&[
            ("x", "2.75"),
            ("y", "1.75"),
            ("width", "10.5"),
            ("height", "12.5"),
            ("rx", "1.75"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
        ])),
        stroke_path("M5.25 5.5h5.5"),
        stroke_path("M5.25 8.25h5.5"),
        stroke_path("M5.25 11h3.5"),
    ))
}

/// Words tab: a key-term tag.
#[must_use]
pub fn words_icon() -> AnyView {
    icon_svg((
        stroke_path(
            "M2.5 7.75V3.5a1 1 0 0 1 1-1h4.25l5.5 5.5a1.2 1.2 0 0 1 0 1.7l-3.55 3.55a1.2 1.2 0 0 1-1.7 0L2.5 7.75Z",
        ),
        svg::circle().add_any_attr(fixed(&[
            ("cx", "5.5"),
            ("cy", "5.5"),
            ("r", "0.9"),
            ("fill", "currentColor"),
        ])),
    ))
}

/// Questions tab: a circle with a question mark.
#[must_use]
pub fn questions_icon() -> AnyView {
    icon_svg((
        svg::circle().add_any_attr(fixed(&[
            ("cx", "8"),
            ("cy", "8"),
            ("r", "6"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
        ])),
        stroke_path("M6.25 6.25a1.85 1.85 0 0 1 3.5.6c0 1.25-1.75 1.5-1.75 2.65"),
        svg::circle().add_any_attr(fixed(&[
            ("cx", "8"),
            ("cy", "11.65"),
            ("r", "0.7"),
            ("fill", "currentColor"),
        ])),
    ))
}

/// Simplified text tab: an open book.
#[must_use]
pub fn simplified_icon() -> AnyView {
    icon_svg((
        stroke_path("M8 4.25C6.75 3.25 4.75 3 2.25 3.5v8.75c2.5-.5 4.5-.25 5.75.75"),
        stroke_path("M8 4.25C9.25 3.25 11.25 3 13.75 3.5v8.75c-2.5-.5-4.5-.25-5.75.75"),
        stroke_path("M8 4.25v8.75"),
    ))
}

/// Comments tab: a speech bubble.
#[must_use]
pub fn comments_icon() -> AnyView {
    icon_svg(stroke_path(
        "M2.5 3.5a1.5 1.5 0 0 1 1.5-1.5h8a1.5 1.5 0 0 1 1.5 1.5v6A1.5 1.5 0 0 1 12 11H6.3l-2.8 2.4V11H4a1.5 1.5 0 0 1-1.5-1.5v-6Z",
    ))
}

/// BT Servant tab: a four-point sparkle with a smaller companion star.
#[must_use]
pub fn bt_servant_icon() -> AnyView {
    icon_svg((
        stroke_path(
            "M7.5 2.25L8.75 6.25L12.75 7.5L8.75 8.75L7.5 12.75L6.25 8.75L2.25 7.5L6.25 6.25Z",
        ),
        stroke_path("M12.75 2.25v2.5"),
        stroke_path("M11.5 3.5h2.5"),
    ))
}
