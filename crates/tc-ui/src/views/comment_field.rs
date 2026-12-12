//! The comment field (#1167): the field a translator types a comment into, in Understand's
//! comment box and Check's comment editor. Its text is plain: Enter is a new line, Tab moves
//! to the next control and nothing is read as a marker, so it has no format and takes no key
//! rule. A comment is not the project's scripture: it keeps the face and direction it has
//! today (#1178 lists that for the owner).

use leptos::prelude::*;

use super::typed_field::{FocusOnOpen, Hooks, Locked, TypedField};
use crate::attrs::Attrs;
use crate::ds::{InputFrame, ScriptureStep, ScriptureTone, TextArea, scripture_plain_css};

/// Where the comment is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentLook {
    /// Understand's box: the Latin scripture face, in the direction of the project.
    Passage { dir: &'static str },
    /// Check's editor: the interface face, in the direction of what is typed.
    Check,
}

#[component]
pub fn CommentField(
    field: TypedField,
    look: CommentLook,
    /// The accessible name.
    #[prop(into)]
    name: String,
    #[prop(into)] placeholder: String,
    #[prop(optional)] locked: Locked,
    #[prop(optional)] focus: FocusOnOpen,
    #[prop(optional)] hooks: Hooks,
) -> impl IntoView {
    field.focus_on_open(focus);
    let boxed = crate::css! {
        "width": "100%",
        "box-sizing": "border-box",
        "border": "var(--stroke) solid var(--border-input)",
        "border-radius": "var(--radius-md)",
        "resize": "vertical",
    };
    let (dir, style, attrs) = match look {
        CommentLook::Passage { dir } => (
            dir,
            scripture_plain_css(ScriptureStep::Verse, ScriptureTone::Scripture)
                .merge(&boxed)
                .merge(&crate::css! {
                    "margin-top": 4,
                    "padding": "11px 13px",
                    "outline": "none",
                    "background": "var(--surface-app)",
                }),
            Attrs::from([("data-i", "field")]),
        ),
        CommentLook::Check => (
            "auto",
            boxed.merge(&crate::css! {
                "margin-top": 8,
                "padding": "10px 12px",
                "font-family": "inherit",
                "font-size": "var(--fs-ui-md)",
                "line-height": "var(--lh-body)",
                "color": "var(--text-body)",
                "background": "var(--surface-card)",
            }),
            Attrs::from([("data-testid", "comment-text")]),
        ),
    };
    let shown = field.shown();
    let opening = shown.get_untracked();
    view! {
        <TextArea
            frame=InputFrame::Bare
            name=name
            dir=dir
            shown=Signal::derive(move || shown.get())
            default_value=opening
            placeholder=placeholder
            read_only=locked.read_only()
            disabled=locked.disabled()
            events=field.events(hooks)
            node_ref=field.node()
            input_style=style
            attrs=attrs
        />
    }
}
