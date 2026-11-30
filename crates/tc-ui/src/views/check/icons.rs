//! Compact 14 px icons for the Check detail column.
//!
//! Built with `leptos::svg` and [`crate::ds::fixed`] rather than `view!` so tachys mounts the
//! `<svg>` directly without wrapping children in an extra `<g>`.

use leptos::prelude::*;
use leptos::svg;

use crate::ds::fixed;

fn icon_svg<C: IntoView + 'static>(children: C) -> AnyView {
    svg::svg()
        .add_any_attr(fixed(&[
            ("width", "14"),
            ("height", "14"),
            ("viewBox", "0 0 16 16"),
            ("fill", "none"),
            ("aria-hidden", "true"),
        ]))
        .child(children)
        .into_any()
}

/// Bookmark flag icon: filled pennant when active, outline when idle.
pub(super) fn bookmark_icon(filled: bool) -> AnyView {
    icon_svg((
        svg::path().add_any_attr(fixed(&[
            ("d", "M3.5 2.25v11.5"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.6"),
            ("stroke-linecap", "round"),
        ])),
        svg::path().add_any_attr(fixed(&[
            ("d", "M4 3h7.8l-1.5 2.75 1.5 2.75H4V3Z"),
            ("fill", if filled { "currentColor" } else { "none" }),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
            ("stroke-linejoin", "round"),
        ])),
    ))
}

/// Speech-bubble icon for check comments (never a pencil, which reads as editing the verse).
pub(super) fn comment_icon(filled: bool) -> AnyView {
    icon_svg(svg::path().add_any_attr(fixed(&[
        (
            "d",
            "M2.5 3.5a1.5 1.5 0 0 1 1.5-1.5h8a1.5 1.5 0 0 1 1.5 1.5v6A1.5 1.5 0 0 1 12 11H6.3l-2.8 2.4V11H4a1.5 1.5 0 0 1-1.5-1.5v-6Z",
        ),
        ("fill", if filled { "currentColor" } else { "none" }),
        ("fill-opacity", if filled { "0.18" } else { "0" }),
        ("stroke", "currentColor"),
        ("stroke-width", "1.5"),
        ("stroke-linejoin", "round"),
    ])))
}

/// Counter-clockwise clock arrow for the record History toggle.
pub(super) fn history_icon() -> AnyView {
    icon_svg((
        svg::path().add_any_attr(fixed(&[
            ("d", "M3 8a5 5 0 1 0 1.4-3.5L3 6"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
            ("stroke-linecap", "round"),
            ("stroke-linejoin", "round"),
        ])),
        svg::path().add_any_attr(fixed(&[
            ("d", "M3 2.8V6h3.2"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
            ("stroke-linecap", "round"),
            ("stroke-linejoin", "round"),
        ])),
        svg::path().add_any_attr(fixed(&[
            ("d", "M8 5.3V8l1.8 1.1"),
            ("stroke", "currentColor"),
            ("stroke-width", "1.5"),
            ("stroke-linecap", "round"),
        ])),
    ))
}
