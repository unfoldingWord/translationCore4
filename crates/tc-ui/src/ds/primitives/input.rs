//! Input.jsx: the box a value is typed or picked in. It is the box only: the label, the hint
//! and the error belong to the enclosing Field, which it reads through context.

use leptos::either::Either;
use leptos::ev::{self, CompositionEvent, FocusEvent, KeyboardEvent};
use leptos::prelude::*;
use leptos::tachys::html::element::Custom;
use wasm_bindgen::JsCast;

use super::field::use_field;
use crate::ds::{
    Attrs, Css, InputFrame, InputVariant, MaybeView, NativeInput, Size, Slot, Tag, element, live,
    spread,
};

/// A handler of a typing field's native event that outlives the view that made it: a card that
/// closes takes its focused field away, and the field's blur arrives after the card's own
/// reactive values are gone. A `Callback` would be gone with them.
pub type Handler<E> = std::sync::Arc<dyn Fn(E) + Send + Sync>;

/// What a typing field passes on from its native element, for a field a save machine owns.
#[derive(Clone, Default)]
pub struct FieldEvents {
    pub on_change: Option<Handler<web_sys::Event>>,
    pub on_key_down: Option<Handler<KeyboardEvent>>,
    pub on_focus: Option<Handler<FocusEvent>>,
    pub on_blur: Option<Handler<FocusEvent>>,
    pub on_composition_start: Option<Handler<CompositionEvent>>,
}

/// A handle to an Input's native element: its text as typed, its caret and its focus.
pub type FieldNode = NodeRef<Custom<Tag>>;

/// `node.value = v`, whatever it holds: how a field a save machine owns follows its signal.
fn write_value(el: &web_sys::HtmlElement, want: &str) {
    let _ = js_sys::Reflect::set(
        el,
        &wasm_bindgen::JsValue::from_str("value"),
        &wasm_bindgen::JsValue::from_str(want),
    );
}

/// `node.defaultValue = v` when it differs, as React's `updateWrapper` keeps a controlled
/// textarea's text in step with its value. The text a person typed stays: the textarea's value
/// no longer follows its text once it has been set.
fn set_default_text(el: &web_sys::HtmlElement, want: &str) {
    if let Some(area) = el.dyn_ref::<web_sys::HtmlTextAreaElement>()
        && area.default_value().ok().as_deref() != Some(want)
    {
        let _ = area.set_default_value(want);
    }
}

/// `node.value = v` when it differs, as React restores a controlled field.
fn set_value(el: &web_sys::HtmlElement, want: &str) {
    let key = wasm_bindgen::JsValue::from_str("value");
    let now = js_sys::Reflect::get(el, &key)
        .ok()
        .and_then(|v| v.as_string());
    if now.as_deref() != Some(want) {
        let _ = js_sys::Reflect::set(el, &key, &wasm_bindgen::JsValue::from_str(want));
    }
}

