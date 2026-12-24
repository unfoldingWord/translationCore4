//! The pieces every screen draws scripture text with (#1166): the element that carries a look,
//! a paragraph of it, the verse number and the lit words.

use leptos::prelude::*;

use crate::ds::{Attrs, Css, ScriptureLook, ScriptureStep, ScriptureTone, Tag, element, spread};

/// A handle to a [`ScriptureText`]'s element.
pub type ScriptureRef = NodeRef<leptos::html::Custom<Tag>>;

/// The inline style of a scripture element: the look's, then what the caller adds.
fn text_style(
    look: &ScriptureLook,
    step: ScriptureStep,
    tone: ScriptureTone,
    pre_wrap: bool,
    indent: u8,
    extra: &Css,
) -> String {
    let mut s = look.css(step, tone);
    if pre_wrap {
        s.set("white-space", "pre-wrap");
    }
    match indent {
        1 => s.set("padding-inline-start", "1.5em"),
        2 => s.set("padding-inline-start", "3em"),
        _ => {}
    }
    s.extend(extra);
    s.to_style()
}

/// The element that carries a scripture text: its `dir`, its `lang`, the face of its script
/// with its size adjustment, and `text-align: start`, all from one look
/// (INV-SCRIPTURE-TEXT-HAS-ONE-LOOK). `tag` is `p` unless given; the children are the caller's,
/// and so are the event handlers and live attributes it puts on the component.
/// One owner: draw scripture text: its face, direction and language (Bible text, verse, passage, source text, gateway Bible, Hebrew, Greek, Arabic, font)
#[component]
pub fn ScriptureText(
    look: ScriptureLook,
    #[prop(default = "p".into(), into)] tag: Tag,
    #[prop(optional)] step: ScriptureStep,
    #[prop(optional)] tone: ScriptureTone,
    /// Keep the text's own line breaks and spaces.
    #[prop(optional)]
    pre_wrap: bool,
    /// May follow state, on the same node.
    #[prop(optional, into)]
    style: Signal<Css>,
    #[prop(optional)] attrs: Attrs,
    /// A handle to the element, for a caller that focuses or measures it.
    #[prop(optional)]
    node_ref: Option<ScriptureRef>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let (dir, lang) = (look.dir_attr(), look.lang().map(str::to_owned));
    let s = move || style.with(|extra| text_style(&look, step, tone, pre_wrap, 0, extra));
    element(tag)
        .node_ref(node_ref.unwrap_or_default())
        .attr("dir", dir)
        .attr("lang", lang)
        .attr("style", s)
        .add_any_attr(spread(&attrs))
        .child(children.map(|c| c()))
}

/// One paragraph of scripture with its poetry indent: `level` 1 and 2 are the two poetry
/// levels, anything else is none. Which verses make a paragraph is the caller's rule.
#[component]
pub fn Paragraph(
    look: ScriptureLook,
    #[prop(optional)] level: u8,
    #[prop(optional)] step: ScriptureStep,
    #[prop(optional)] tone: ScriptureTone,
    #[prop(optional)] style: Css,
    #[prop(optional)] attrs: Attrs,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let (dir, lang) = (look.dir_attr(), look.lang().map(str::to_owned));
    let s = text_style(&look, step, tone, false, level, &style);
    element("p")
        .attr("dir", dir)
        .attr("lang", lang)
        .attr("style", s)
        .add_any_attr(spread(&attrs))
        .child(children.map(|c| c()))
}

/// The raised verse number before a verse's words: a key, a bridge (`4-5`) or the label of
/// another numbering. `title` is what the number says when it stands for more than itself.
#[component]
pub fn VerseNumber(
    #[prop(into)] n: String,
    #[prop(optional, into)] title: Option<String>,
) -> impl IntoView {
    let style = css! {
        "font-size": "var(--fs-label)",
        "letter-spacing": "var(--track-11)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-tertiary)",
        "margin-inline-end": 3,
        "vertical-align": "super",
    }
    .to_style();
    view! { <sup title=title style=style>{n}</sup> }
}

/// A verse's tokens with the lit ones in a `<mark>` (tC4's `UltPane` highlight). `lit` holds
/// the indexes of the lit tokens; `mark` is the test id each mark carries.
#[component]
pub fn Lit(tokens: Vec<String>, lit: Vec<usize>, mark: &'static str) -> impl IntoView {
    let style = css! {
        "background": "var(--tc-highlight-soft)",
        "color": "var(--text-heading)",
        "border-radius": "var(--radius-xs)",
        "padding": "0 .06em",
    }
    .to_style();
    tokens
        .into_iter()
        .enumerate()
        .map(|(i, token)| {
            if lit.contains(&i) {
                view! { <mark data-testid=mark style=style.clone()>{token}</mark> }.into_any()
            } else {
                token.into_any()
            }
        })
        .collect_view()
}
