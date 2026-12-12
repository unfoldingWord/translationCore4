//! tC4's `components/translation`: ScripturePassage, VerseMarker, WordChip, and the pieces
//! every screen draws scripture text with (#1166).

use leptos::ev::{KeyboardEvent, PointerEvent};
use leptos::prelude::*;

use crate::css::{CssValue, js_number};
use crate::ds::{Attrs, ChipState, Css, MarkerState, Size, spread};
use crate::text::runs;

mod look;
mod text;

pub use look::{
    Original, PhraseDir, ScriptureLook, ScriptureStep, ScriptureTone, first_with_letters,
    scripture_family_plain, scripture_plain_css,
};
pub use text::{Lit, Paragraph, ScriptureRef, ScriptureText, VerseNumber};

/// One verse of a ScripturePassage.
#[derive(Debug, Clone, PartialEq)]
pub struct Verse {
    pub n: String,
    pub text: String,
}

/// ScripturePassage.jsx: continuous scripture prose, built from the scripture pieces. Verses
/// run on; a highlight marks each contiguous run of a phrase's words. Size and leading travel
/// together as a step; `size` is an escape hatch that breaks the pairing.
#[component]
pub fn ScripturePassage(
    look: ScriptureLook,
    #[prop(optional)] verses: Vec<Verse>,
    #[prop(default = Size::Lg)] step: Size,
    #[prop(optional, into)] size: Option<CssValue>,
    /// Phrases to mark.
    #[prop(optional)]
    highlight: Vec<String>,
    #[prop(optional)] style: Css,
) -> impl IntoView {
    let step = match step {
        Size::Lg => ScriptureStep::Lg,
        Size::Md => ScriptureStep::Md,
        Size::Sm => ScriptureStep::Sm,
    };
    let phrases: Vec<String> = highlight.into_iter().filter(|p| !p.is_empty()).collect();
    let mut s = Css::new();
    // A size of the caller's replaces the step's; with none the step's stays.
    if let Some(size) = size {
        s.set("font-size", size);
    }
    s.set("margin", "0 0 10px");
    s.extend(&style);
    let mark = css! {
        "border-radius": "var(--radius-xs)",
        "padding": "0 .08em",
        "background": "var(--tc-highlight-soft)",
        "color": "var(--uw-ocean)",
        "box-decoration-break": "clone",
        "-webkit-box-decoration-break": "clone",
        "transition": "background var(--dur-hover) var(--ease-standard)",
    }
    .to_style();
    let body = verses
        .into_iter()
        .map(|v| {
            let words: Vec<&str> = v.text.split_whitespace().collect();
            let segs = if phrases.is_empty() {
                vec![crate::text::Run {
                    on: false,
                    text: words.join(" "),
                }]
            } else {
                runs(&words, &phrases)
            };
            // Real spaces between segments, inline rather than inline-block, so the line breaker
            // sets and compresses the gaps itself; unmarked runs carry no box.
            let segs = segs
                .into_iter()
                .enumerate()
                .map(|(i, seg)| {
                    let space = (i > 0).then_some(" ");
                    let text = if seg.on {
                        view! { <span style=mark.clone()>{seg.text}</span> }.into_any()
                    } else {
                        seg.text.into_any()
                    };
                    view! { {space} {text} }
                })
                .collect_view();
            view! {
                <VerseNumber n=v.n />
                {segs}
                " "
            }
        })
        .collect_view();
    view! { <ScriptureText look=look step=step style=s>{body}</ScriptureText> }
}

const PIN: &str = "M320 64C214 64 128 148.4 128 252.6C128 371.9 248.2 514.9 298.4 569.4C310.2 582.2 329.8 582.2 341.6 569.4C391.8 514.9 512 371.9 512 252.6C512 148.4 426 64 320 64z";