fn by_size(size: Size, sm: &'static str, md: &'static str, lg: &'static str) -> &'static str {
    match size {
        Size::Sm => sm,
        Size::Md => md,
        Size::Lg => lg,
    }
}

/// Wraps a native input, textarea or select, keeps the height ladder, and takes a glyph at
/// either end. `value` makes it controlled (React's `value`): what is typed reaches
/// `on_change`, and the field shows `value` again unless the owner changed it.
#[component]
pub fn Input(
    #[prop(optional, into)] tag: Option<NativeInput>,
    #[prop(optional)] variant: InputVariant,
    /// Unset means the enclosing Field's, else md.
    #[prop(optional)]
    size: Option<Size>,
    #[prop(optional)] leading: Option<Slot>,
    /// Drawn only while it returns a view.
    #[prop(optional)]
    trailing: Option<MaybeView>,
    #[prop(default = 3)] rows: u32,
    #[prop(optional, into)] invalid: MaybeProp<bool>,
    #[prop(optional, into)] disabled: MaybeProp<bool>,
    #[prop(optional, into)] value: Option<Signal<String>>,
    /// The value of a field a save machine owns (AD37): the element takes it each time the
    /// signal is written, and is never written back on input, so what a person types stays as
    /// typed until the machine says otherwise. Not with `value`.
    #[prop(optional, into)]
    shown: Option<Signal<String>>,
    #[prop(optional, into)] default_value: Option<String>,
    #[prop(optional, into)] placeholder: MaybeProp<String>,
    #[prop(optional, into)] read_only: MaybeProp<bool>,
    #[prop(optional)] frame: InputFrame,
    #[prop(optional)] on_change: Option<Callback<web_sys::Event>>,
    #[prop(optional)] on_key_down: Option<Callback<KeyboardEvent>>,
    #[prop(optional)] on_blur: Option<Callback<FocusEvent>>,
    /// The events of a field a save machine owns, after the callbacks above.
    #[prop(optional)]
    events: FieldEvents,
    /// The caller's handle to the native element.
    #[prop(optional)]
    node_ref: Option<FieldNode>,
    /// The outer box's style.
    #[prop(optional)]
    style: Css,
    /// The native element's style.
    #[prop(optional)]
    input_style: Css,
    /// Extra attributes of the native element.
    #[prop(optional)]
    attrs: Attrs,
    /// Attributes of the native element that change while it has the focus (`aria-expanded`,
    /// `aria-activedescendant`).
    #[prop(optional)]
    live_attrs: Vec<(&'static str, Signal<Option<String>>)>,
    /// A select's options.
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let tag = tag.unwrap_or_default();
    let f = use_field();
    let sz = size
        .or_else(|| f.as_ref().map(|f| f.size))
        .unwrap_or(Size::Md);
    let f_invalid = f.as_ref().map(|f| f.invalid);
    let f_disabled = f.as_ref().and_then(|f| f.disabled);
    let invalid = move || invalid.get().or(f_invalid).unwrap_or(false);
    let disabled = move || disabled.get().or(f_disabled).unwrap_or(false);
    let multiline = tag == NativeInput::Textarea;
    let scripture = variant == InputVariant::Scripture;

    let outer = move || {
        let off = disabled();
        css! {
            "box-sizing": "border-box",
            "display": "flex",
            "align-items": if multiline { "stretch" } else { "center" },
            "gap": 8,
            "background": if off { "var(--disabled-bg)" } else if scripture { "var(--surface-app)" } else { "#fff" },
            "border": format!("var(--stroke) solid {}", if invalid() { "var(--tc-invalid)" } else { "var(--line-strong)" }),
            "border-radius": "var(--radius-input)",
            "padding-inline": by_size(sz, "var(--field-px-sm)", "var(--field-px-md)", "var(--field-px-lg)"),
            "height": (!multiline).then(|| by_size(sz, "var(--control-h-sm)", "var(--control-h-md)", "var(--control-h-lg)")),
            "padding-block": if multiline { 10 } else { 0 },
        }
        .merge(&style)
        .to_style()
    };
    let bare = frame == InputFrame::Bare;
    let native_style = move || {
        if bare {
            return input_style.to_style();
        }
        css! {
            "flex": 1,
            "min-width": 0,
            "width": "100%",
            "border": 0,
            "outline": "none",
            "background": "transparent",
            "padding": 0,
            "margin": 0,
            "appearance": (tag != NativeInput::Select).then_some("none"),
            "font-family": if scripture { "var(--font-scripture)" } else { "var(--font-ui)" },
            "font-size": if scripture { "var(--fs-verse-lg)" } else { by_size(sz, "var(--fs-ui-sm)", "var(--fs-ui-md)", "var(--fs-ui-md)") },
            "line-height": if scripture { "var(--lh-verse-lg)" } else { "var(--lh-ui)" },
            "color": if scripture { "var(--text-scripture)" } else { "var(--fg)" },
            "resize": multiline.then_some("vertical"),
            "cursor": disabled().then_some("default"),
        }
        .merge(&input_style)
        .to_style()
    };

    // React writes a text field's initial value as its `value` attribute and a textarea's as
    // its text; a controlled field keeps both the attribute (a textarea's text, unless a
    // `default_value` is given) and the property in step.
    let follows_text = multiline && default_value.is_none();
    let initial = value.map(|v| v.get_untracked()).or(default_value);
    let text = multiline.then(|| initial.clone()).flatten();
    let value_attr = move || {
        if multiline || shown.is_some() {
            None
        } else {
            value.map(|v| v.get()).or_else(|| initial.clone())
        }
    };
    let node = node_ref.unwrap_or_default();
    if let Some(shown) = shown {
        Effect::new(move |_| {
            let want = shown.get();
            if let Some(el) = node.get() {
                write_value(&el, &want);
            }
        });
    }
    if let Some(v) = value {
        Effect::new(move |_| {
            let want = v.get();
            if let Some(el) = node.get() {
                set_value(&el, &want);
                if follows_text {
                    set_default_text(&el, &want);
                }
            }
        });
    }
    let FieldEvents {
        on_change: on_field_change,
        on_key_down: on_key,
        on_focus,
        on_blur: on_field_blur,
        on_composition_start,
    } = events;
    let native = element(tag.as_str())
        .node_ref(node)
        .attr("id", f.as_ref().map(|f| f.id.clone()))
        .attr("name", f.as_ref().and_then(|f| f.name.clone()))
        .attr("rows", multiline.then(|| rows.to_string()))
        .attr("disabled", disabled)
        .attr("readonly", move || read_only.get().unwrap_or(false))
        .attr(
            "aria-describedby",
            f.as_ref().and_then(|f| f.described_by.clone()),
        )
        .attr("aria-invalid", move || invalid().then_some("true"))
        .attr("style", native_style)
        .attr("placeholder", move || placeholder.get())
        .attr("value", value_attr)
        .add_any_attr(spread(&attrs))
        .add_any_attr(live(live_attrs))
        .on(ev::input, move |e| {
            let el = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok());
            if let Some(cb) = on_change {
                cb.run(e.clone());
            }
            if let Some(handler) = &on_field_change {
                handler(e);
            }
            if let (Some(v), Some(el)) = (value, el) {
                set_value(&el, &v.get_untracked());
            }
        })
        .on(ev::keydown, move |e| {
            if let Some(cb) = on_key_down {
                cb.run(e.clone());
            }
            if let Some(handler) = &on_key {
                handler(e);
            }
        })
        .on(ev::focus, move |e| {
            if let Some(handler) = &on_focus {
                handler(e);
            }
        })
        .on(ev::blur, move |e| {
            if let Some(cb) = on_blur {
                cb.run(e.clone());
            }
            if let Some(handler) = &on_field_blur {
                handler(e);
            }
        })
        .on(ev::compositionstart, move |e| {
            if let Some(handler) = &on_composition_start {
                handler(e);
            }
        })
        .child(text)
        .child(children.map(|c| c()));

    if bare {
        return Either::Left(native);
    }
    let leading = leading.map(|l| {
        view! { <span aria-hidden="true" style="display: flex; flex: none; color: var(--fg-muted);">{l()}</span> }
    });
    let trailing = move || {
        trailing
            .as_ref()
            .and_then(|t| t())
            .map(|t| view! { <span style="display: flex; flex: none;">{t}</span> })
    };
    Either::Right(view! {
        <div data-i=move || (!disabled()).then_some("field") aria-invalid=move || invalid().then_some("true") style=outer>
            {leading}
            {native}
            {trailing}
        </div>
    })
}
