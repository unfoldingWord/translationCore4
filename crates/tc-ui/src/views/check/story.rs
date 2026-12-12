//! A story check's source text (unit B7; tC4 `StoryPane`): the gateway story's frame, with the
//! quote's words lit. The rest of a story check's detail is a book's (`super::detail`, C4).

use leptos::prelude::*;
use tc_api::check::StoryPane;

use crate::ds::{Overline, ScriptureLook};
use crate::i18n::{keys, t};

/// The compare card's gateway story card (tC4 `StoryPane`, `sourceCardStyle` since #762).
pub(super) fn story_pane(pane: &StoryPane) -> AnyView {
    let body = match pane {
        StoryPane::Text {
            tokens,
            lit,
            dir,
            lang,
        } => {
            // The gateway story reads in its own direction, language and face (#1166).
            let sample = tokens
                .iter()
                .find(|t| t.chars().any(char::is_alphabetic))
                .map_or("", String::as_str);
            super::detail::source_text(
                ScriptureLook::of(*dir, lang.as_deref(), sample),
                tokens,
                lit,
                true,
                "story-pane-text",
                "story-hl",
            )
        }
        StoryPane::Missing => {
            let style = crate::css! {
                "font-size": "var(--fs-ui-sm)",
                "color": "var(--uw-haze)",
                "font-style": "italic",
                "margin": "8px 0 0",
            };
            view! { <p style=style.to_style()>{t(keys::story_draft::SOURCE_MISSING, &[])}</p> }
                .into_any()
        }
    };
    view! {
        <div data-testid="story-pane" style=super::detail::source_card().to_style()>
            <Overline tone=crate::ds::OverlineTone::Muted>{t(keys::check::GATEWAY_STORY_LABEL, &[])}</Overline>
            {body}
        </div>
    }
    .into_any()
}