/// VerseMarker.jsx: the draggable verse-boundary handle, a Kindle pin with the verse number in
/// its head. 32 px gives a 24×32 target, WCAG 2.5.8 AA and no larger, because the pin sits
/// among words that are targets themselves.
#[component]
pub fn VerseMarker(
    n: u32,
    #[prop(default = 32.0)] size: f64,
    #[prop(optional)] state: MarkerState,
    #[prop(optional)] on_pick_up: Option<Callback<web_sys::Event>>,
    /// The release of a press on the marker (tC4 passes `onPointerUp` on to the span): the ghost
    /// a held pin leaves where it may land takes the drop with it.
    #[prop(optional)]
    on_pointer_up: Option<Callback<PointerEvent>>,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] style: Css,
    #[prop(optional)] attrs: Attrs,
) -> impl IntoView {
    let dragging = state == MarkerState::Dragging;
    let w = (size * 0.741 + 0.5).floor();
    let digits = n.to_string().len();
    let label = label.unwrap_or_else(|| format!("Move where verse {n} begins"));
    let s = css! {
        "display": "inline-flex",
        "width": w,
        "height": size,
        "vertical-align": "text-bottom",
        "cursor": if dragging { "grabbing" } else { "grab" },
        "flex": "none",
        "filter": if dragging { "drop-shadow(0 6px 10px rgba(1,66,99,.28))" } else { "drop-shadow(0 1px 2px rgba(1,66,99,.18))" },
        "transition": "filter var(--dur-hover) var(--ease-standard)",
    }
    .merge(&style);
    let font_size = match digits {
        1 => 250,
        2 => 205,
        3 => 160,
        _ => 140,
    };
    view! {
        <span
            role="button"
            tabindex="0"
            aria-label=label
            on:pointerdown=move |e: PointerEvent| {
                e.prevent_default();
                if let Some(cb) = on_pick_up {
                    cb.run(e.into());
                }
            }
            on:pointerup=move |e: PointerEvent| {
                if let Some(cb) = on_pointer_up {
                    cb.run(e);
                }
            }
            on:keydown=move |e: KeyboardEvent| {
                if e.key() == "Enter" || e.key() == " " {
                    e.prevent_default();
                    if let Some(cb) = on_pick_up {
                        cb.run(e.into());
                    }
                }
            }
            style=s.to_style()
            {..spread(&attrs)}
        >
            <svg viewBox="128 64 384 518" width=js_number(w) height=js_number(size) aria-hidden="true" style="display: block; overflow: visible;">
                <path d=PIN fill="var(--uw-kindle)" stroke="var(--tc-warn-text)" stroke-width="1.5" vector-effect="non-scaling-stroke"></path>
                <text
                    x="320"
                    y="252.6"
                    text-anchor="middle"
                    dominant-baseline="central"
                    fill="var(--uw-ink)"
                    font-family="var(--font-ui)"
                    font-weight="900"
                    font-size=font_size.to_string()
                >
                    {n.to_string()}
                </text>
            </svg>
        </span>
    }
}

/// WordChip.jsx: a draggable word token in the alignment editor, a word of the text `look`
/// describes.
#[component]
pub fn WordChip(
    look: ScriptureLook,
    #[prop(optional)] state: ChipState,
    #[prop(optional)] style: Css,
    #[prop(optional)] attrs: Attrs,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let placed = state == ChipState::Placed;
    let chip = match state {
        ChipState::Default | ChipState::Placed => css! {
            "background": "#fff",
            "color": "var(--text-scripture)",
            "border": "var(--stroke) solid var(--border-input)",
            "box-shadow": "var(--shadow-chip)",
        },
        ChipState::Selected => css! {
            "background": "var(--accent)",
            "color": "#fff",
            "border": "var(--stroke) solid var(--accent)",
            "box-shadow": "var(--shadow-focus)",
        },
        ChipState::Suggested => css! {
            "background": "var(--tc-suggest-bg)",
            "color": "var(--tc-suggest-fg)",
            "border": "var(--stroke-selected) dashed var(--accent)",
            "box-shadow": "none",
        },
    };
    let s = look
        .face()
        .merge(&css! {
            "font-size": if placed { "var(--fs-ui-md)" } else { "var(--fs-body)" },
            "line-height": 1.2,
            "border-radius": if placed { "var(--radius-chip)" } else { "var(--radius-sm)" },
            "padding": if placed { "3px 9px" } else { "5px 11px" },
            "cursor": "pointer",
            "white-space": "nowrap",
            "display": "inline-flex",
            "align-items": "center",
            "gap": 5,
        })
        .merge(&chip)
        .merge(&style);
    view! {
        <span draggable="true" dir=look.dir_attr() lang=look.lang().map(str::to_owned) style=s.to_style() {..spread(&attrs)}>
            {children.map(|c| c())}
        </span>
    }
}
