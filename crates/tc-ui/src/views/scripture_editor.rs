//! The scripture editor (#1167): the field a translator types scripture into, in the verse
//! card, the section card and a story's frame, title and reference. Its text is scripture, so a
//! new line and a Tab mean what its [`ScriptureFormat`] says, and it reads in the look of the
//! project's text (#1166): its direction, its language tag and the face of its script.

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::typed_field::{FocusOnOpen, Hooks, Leaving, Locked, TypedField, Typing, hook};
use crate::app::typed::{KeyAct, Pressed, ScriptureFormat};
use crate::ds::{InputFrame, ScriptureLook, TextArea, TextLine};

/// Puts the typed text in the form it is stored in, where the format tidies before a save, so
/// the stored text is what the card shows when it closes (tC4's `blurStoryUnit`).
pub fn tidy(field: &TypedField, format: &ScriptureFormat, typed: &str) {
    if let Some(stored) = format.stored(typed).filter(|stored| stored != typed) {
        field.replace(&stored);
    }
}

/// The caret's line one level in or out: the element takes the new text and the caret
/// together, before any signal writes the same text again. The new text, when it changed.
fn indent(node: crate::ds::FieldNode, format: &ScriptureFormat, delta: i32) -> Option<String> {
    let el = node.try_get_untracked()??;
    let area = el.dyn_ref::<web_sys::HtmlTextAreaElement>()?;
    let caret = area.selection_start().ok().flatten().unwrap_or(0) as usize;
    let now = area.value();
    let (next, at) = format.indent(&now, caret, delta)?;
    if next == now {
        return None;
    }
    area.set_value(&next);
    let at = u32::try_from(at).unwrap_or(0);
    let _ = area.set_selection_range(at, at);
    Some(next)
}

#[component]
pub fn ScriptureEditor(
    field: TypedField,
    format: ScriptureFormat,
    look: ScriptureLook,
    /// The accessible name.
    #[prop(into)]
    label: String,
    #[prop(into)] placeholder: String,
    #[prop(optional)] locked: Locked,
    #[prop(optional)] focus: FocusOnOpen,
    /// The card's own copy of the text, where it has one (the section card reads it in Place):
    /// the editor shows it, and writes every input and every Tab to it.
    #[prop(optional)]
    mirror: Option<RwSignal<String>>,
    /// Escape, outside a composition.
    #[prop(optional)]
    on_escape: Option<Callback<()>>,
    /// The focus left the field, after its text was tidied.
    #[prop(optional)]
    on_leave: Option<Callback<()>>,
) -> impl IntoView {
    field.focus_on_open(focus);
    let before_input = mirror.map(|mirror| {
        hook(move |text: String| {
            mirror.try_set(text);
            Typing::Take
        })
    });
    let before_blur = {
        let (field, format) = (field.clone(), format.clone());
        hook(move |typed: String| {
            tidy(&field, &format, &typed);
            if let Some(leave) = on_leave {
                leave.try_run(());
            }
            Leaving::Blur
        })
    };
    let on_key = {
        let (field, format) = (field.clone(), format.clone());
        hook(move |event: KeyboardEvent| {
            if event.key() == "Escape"
                && !event.is_composing()
                && let Some(escape) = on_escape
            {
                escape.try_run(());
                return;
            }
            let pressed = Pressed::of(&event.key(), event.shift_key(), event.is_composing());
            match format.key(pressed, locked.typeable()) {
                KeyAct::Pass => {}
                KeyAct::Hold => event.prevent_default(),
                KeyAct::Indent(delta) => {
                    event.prevent_default();
                    if let Some(next) = indent(field.node(), &format, delta) {
                        if let Some(mirror) = mirror {
                            mirror.try_set(next.clone());
                        }
                        field.write(&next);
                    }
                }
            }
        })
    };
    let events = field.events(Hooks {
        before_input,
        before_blur: Some(before_blur),
        on_key: Some(on_key),
    });
    let mut style = crate::css! {
        "width": "100%",
        "box-sizing": "border-box",
        "border": 0,
        "outline": "none",
        "resize": "vertical",
        "background": "transparent",
    };
    if format.draws_tabs() {
        style.set("tab-size", "2ch");
    } else {
        style.set("margin", 0);
        style.set("white-space", "pre-wrap");
    }
    let shown: Signal<String> = match mirror {
        Some(mirror) => mirror.into(),
        None => {
            let shown = field.shown();
            Signal::derive(move || shown.get())
        }
    };
    // The verse and section cards hold their opening text as the element's own text, as
    // tC4's cards do, so the caret starts before it; a story's text is set on an empty
    // element, which leaves the caret after it.
    let opening = format.draws_tabs().then(|| shown.get_untracked());
    if format.multiline() {
        view! {
            <TextArea
                frame=InputFrame::Bare
                name=label
                look=look
                step=format.step()
                shown=shown
                default_value=opening
                placeholder=placeholder
                read_only=locked.read_only()
                disabled=locked.disabled()
                events=events
                node_ref=field.node()
                input_style=style
            />
        }
        .into_any()
    } else {
        view! {
            <TextLine
                name=label
                look=look
                step=format.step()
                shown=shown
                placeholder=placeholder
                disabled=locked.disabled()
                events=events
                node_ref=field.node()
                input_style=style
            />
        }
        .into_any()
    }
}
