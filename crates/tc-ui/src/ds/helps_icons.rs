//! The helps tabs' icons (#1052), drawn as the helps panel's toggles are (`views/panel_icons.rs`):
//! a 16 px grid, a 1.5 px line, the text color. A `Switcher` draws them when the tab names do not
//! fit one row; the name stays the tab's accessible name and tooltip.

use leptos::prelude::*;

use crate::ds::fixed;

fn glyph(paths: &[&'static str]) -> AnyView {
    use leptos::svg;
    svg::svg()
        .add_any_attr(fixed(&[
            ("width", "16"),
            ("height", "16"),
            ("viewBox", "0 0 16 16"),
            ("fill", "none"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
            ("stroke-linecap", "round"),
            ("stroke-linejoin", "round"),
            ("aria-hidden", "true"),
        ]))
        .child(
            paths
                .iter()
                .map(|d| svg::path().add_any_attr(fixed(&[("d", d)])))
                .collect_view(),
        )
        .into_any()
}

/// translationNotes: a page with lines.
pub fn notes_icon() -> AnyView {
    glyph(&[
        "M3.75 1.75h5.5l3 3v9.5h-8.5z",
        "M9.25 1.75v3h3",
        "M6 8h4",
        "M6 11h4",
    ])
}

/// translationWords: an open book.
pub fn words_icon() -> AnyView {
    glyph(&[
        "M8 4.25C6.5 3 4.5 2.75 1.75 3v9.5c2.75-.25 4.75 0 6.25 1.25 1.5-1.25 3.5-1.5 6.25-1.25V3C11.5 2.75 9.5 3 8 4.25z",
        "M8 4.25v9.5",
    ])
}

/// translationQuestions: a question mark in a circle.
pub fn questions_icon() -> AnyView {
    glyph(&[
        "M8 1.75a6.25 6.25 0 1 0 0 12.5 6.25 6.25 0 0 0 0-12.5z",
        "M6.25 6.25a1.75 1.75 0 1 1 2.6 1.55c-.5.3-.85.7-.85 1.25v.45",
        "M8 11.5v.01",
    ])
}

/// The simplified text (UST, GST, …): lines of text, the last one short.
pub fn simplified_icon() -> AnyView {
    glyph(&["M2.5 4h11", "M2.5 8h11", "M2.5 12h6.5"])
}

/// Comments: a speech bubble.
pub fn comments_icon() -> AnyView {
    glyph(&["M2.25 3.25h11.5v7.5H7.5l-3.25 2.5v-2.5h-2z"])
}

/// BT Servant (#1116): a spark, the assistant.
pub fn bt_servant_icon() -> AnyView {
    glyph(&[
        "M7 2.25l1.2 3.55 3.55 1.2-3.55 1.2L7 11.75 5.8 8.2 2.25 7l3.55-1.2z",
        "M12.25 10.25v3.5",
        "M10.5 12h3.5",
    ])
}
