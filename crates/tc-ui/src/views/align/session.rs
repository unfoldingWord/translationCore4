//! tC4's `Align` (embedded): the header, the lens bar, the reference band, the suggestions
//! row, the word bank, the cards and the marking row of one open verse, or why there is none.

use leptos::prelude::*;
use tc_api::align::{
    AlignEdit, AlignerView, Blocked, Card, Freshness, SuggestStatus, Testament, Word,
};
use tc_api::shown::Direction;
use tc_core::BookId;
use wasm_bindgen::JsCast;

use crate::app::align::{
    Drag, Lens, armed, bank_click, bank_key, card_key_places, drop_on_bank, drop_on_card,
    effective_lens, nav, occurrence, occurrence_name,
};
use crate::app::understand::bible_name;
use crate::app::web::align::{Rail, Screen};
use crate::app::web::{Actions, AppState, WriteCap};
use crate::attrs::Attrs;
use crate::css::Css;
use crate::ds::{
    Button, ButtonVariant, Callout, CalloutTone, ChipState, Overline, OverlineTone, ScriptureLook,
    ScriptureStep, ScriptureText, ScriptureTone, Size, WordChip, scripture_family_plain,
};
use crate::i18n::{book_name, keys, t, t_dyn};
use crate::views::item_nav::{Which, item_nav_button};

/// What is on the screen where the aligner goes: loading, a failure with a Retry, why there is
/// nothing to align, or the verse (tC4's `Align` and `AlignBlocked`).
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Loading,
    Failed(String),
    Blocked(Blocked),
    Ready,
}

/// What is on the screen where the aligner goes: loading, a failure with a Retry, why there is
/// nothing to align, or the verse (tC4's `Align` and `AlignBlocked`).
pub fn align_session(s: &AppState, actions: &Actions, book: BookId) -> impl IntoView + use<> {
    let question = leave_question(s, actions);
    let clear = clear_question(s, actions, book);
    let (s, actions) = (s.clone(), actions.clone());
    // Through a Memo, so that the verse redraws when the cap changes, not on every read of the
    // open sessions (a drag in progress or the focus would go with it).
    let cap = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.write_cap())
    };
    let read_only = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.read_only_words())
    };
    let read_only = move || {
        read_only.get().map(|text| view! {
            <Callout tone=CalloutTone::Warn attrs=Attrs::from([("data-testid", "align-read-only")])>
                {text}
            </Callout>
        })
    };
    let error = s.a.edit_error.clone();
    let notice = move || {
        error.get().map(|message| view! {
        <Callout tone=CalloutTone::Warn attrs=Attrs::from([("role", "alert"), ("data-testid", "align-edit-error")])>
            {message}
        </Callout>
    })
    };
    let shown = {
        let screen = s.a.screen.clone();
        Memo::new(move |_| {
            screen.with(|screen| match screen {
                Screen::Loading | Screen::Closing => Shown::Loading,
                Screen::Failed(reason) => Shown::Failed(reason.clone()),
                Screen::Blocked(why) => Shown::Blocked(*why),
                Screen::Ready(_) | Screen::Switching(_) => Shown::Ready,
            })
        })
    };
    let screen = move || match shown.get() {
        Shown::Loading => {
            let style = crate::css! {
                "font-size": "var(--fs-ui-md)",
                "color": "var(--text-tertiary)",
            };
            view! { <p style=style.to_style()>{t(keys::align::LOADING, &[])}</p> }.into_any()
        }
        Shown::Failed(reason) => failed(&actions, reason),
        Shown::Blocked(why) => blocked(why, book),
        Shown::Ready => ready_session(&s, &actions, cap, book),
    };
    (read_only, notice, screen, question, clear).into_any()
}

/// Home's question when a click cannot be saved (owner ruling ALIGN-LEAVE). Escape stays.
fn leave_question(s: &AppState, actions: &Actions) -> impl IntoView + use<> {
    let asking = s.a.leave_ask.clone();
    let (stay, go) = (actions.clone(), actions.clone());
    crate::ds::ConfirmDialog(crate::ds::ConfirmDialogProps {
        open: Signal::derive(move || asking.get()),
        title: t(keys::align::leave::TITLE, &[]),
        description: Some(t(keys::align::leave::BODY, &[])),
        consequence: None,
        confirm_label: Some(t(keys::align::leave::LEAVE, &[])),
        cancel_label: Some(t(keys::align::leave::STAY, &[])),
        destructive: true,
        on_confirm: Some(Callback::new(move |()| go.answer_align_leave(true))),
        on_cancel: Some(Callback::new(move |()| stay.answer_align_leave(false))),
    })
}

/// Clear alignments' question (#758): it names the verse and how many words go back to the
/// bank. Only its Clear alignments changes the verse; Escape and Cancel close it.
fn clear_question(s: &AppState, actions: &Actions, book: BookId) -> impl IntoView + use<> {
    let (asked, screen) = (s.a.clear_ask.clone(), s.a.screen.clone());
    // Through a Memo, so that a save of the verse does not draw the question again.
    let shown = Memo::new(move |_| {
        let aligner = asked.get()?;
        screen.with(|screen| match screen {
            Screen::Ready(view) if view.aligner == aligner => {
                Some((view.place.label(), view.placed))
            }
            _ => None,
        })
    });
    let (asked, actions) = (s.a.clear_ask.clone(), actions.clone());
    move || {
        let (place, placed) = shown.get()?;
        let verse = t(
            keys::align::REF,
            &[("book", &book_name(book)), ("ref", &place)],
        );
        let body = match placed {
            1 => t(keys::align::clear::BODY_ONE, &[]),
            n => t(keys::align::clear::BODY, &[("n", &n.to_string())]),
        };
        let (cancel, confirm, actions) = (asked.clone(), asked.clone(), actions.clone());
        Some(crate::ds::ConfirmDialog(crate::ds::ConfirmDialogProps {
            open: Signal::derive(|| true),
            title: t(keys::align::clear::TITLE, &[("verse", &verse)]),
            description: Some(body),
            consequence: None,
            confirm_label: Some(t(keys::align::clear::BUTTON, &[])),
            cancel_label: Some(t(keys::align::clear::CANCEL, &[])),
            destructive: true,
            on_confirm: Some(Callback::new(move |()| {
                confirm.set(None);
                if let Some(cap) = actions.write_cap() {
                    actions.align_edit(cap, AlignEdit::Clear);
                }
            })),
            on_cancel: Some(Callback::new(move |()| cancel.set(None))),
        }))
    }
}

fn notice_box() -> Css {
    crate::css! {
        "border": "var(--stroke-selected) dashed var(--border-strong)",
        "border-radius": "var(--radius-xl)",
        "padding": "30px 24px",
        "text-align": "center",
    }
}

fn notice_title() -> Css {
    crate::css! {
        "font-size": "var(--fs-body)",
        "font-weight": "var(--fw-heavy)",
        "color": "var(--text-heading)",
        "margin": "0 0 8px",
    }
}

/// tC4's `align-error`: a source read that failed is stated and retryable, never the
/// "download it" prompt (D30).
fn failed(actions: &Actions, reason: String) -> AnyView {
    let body = crate::css! {
        "font-size": "var(--fs-ui)",
        "color": "var(--text-secondary)",
        "line-height": 1.6,
        "margin": "0 0 12px",
        "overflow-wrap": "anywhere",
    };
    let retry = {
        let actions = actions.clone();
        Callback::new(move |_| actions.retry_align())
    };
    view! {
        <div data-testid="align-error">
            <div style="margin-bottom: 16px;"></div>
            <div style=notice_box().to_style()>
                <p style=notice_title().to_style()>{t(keys::align::error::TITLE, &[])}</p>
                <p style=body.to_style()>{reason}</p>
                <Button size=Size::Sm variant=ButtonVariant::Outline attrs=Attrs::from([("data-testid", "align-retry")]) on_click=retry>
                    {t(keys::app::RETRY, &[])}
                </Button>
            </div>
        </div>
    }
    .into_any()
}

fn blocked_id(why: Blocked) -> &'static str {
    match why {
        Blocked::Undrafted => "undrafted",
        Blocked::Unpinned => "unpinned",
        Blocked::Missing => "missing",
        Blocked::Unreadable => "unreadable",
        Blocked::VersificationUnavailable => "versification-unavailable",
        Blocked::VersificationUnknown => "versification-unknown",
        Blocked::NoCounterpart => "no-counterpart",
        Blocked::AlignedInText => "alignedInText",
    }
}

/// tC4's `align-unavailable`: there is nothing to align here, and nothing is lost.
fn blocked(why: Blocked, book: BookId) -> AnyView {
    let id = blocked_id(why);
    let body = crate::css! {
        "font-size": "var(--fs-ui)",
        "color": "var(--text-secondary)",
        "line-height": 1.6,
        "margin": 0,
    };
    let name = book_name(book);
    view! {
        <div data-testid="align-unavailable">
            <div style="margin-bottom: 16px;"></div>
            <div style=notice_box().to_style()>
                <p style=notice_title().to_style()>
                    {t_dyn(&format!("align.unavailable.{id}.title"), &[], None)}
                </p>
                <p style=body.to_style()>
                    {t_dyn(&format!("align.unavailable.{id}.body"), &[("book", &name)], None)}
                </p>
            </div>
        </div>
    }
    .into_any()
}

/// The raised number of a repeated word (tC4's `Occurrence`). `named`: the host's own
/// accessible name already carries the number, so the number is hidden from readers.
fn occurrence_sup(word: &Word, named: bool) -> Option<AnyView> {
    let n = occurrence(word)?;
    Some(
        view! {
            <sup aria-hidden=named.then_some("true") style="line-height: 0;">{n.to_string()}</sup>
        }
        .into_any(),
    )
}

thread_local! {
    /// The element the person acted on, as a selector and the accessible name that tells
    /// apart the chips of one repeated word.
    static FOCUS: std::cell::RefCell<Option<(String, Option<String>)>> = const { std::cell::RefCell::new(None) };
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A click replaces the chips, and a keyboard user must not lose their place: the element they
/// acted on gets the focus back when the view is drawn again. A card is found by its test id, a
/// bank chip by its word (and its name, for a repeated word).
fn remember_focus(target: Option<web_sys::EventTarget>) {
    let Some(el) = target.and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    let selector = match (
        el.get_attribute("data-testid"),
        el.get_attribute("data-word"),
    ) {
        (Some(id), _) => format!("[data-testid={}]", quoted(&id)),
        (None, Some(word)) => format!("[data-testid=\"align-bank\"] [data-word={}]", quoted(&word)),
        (None, None) => return,
    };
    FOCUS.with(|f| *f.borrow_mut() = Some((selector, el.get_attribute("aria-label"))));
}

/// Gives the focus back to the element `remember_focus` named, once the view is in the page.
fn restore_focus() {
    let Some((selector, label)) = FOCUS.with(|f| f.borrow_mut().take()) else {
        return;
    };
    request_animation_frame(move || {
        let Ok(found) = document().query_selector_all(&selector) else {
            return;
        };
        let target = (0..found.length())
            .filter_map(|i| found.item(i))
            .filter_map(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
            .find(|el| el.get_attribute("aria-label") == label);
        if let Some(el) = target {
            let _ = el.focus();
        }
    });
}

fn with_off_look(mut css: Css, cap: Option<WriteCap>) -> Css {
    if cap.is_none() {
        css.extend(&crate::views::off_look());
    }
    css
}

/// Only a writable open lets a word or a card be picked up (6.4).
fn draggable(cap: Option<WriteCap>) -> &'static str {
    if cap.is_some() { "true" } else { "false" }
}

fn drag_over(e: web_sys::DragEvent) {
    e.prevent_default();
}

fn drag_data(e: &web_sys::DragEvent) -> Option<Drag> {
    let text = e.data_transfer()?.get_data("text/plain").ok()?;
    Drag::parse(&text)
}

fn set_drag(e: &web_sys::DragEvent, drag: &Drag) {
    if let Some(transfer) = e.data_transfer() {
        let _ = transfer.set_data("text/plain", &drag.text());
    }
}

/// tC4's `CardHeader`: the anchor label (gateway lens or original), the original under a
/// gateway word, and SPLIT on a phrase. Draggable onto another card to merge.
fn card_header(
    actions: &Actions,
    cap: Option<WriteCap>,
    card: &Card,
    lens: Lens,
    original: &ScriptureLook,
    gateway_look: Option<&ScriptureLook>,
) -> impl IntoView + use<> {
    let index = card.index;
    let gateway = (lens == Lens::Gateway)
        .then(|| card.gateway.clone())
        .flatten();
    let using_gateway = gateway.is_some();
    let top = card.top.clone();
    let orig_label = move || {
        top.iter()
            .enumerate()
            .map(|(i, w)| {
                view! {
                    {(i > 0).then_some(" ")}{w.word.clone()}{occurrence_sup(w, false)}
                }
            })
            .collect::<Vec<_>>()
    };
    let header = crate::css! {
        "padding": "7px 10px 6px",
        "background": "var(--surface-app)",
        "border-bottom": "var(--stroke-hair) solid var(--border)",
        "text-align": "center",
        "cursor": if cap.is_some() { "grab" } else { "default" },
        "display": "flex",
        "flex-direction": "column",
        "align-items": "center",
        "gap": 2,
    };
    // A gateway word reads in its Bible's direction, language and face (#1137); the original
    // word in Hebrew's or Greek's.
    let look = if using_gateway {
        gateway_look.cloned().unwrap_or_else(ScriptureLook::unknown)
    } else {
        original.clone()
    };
    let mut label = crate::css! {
        "font-size": "var(--fs-title)",
        "letter-spacing": "var(--track-17)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-heading)",
        "white-space": "nowrap",
    };
    if using_gateway && look.joins_letters() {
        // Tracking pulls an Arabic word's joined letters apart.
        label.set("letter-spacing", "normal");
    }
    let sub = crate::css! {
        "font-size": "var(--fs-meta)",
        "letter-spacing": "var(--track-11-5)",
        "color": "var(--text-tertiary)",
        "white-space": "nowrap",
    };
    let split = (card.top.len() > 1).then(|| {
        let actions = actions.clone();
        let testid = format!("align-split-{index}");
        view! {
            <Button
                variant=ButtonVariant::Secondary
                size=Size::Sm
                attrs=Attrs::from([("data-testid", testid.as_str())])
                title=Some(t(keys::align::SPLIT_HINT, &[]))
                disabled=cap.is_none()
                on_click=Callback::new(move |e: web_sys::MouseEvent| {
                    e.stop_propagation();
                    if let Some(cap) = cap {
                        actions.align_edit(cap, AlignEdit::Split { card: index });
                    }
                })
            >
                {t(keys::align::SPLIT, &[])}
            </Button>
        }
    });
    let first_line = match gateway.clone() {
        Some(text) => text.into_any(),
        None => orig_label().into_any(),
    };
    let first_line = view! {
        <ScriptureText tag="span" look=look step=ScriptureStep::Inherit tone=ScriptureTone::Inherit style=label>
            {first_line}
        </ScriptureText>
    };
    let sub_hint = t(keys::align::SUB_HINT, &[]);
    let original = original.clone();
    view! {
        <div
            draggable=draggable(cap)
            title=cap.map(|_| t(keys::align::MERGE_HINT, &[]))
            style=header.to_style()
            on:dragstart=move |e: web_sys::DragEvent| {
                e.stop_propagation();
                set_drag(&e, &Drag::Card { from: index });
            }
        >
            <span style="display: flex; align-items: center; gap: 7px;">
                {first_line}
                {split}
            </span>
            {using_gateway.then(|| view! {
                <ScriptureText
                    tag="span"
                    look=original
                    step=ScriptureStep::Inherit
                    tone=ScriptureTone::Inherit
                    style=sub
                    attrs=Attrs::from([("title", sub_hint.as_str())])
                >
                    {orig_label()}
                </ScriptureText>
            })}
        </div>
    }
}

/// tC4's `WordCard`: the three states of the design: a drop hovering over it, a word armed for
/// placement (any card may take it), and at rest.
#[expect(
    clippy::too_many_arguments,
    reason = "a view's inputs: the state, handles and signals it reads"
)]
fn word_card(
    actions: &Actions,
    cap: Option<WriteCap>,
    card: &Card,
    armed_now: bool,
    lens: Lens,
    original: &ScriptureLook,
    target_dir: Direction,
    target: &ScriptureLook,
    gateway_look: Option<&ScriptureLook>,
) -> impl IntoView + use<> {
    let index = card.index;
    let armed_now = armed_now && cap.is_some();
    let over = RwSignal::new(false);
    let style = move || {
        let mut css = crate::css! {
            "border": "var(--stroke-selected) solid",
            "border-radius": "var(--radius-md)",
            "display": "flex",
            "flex-direction": "column",
            "min-width": 78,
            "overflow": "hidden",
        };
        css.extend(&if over.get() {
            crate::css! {
                "border-color": "var(--accent)",
                "background": "var(--surface-accent-soft)",
            }
        } else if armed_now {
            crate::css! {
                "border-color": "rgba(49,173,227,.55)",
                "background": "var(--surface-card)",
                "cursor": "pointer",
            }
        } else {
            crate::css! {
                "border-color": "var(--border-input)",
                "background": "var(--surface-card)",
            }
        });
        css.to_style()
    };
    let body = crate::css! {
        "padding": 6,
        "display": "flex",
        "flex-wrap": "wrap",
        "gap": 4,
        "flex": 1,
        "min-height": 38,
        "align-items": "flex-start",
        "align-content": "flex-start",
    };
    let placed_style = crate::css! {
        "font-size": "var(--fs-ui-md)",
        "color": "var(--text-scripture)",
        "background": "var(--surface-card)",
        "border": "var(--stroke) solid var(--border-input)",
        "border-radius": "var(--radius-chip)",
        "padding": "3px 9px",
        "cursor": "pointer",
        "white-space": "nowrap",
        "box-shadow": "0 1px 2px rgba(1,66,99,.08)",
    };
    let placed_style = with_off_look(placed_style, cap);
    let placed: Vec<AnyView> = card
        .placed
        .iter()
        .map(|w| {
            let (word, from) = (w.clone(), index);
            let drag_word = w.clone();
            let click_actions = actions.clone();
            let (shown, raised) = (w.word.clone(), occurrence_sup(w, true));
            view! {
                <ScriptureText
                    tag="button"
                    look=target.clone()
                    step=ScriptureStep::Inherit
                    tone=ScriptureTone::Inherit
                    style=placed_style.clone()
                    attr:r#type="button"
                    attr:draggable=draggable(cap)
                    attr:disabled=cap.is_none()
                    attr:title=cap.map(|_| t(keys::align::CLICK_TO_UNALIGN, &[]))
                    attr:aria-label=occurrence_name(w)
                    attr:data-word=w.word.clone()
                    on:dragstart=move |e: web_sys::DragEvent| {
                        set_drag(&e, &Drag::Placed { from, word: drag_word.clone() });
                    }
                    on:click=move |e: web_sys::MouseEvent| {
                        e.stop_propagation();
                        if let Some(cap) = cap {
                            click_actions.align_edit(cap, AlignEdit::Unplace { card: from, word: word.clone() });
                        }
                    }
                >
                    {shown}{raised}
                </ScriptureText>
            }
            .into_any()
        })
        .collect();
    let suggested: Vec<AnyView> = card
        .suggested
        .iter()
        .map(|w| {
            let w = w.clone();
            let (word, actions) = (w.clone(), actions.clone());
            let (testid, title, name) = (
                format!("align-suggested-{index}"),
                cap.map(|_| t(keys::align::suggest::CONFIRM, &[])).unwrap_or_default(),
                occurrence_name(&w).unwrap_or_default(),
            );
            view! {
                <WordChip
                    look=target.clone()
                    state=ChipState::Suggested
                    attrs=Attrs::from([
                        ("data-testid", testid.as_str()),
                        ("title", title.as_str()),
                        ("aria-label", name.as_str()),
                        ("data-word", w.word.as_str()),
                    ])
                >
                    <span
                        on:click=move |e: web_sys::MouseEvent| {
                            e.stop_propagation();
                            if let Some(cap) = cap {
                                actions.align_edit(cap, AlignEdit::Accept { card: index, word: word.clone() });
                            }
                        }
                    >
                        {w.word.clone()}{occurrence_sup(&w, false)}
                        <span aria-hidden="true" style="font-weight: var(--fw-heavy);">
                            {t(keys::align::suggest::CONFIRM_MARK, &[])}
                        </span>
                    </span>
                </WordChip>
            }
            .into_any()
        })
        .collect();
    let empty = (card.placed.is_empty() && card.suggested.is_empty()).then(|| {
        let s = crate::css! {
            "flex": 1,
            "border": "var(--stroke-selected) dashed var(--border-input)",
            "border-radius": "var(--radius-chip)",
            "min-height": 26,
        };
        view! { <span style=s.to_style()></span> }
    });
    let header = card_header(actions, cap, card, lens, original, gateway_look);
    let (click, key, drop_actions) = (actions.clone(), actions.clone(), actions.clone());
    view! {
        <div
            data-testid=format!("align-card-{index}")
            data-count=card.placed.len().to_string()
            tabindex=if armed_now { "0" } else { "-1" }
            style=style
            on:click=move |e: web_sys::MouseEvent| {
                if let Some(cap) = cap.filter(|_| armed_now) {
                    remember_focus(e.current_target());
                    click.align_edit(cap, AlignEdit::PlaceSelection { card: index });
                }
            }
            on:keydown=move |e: web_sys::KeyboardEvent| {
                if let Some(cap) = cap.filter(|_| card_key_places(&e.key(), armed_now)) {
                    e.prevent_default();
                    remember_focus(e.current_target());
                    key.align_edit(cap, AlignEdit::PlaceSelection { card: index });
                }
            }
            on:dragenter=move |_| over.set(true)
            // Drag events bubble from the header and the placed-word chips: only a leave that
            // actually exits the card clears the highlight.
            on:dragleave=move |e: web_sys::DragEvent| {
                let inside = e
                    .current_target()
                    .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                    .zip(e.related_target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()))
                    .is_some_and(|(card, related)| card.contains(Some(&related)));
                if !inside {
                    over.set(false);
                }
            }
            on:dragover=drag_over
            on:drop=move |e: web_sys::DragEvent| {
                e.prevent_default();
                over.set(false);
                if let (Some(cap), Some(drag)) = (cap, drag_data(&e)) {
                    drop_actions.align_edit(cap, drop_on_card(index, drag));
                }
            }
        >
            {header}
            // The placed words are the translation's: they read in its direction, whatever
            // the original's (tC4 #830).
            <div style=body.to_style() dir=dir_name(target_dir)>{placed}{suggested}{empty}</div>
        </div>
    }
}

/// The gateway lens's name on its switch and over its text (#1045): the abbreviation of the
/// project's literal pane (`TPL`), else ULT or the pane's id.
fn gateway_name(view: &AlignerView) -> String {
    bible_name(
        view.gateway_abbreviation.as_deref(),
        view.gateway_pane.as_deref().unwrap_or("ult"),
    )
}

fn dir_name(dir: Direction) -> &'static str {
    match dir {
        Direction::Ltr => "ltr",
        Direction::Rtl => "rtl",
    }
}

/// The lens bar (tC4's `ModeBar`, mockup L1075–1081).
fn mode_bar(
    s: &AppState,
    shown: Memo<Lens>,
    gateway_available: Memo<bool>,
    gateway_name: Memo<String>,
    testament: Memo<Testament>,
) -> impl IntoView + use<> {
    let bar = crate::css! {
        "padding": "12px 20px",
        "border-bottom": "var(--stroke-hair) solid var(--border-hair)",
        "background": "var(--surface-app)",
        "display": "flex",
        "align-items": "center",
        "gap": 12,
        "flex-wrap": "wrap",
    };
    let pills = crate::css! {
        "display": "flex",
        "gap": 3,
        "padding": 3,
        "background": "var(--surface-muted)",
        "border-radius": "var(--radius-pill)",
    };
    let chip = |on: bool| {
        crate::css! {
            "border": 0,
            "cursor": "pointer",
            "font-family": "inherit",
            "font-weight": "var(--fw-heavy)",
            "font-size": "var(--fs-caption)",
            "letter-spacing": "var(--track-12)",
            "padding": "6px 13px",
            "border-radius": "var(--radius-pill)",
            "background": if on { "var(--accent)" } else { "transparent" },
            "color": if on { "var(--text-inverse)" } else { "var(--text-heading)" },
            "box-shadow": if on { "var(--shadow-raised)" } else { "none" },
        }
    };
    let gw = move || {
        let available = gateway_available.get();
        let mut css = chip(shown.get() == Lens::Gateway);
        css.set("opacity", if available { 1.0 } else { 0.5 });
        css.set("cursor", if available { "pointer" } else { "default" });
        css.to_style()
    };
    let orig = move || chip(shown.get() == Lens::Original).to_style();
    let hint = crate::css! {
        "font-size": "var(--fs-caption)",
        "letter-spacing": "var(--track-12)",
        "color": "var(--text-tertiary)",
        "line-height": 1.4,
        "flex": 1,
        "min-width": 200,
    };
    let orig_label = move || {
        let key = match testament.get() {
            Testament::Nt => keys::align::mode_orig::NT,
            Testament::Ot => keys::align::mode_orig::OT,
        };
        t(key, &[])
    };
    let hint_text = move || {
        let key = if !gateway_available.get() {
            keys::align::MODE_GW_UNAVAILABLE
        } else if shown.get() == Lens::Gateway {
            keys::align::MODE_GW_HINT
        } else {
            keys::align::MODE_ORIG_HINT
        };
        t(key, &[])
    };
    let (a1, a2) = (s.a.clone(), s.a.clone());
    view! {
        <div style=bar.to_style()>
            <div style=pills.to_style()>
                <button
                    type="button"
                    data-trim="cap"
                    data-testid="align-mode-gw"
                    disabled=move || !gateway_available.get()
                    title=t(keys::align::MODE_GW_HINT, &[])
                    style=gw
                    on:click=move |_| a1.lens.set(Lens::Gateway)
                >
                    {move || gateway_name.get()}
                </button>
                <button
                    type="button"
                    data-trim="cap"
                    data-testid="align-mode-orig"
                    title=t(keys::align::MODE_ORIG_HINT, &[])
                    style=orig
                    on:click=move |_| a2.lens.set(Lens::Original)
                >
                    {orig_label}
                </button>
            </div>
            <span style=hint.to_style()>{hint_text}</span>
        </div>
    }
}

#[derive(Clone, PartialEq)]
struct RefBandData {
    label: String,
    text: String,
    look: ScriptureLook,
}

/// The anchor language's full verse (mockup's reference band).
fn ref_band(screen: &ArcRwSignal<Screen>, shown: Memo<Lens>) -> impl IntoView + use<> {
    let ref_data = {
        let screen = screen.clone();
        Memo::new(move |_| {
            let lens = shown.get();
            screen.with(|s| {
                let view = s.view()?;
                let gateway = match (lens, &view.gateway) {
                    (Lens::Gateway, Some(gateway)) => Some(gateway),
                    _ => None,
                };
                let text = gateway.map_or_else(|| view.original.clone(), |g| g.text.clone());
                if text.is_empty() {
                    return None;
                }
                // The gateway verse reads in its own direction and face (#1137); the original
                // in Hebrew's or Greek's.
                let look = gateway.map_or_else(
                    || ScriptureLook::original(view.testament),
                    |g| ScriptureLook::of(g.dir, g.lang.as_deref(), &g.text),
                );
                let label = match (lens, view.testament) {
                    (Lens::Gateway, _) => gateway_name(view),
                    (Lens::Original, Testament::Nt) => t(keys::check::orig_label::NT, &[]),
                    (Lens::Original, Testament::Ot) => t(keys::check::orig_label::OT, &[]),
                };
                Some(RefBandData { label, text, look })
            })
        })
    };
    let outer = crate::css! {
        "padding": "13px 20px",
        "border-bottom": "var(--stroke-hair) solid var(--border-hair)",
    };
    // The band stays mounted while the verse changes (INV-ALIGN-SWITCH-NO-FLICKER); only its
    // label and its text follow the verse.
    let has_ref = Memo::new(move |_| ref_data.with(Option::is_some));
    move || {
        has_ref.get().then(|| {
            let label =
                move || ref_data.with(|d| d.as_ref().map(|d| d.label.clone()).unwrap_or_default());
            let text = move || {
                ref_data.get().map(|d| {
                    view! {
                        <ScriptureText
                            look=d.look
                            step=ScriptureStep::Verse
                            tone=ScriptureTone::Secondary
                            style=crate::css! { "margin": "6px 0 0" }
                        >
                            {d.text}
                        </ScriptureText>
                    }
                })
            };
            view! {
                <div data-testid="align-ref-text" style=outer.to_style()>
                    <Overline>{label}</Overline>
                    {text}
                </div>
            }
        })
    }
}

/// The suggestions row above the word bank (tC4's `SuggestionsRow`, D72).
fn suggestions_row(
    s: &AppState,
    actions: &Actions,
    edit_cap: Memo<Option<WriteCap>>,
    switching: Memo<bool>,
) -> impl IntoView + use<> {
    let suggest = {
        let screen = s.a.screen.clone();
        Memo::new(move |_| screen.with(|s| s.view().map(|v| v.suggest.clone())))
    };
    let row = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 10,
        "flex-wrap": "wrap",
        "padding": "12px 20px",
        "border-bottom": "var(--stroke-hair) solid var(--border-hair)",
        "background": "var(--surface-card)",
    };
    let label = crate::css! {
        "display": "inline-flex",
        "align-items": "center",
        "gap": 6,
        "font-size": "var(--fs-ui-sm)",
        "color": "var(--text-secondary)",
        "cursor": "pointer",
    };
    let status_style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--text-tertiary)",
        "flex": 1,
        "min-width": 160,
    };
    // Read here, the screen updates when the switch fails: it shows its saved state.
    let status_info = {
        let suggest_error = s.a.suggest_error.clone();
        Memo::new(move |_| {
            let Some(suggest) = suggest.get() else {
                return ("off", String::new(), None);
            };
            let switch_failed = suggest_error
                .get()
                .map(|reason| SuggestStatus::Error { reason });
            let (status_id, text) = match (
                switch_failed.as_ref().unwrap_or(&suggest.status),
                suggest.on || switch_failed.is_some(),
            ) {
                (_, false) | (SuggestStatus::Off, _) => ("off", t(keys::align::suggest::OFF, &[])),
                (SuggestStatus::Reading, true) => {
                    ("reading", t(keys::align::suggest::READING, &[]))
                }
                (SuggestStatus::None, true) => ("none", t(keys::align::suggest::NONE, &[])),
                (SuggestStatus::Ready { verses, boosted }, true) => {
                    let n = verses.to_string();
                    let text = if *verses == 1 {
                        t(keys::align::suggest::memory::ONE, &[])
                    } else if *boosted {
                        t(keys::align::suggest::READY, &[("n", &n)])
                    } else {
                        t(keys::align::suggest::MEMORY, &[("n", &n)])
                    };
                    ("ready", text)
                }
                (SuggestStatus::Error { reason }, true) => (
                    "error",
                    t(keys::align::suggest::ERROR, &[("error", reason)]),
                ),
            };
            let nothing = (suggest.asked && suggest.standing == 0)
                .then(|| format!(" {}", t(keys::align::suggest::NOTHING, &[])));
            (status_id, text, nothing)
        })
    };
    let ready = Memo::new(move |_| {
        suggest.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.on && matches!(s.status, SuggestStatus::Ready { .. }))
        })
    });
    let standing = Memo::new(move |_| suggest.with(|s| s.as_ref().is_some_and(|s| s.standing > 0)));
    let asked = Memo::new(move |_| suggest.with(|s| s.as_ref().is_some_and(|s| s.asked)));
    let suggesting = Memo::new(move |_| suggest.with(|s| s.as_ref().is_some_and(|s| s.suggesting)));
    let on = Memo::new(move |_| suggest.with(|s| s.as_ref().is_some_and(|s| s.on)));
    // The click has already ticked the box; a failed switch leaves `on` unchanged, so the
    // memo alone would never put the box back to the saved setting.
    let checked = {
        let suggest_error = s.a.suggest_error.clone();
        move || {
            suggest_error.track();
            on.get()
        }
    };
    let a = actions.clone();
    let asking = s.a.asking.clone();
    let buttons = {
        let actions = actions.clone();
        move || {
            on.get().then(|| {
                let (accept, reject, reset, ask) = (
                    actions.clone(),
                    actions.clone(),
                    actions.clone(),
                    actions.clone(),
                );
                let asking = asking.clone();
                view! {
                    <span style="display: inline-flex; gap: 6px;">
                        <Button
                            size=Size::Sm
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "align-suggest")])
                            disabled=Signal::derive(move || !ready.get() || suggesting.get() || asking.get() || switching.get())
                            on_click=Callback::new(move |_| ask.suggest_align())
                        >
                            {t(keys::align::suggest::SUGGEST, &[])}
                        </Button>
                        <Button
                            size=Size::Sm
                            attrs=Attrs::from([("data-testid", "align-suggest-accept-all")])
                            disabled=Signal::derive(move || !standing.get() || edit_cap.get().is_none())
                            on_click=Callback::new(move |_| if let Some(cap) = edit_cap.get_untracked() { accept.align_edit(cap, AlignEdit::AcceptAll) })
                        >
                            {t(keys::align::suggest::ACCEPT_ALL, &[])}
                        </Button>
                        <Button
                            size=Size::Sm
                            variant=ButtonVariant::Outline
                            attrs=Attrs::from([("data-testid", "align-suggest-reject-all")])
                            disabled=Signal::derive(move || !standing.get() || edit_cap.get().is_none())
                            on_click=Callback::new(move |_| if let Some(cap) = edit_cap.get_untracked() { reject.align_edit(cap, AlignEdit::RejectAll) })
                        >
                            {t(keys::align::suggest::REJECT_ALL, &[])}
                        </Button>
                        <Button
                            size=Size::Sm
                            variant=ButtonVariant::Ghost
                            attrs=Attrs::from([("data-testid", "align-suggest-reset")])
                            disabled=Signal::derive(move || !asked.get() || edit_cap.get().is_none())
                            on_click=Callback::new(move |_| if let Some(cap) = edit_cap.get_untracked() { reset.align_edit(cap, AlignEdit::RejectAll) })
                        >
                            {t(keys::align::suggest::RESET, &[])}
                        </Button>
                    </span>
                }
            })
        }
    };
    view! {
        <div
            data-testid="align-suggestions"
            data-status=move || status_info.with(|(id, _, _)| *id)
            style=row.to_style()
        >
            <Overline tone=OverlineTone::Accent>{t(keys::align::suggest::TITLE, &[])}</Overline>
            <label style=label.to_style()>
                <input
                    type="checkbox"
                    data-testid="align-suggest-switch"
                    prop:checked=checked
                    disabled=move || switching.get()
                    on:change=move |e| a.set_align_suggestions(event_target_checked(&e))
                />
                {t(keys::align::suggest::SWITCH, &[])}
            </label>
            <span data-testid="align-suggest-status" style=status_style.to_style()>
                {move || status_info.with(|(_, text, _)| text.clone())}
                {move || status_info.with(|(_, _, nothing)| nothing.clone())}
            </span>
            {buttons}
        </div>
    }
}

#[derive(Clone, PartialEq)]
struct BankData {
    words: Vec<Word>,
    selection: tc_api::align::BankSelection,
    placed: u32,
    total: u32,
    standing: u32,
    target_dir: Direction,
    target: ScriptureLook,
    armed: bool,
}

fn bank_chips(
    screen: &ArcRwSignal<Screen>,
    actions: &Actions,
    cap: Option<WriteCap>,
    b: &BankData,
) -> Vec<AnyView> {
    let selected: &[u32] = match &b.selection {
        tc_api::align::BankSelection::Armed(chosen) => chosen.as_slice(),
        tc_api::align::BankSelection::None => &[],
    };
    b.words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let on = u32::try_from(i).is_ok_and(|i| selected.contains(&i));
            let style = {
                let mut css = crate::css! {
                    "font-size": "var(--fs-body)",
                    "border-radius": "var(--radius-sm)",
                    "padding": "5px 11px",
                    "cursor": "pointer",
                    "border": "var(--stroke) solid var(--accent)",
                };
                css.extend(&if on {
                    crate::css! {
                        "background": "var(--accent)",
                        "color": "var(--text-inverse)",
                        "box-shadow": "var(--shadow-focus)",
                    }
                } else {
                    crate::css! {
                        "background": "var(--surface-card)",
                        "color": "var(--text-heading)",
                        "box-shadow": "var(--shadow-chip)",
                    }
                });
                with_off_look(css, cap)
            };
            let word = w.clone();
            let (click, key, drag_screen) = (actions.clone(), actions.clone(), screen.clone());
            let (click_word, key_word) = (word.clone(), word.clone());
            let (shown, raised) = (w.word.clone(), occurrence_sup(w, true));
            view! {
                <ScriptureText
                    tag="button"
                    look=b.target.clone()
                    step=ScriptureStep::Inherit
                    tone=ScriptureTone::Inherit
                    style=style
                    attr:r#type="button"
                    attr:draggable=draggable(cap)
                    attr:disabled=cap.is_none()
                    attr:title=cap.map(|_| t(if b.armed { keys::align::HINT_ARMED } else { keys::align::HINT_IDLE }, &[]))
                    attr:data-armed=if on { "1" } else { "0" }
                    attr:aria-label=occurrence_name(w)
                    attr:data-word=w.word.clone()
                    on:dragstart=move |e: web_sys::DragEvent| {
                        let words = drag_screen.with_untracked(|s| {
                            s.view()
                                .map(|v| crate::app::align::dragged_words(v, i))
                                .unwrap_or_default()
                        });
                        set_drag(&e, &Drag::Bank { words });
                    }
                    on:click=move |e: web_sys::MouseEvent| {
                        let Some(cap) = cap else { return };
                        remember_focus(e.current_target());
                        click.align_edit(cap, AlignEdit::ClickBank {
                            word: click_word.clone(),
                            click: bank_click(e.ctrl_key() || e.meta_key(), e.shift_key()),
                        });
                    }
                    // The click a key fires carries no modifier, so Ctrl, Cmd or Shift with
                    // Enter or Space selects from the keyboard here.
                    on:keydown=move |e: web_sys::KeyboardEvent| {
                        if let (Some(cap), Some(click)) = (cap, bank_key(&e.key(), e.ctrl_key() || e.meta_key(), e.shift_key())) {
                            e.prevent_default();
                            remember_focus(e.current_target());
                            key.align_edit(cap, AlignEdit::ClickBank { word: key_word.clone(), click });
                        }
                    }
                >
                    {shown}{raised}
                </ScriptureText>
            }
            .into_any()
        })
        .collect()
}

/// The word bank: the target words not yet placed, on the paper tint. A word with a standing
/// suggestion shows on its card as a dashed chip instead (tC4 #1).
fn bank(
    s: &AppState,
    screen: &ArcRwSignal<Screen>,
    actions: &Actions,
    edit_cap: Memo<Option<WriteCap>>,
) -> impl IntoView + use<> {
    let bank_data = {
        let (app, screen) = (s.clone(), screen.clone());
        Memo::new(move |_| {
            screen.with(|s| {
                s.view().map(|v| BankData {
                    target: app.target_look(target_sample(v)),
                    words: v.bank.clone(),
                    selection: v.selection.clone(),
                    placed: v.placed,
                    total: v.total,
                    standing: v.suggest.standing,
                    target_dir: v.target_dir,
                    armed: armed(v),
                })
            })
        })
    };
    let bank_empty = Memo::new(move |_| {
        bank_data.with(|b| {
            b.as_ref()
                .is_some_and(|b| b.words.is_empty() && b.standing == 0)
        })
    });
    let outer = crate::css! {
        "padding": "14px 20px 16px",
        "border-bottom": "var(--stroke-hair) solid var(--border-hair)",
        "background": "var(--surface-app)",
    };
    let head = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 10,
        "margin-bottom": 10,
    };
    let progress = crate::css! {
        "font-size": "var(--fs-label)",
        "letter-spacing": "var(--track-11)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-tertiary)",
    };
    let empty_text = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "color": "var(--text-tertiary)",
        "font-style": "italic",
        "margin": 0,
    };
    let progress_text = move || {
        bank_data.with(|b| {
            b.as_ref()
                .map(|b| {
                    t(
                        keys::align::PLACED,
                        &[
                            ("placed", &b.placed.to_string()),
                            ("total", &b.total.to_string()),
                        ],
                    )
                })
                .unwrap_or_default()
        })
    };
    let body = {
        let (screen, actions) = (screen.clone(), actions.clone());
        move || {
            if bank_empty.get() {
                view! { <p data-testid="align-bank-empty" style=empty_text.to_style()>{t(keys::align::BANK_EMPTY, &[])}</p> }
                    .into_any()
            } else {
                let (screen, actions) = (screen.clone(), actions.clone());
                let chips = move || {
                    let cap = edit_cap.get();
                    bank_data.with(|b| {
                        b.as_ref()
                            .map(|b| bank_chips(&screen, &actions, cap, b))
                            .unwrap_or_default()
                    })
                };
                view! {
                    <div
                        data-testid="align-bank"
                        style="display: flex; flex-wrap: wrap; gap: 7px;"
                        dir=move || bank_data.with(|b| b.as_ref().map_or("ltr", |b| dir_name(b.target_dir)))
                    >
                        {chips}
                    </div>
                }
                .into_any()
            }
        }
    };
    let drop_actions = actions.clone();
    view! {
        <div
            on:dragover=drag_over
            on:drop=move |e: web_sys::DragEvent| {
                e.prevent_default();
                if let (Some(cap), Some(edit)) = (edit_cap.get_untracked(), drag_data(&e).and_then(drop_on_bank)) {
                    drop_actions.align_edit(cap, edit);
                }
            }
            style=outer.to_style()
        >
            <div style=head.to_style()>
                <Overline tone=OverlineTone::Accent>{t(keys::align::BANK, &[])}</Overline>
                <div style="flex: 1;"></div>
                <span data-testid="align-progress" style=progress.to_style()>
                    {progress_text}
                </span>
            </div>
            {body}
        </div>
    }
}

/// tC4's `MarkValidBar` (#271, D73, #726): Previous and Next sit either side of Mark valid.
fn mark_valid_bar(
    s: &AppState,
    actions: &Actions,
    edit_cap: Memo<Option<WriteCap>>,
    shown_place: Memo<Option<tc_api::align::AlignPlace>>,
) -> impl IntoView + use<> {
    let (rail, verse, screen) = (s.a.rail.clone(), s.a.verse.clone(), s.a.screen.clone());
    let nav_target = Memo::new(move |_| {
        let place = verse.get().or_else(|| shown_place.get())?;
        let items = rail.with(|rail| match rail {
            Rail::Ready(rows) => Some(rows.items.clone()),
            Rail::Loading | Rail::Failed(_) => None,
        });
        Some(nav(items.as_deref().map_or(&[], Vec::as_slice), place))
    });
    let prev_place = Memo::new(move |_| nav_target.get().and_then(|n| n.prev));
    let next_place = Memo::new(move |_| nav_target.get().and_then(|n| n.next));
    let done = {
        let screen = screen.clone();
        Memo::new(move |_| screen.with(|s| s.view().is_some_and(|v| v.done)))
    };
    let mark_refused = {
        let screen = screen.clone();
        Memo::new(move |_| screen.with(|s| s.view().is_some_and(|v| v.mark_refused)))
    };
    let placed_count = {
        let screen = screen.clone();
        Memo::new(move |_| screen.with(|s| s.view().map_or(0, |v| v.placed)))
    };
    let row = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 10,
        "margin-top": 22,
        "flex-wrap": "wrap",
    };
    let refused = move || {
        mark_refused.get().then(|| {
            let s = crate::css! {
                "font-size": "var(--fs-caption-lg)",
                "color": "var(--tc-warn-text)",
            };
            view! {
                <span data-testid="align-mark-valid-refused" style=s.to_style()>
                    {t(keys::align::MARK_VALID_REFUSED, &[])}
                </span>
            }
        })
    };
    let mark_style = move || {
        let is_done = done.get();
        let button = crate::css! {
            "border": if is_done { "var(--stroke-selected) solid var(--tc-valid-strong)" } else { "var(--stroke-selected) solid rgba(88,193,122,.55)" },
            "background": if is_done { "var(--tc-valid-strong)" } else { "var(--surface-card)" },
            "color": if is_done { "var(--text-inverse)" } else { "var(--tc-valid-strong)" },
            "cursor": "pointer",
            "font-family": "var(--font-ui)",
            "font-weight": "var(--fw-heavy)",
            "font-size": "var(--fs-ui-md)",
            "padding": "11px 20px",
            "border-radius": "var(--radius-md)",
        };
        with_off_look(button, edit_cap.get()).to_style()
    };
    let (prev_actions, next_actions, mark) = (actions.clone(), actions.clone(), actions.clone());
    let (ask, aligner_screen) = (s.a.clear_ask.clone(), screen.clone());
    let clear = view! {
        <Button
            variant=ButtonVariant::Outline
            attrs=Attrs::from([("data-testid", "align-clear")])
            disabled=Signal::derive(move || edit_cap.get().is_none() || placed_count.get() == 0)
            on_click=Callback::new(move |_| {
                if edit_cap.get_untracked().is_some()
                    && let Some(aligner) = aligner_screen.with_untracked(|s| match s {
                        Screen::Ready(view) => Some(view.aligner),
                        _ => None,
                    })
                {
                    ask.set(Some(aligner));
                }
            })
        >
            {t(keys::align::clear::BUTTON, &[])}
        </Button>
    };
    view! {
        <div style=row.to_style()>
            {refused}
            {item_nav_button(
                Which::Prev,
                Signal::derive(move || prev_place.get().is_some()),
                "align-prev",
                Callback::new(move |()| {
                    if let Some(place) = prev_place.get_untracked() {
                        prev_actions.set_align_verse(place);
                    }
                }),
            )}
            <button
                type="button"
                data-testid="align-mark-valid"
                data-active=move || if done.get() { "1" } else { "0" }
                title=move || edit_cap.get().map(|_| t(keys::align::MARK_VALID_HINT, &[]))
                style=mark_style
                disabled=move || edit_cap.get().is_none()
                on:click=move |_| if let Some(cap) = edit_cap.get_untracked() { mark.align_edit(cap, AlignEdit::MarkValid) }
            >
                {t(keys::align::MARK_VALID, &[])}
            </button>
            {item_nav_button(
                Which::Next,
                Signal::derive(move || next_place.get().is_some()),
                "align-next",
                Callback::new(move |()| {
                    if let Some(place) = next_place.get_untracked() {
                        next_actions.set_align_verse(place);
                    }
                }),
            )}
            {clear}
        </div>
    }
}

/// The header: the reference, and "Item n of total" (tC4's `AlignHeader`).
fn header(
    s: &AppState,
    actions: &Actions,
    shown_place: Memo<Option<tc_api::align::AlignPlace>>,
    book: BookId,
) -> impl IntoView + use<> {
    let (rail, screen) = (s.a.rail.clone(), s.a.screen.clone());
    let name = book_name(book);
    let label = Memo::new(move |_| {
        shown_place
            .get()
            .map(|place| {
                t(
                    keys::align::REF,
                    &[("book", &name), ("ref", &place.label())],
                )
            })
            .unwrap_or_default()
    });
    let item_of = Memo::new(move |_| {
        let place = shown_place.get()?;
        let items = rail.with(|rail| match rail {
            Rail::Ready(rows) => Some(rows.items.clone()),
            Rail::Loading | Rail::Failed(_) => None,
        });
        let neighbours = nav(items.as_deref().map_or(&[], Vec::as_slice), place);
        neighbours.at.map(|at| {
            t(
                keys::check::ITEM_OF,
                &[
                    ("n", &(at + 1).to_string()),
                    ("total", &neighbours.drafted.to_string()),
                ],
            )
        })
    });
    let has_counter = Memo::new(move |_| item_of.with(Option::is_some));
    let marker_data = Memo::new(move |_| screen.with(|s| s.view().and_then(|v| v.marker.clone())));
    let row = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 10,
        "margin-bottom": 14,
    };
    let small = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-tertiary)",
    };
    let counter = crate::css! {
        "font-size": "var(--fs-caption)",
        "letter-spacing": "var(--track-12)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-tertiary)",
        "white-space": "nowrap",
    };
    let h1 = crate::css! {
        "font-family": scripture_family_plain(),
        "font-size": "var(--fs-h1)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-heading)",
        "margin": "0 0 14px",
    };
    let marker = {
        let actions = actions.clone();
        move || {
            marker_data.get().map(|marker| {
                let actions = actions.clone();
                let conflict = marker.conflict.clone();
                crate::views::conflict_markers::versions_marker(
                    "align-conflict-marker",
                    &label.get_untracked(),
                    marker.versions,
                    Callback::new(move |()| {
                        actions.open_review(
                            tc_api::conflicts::ReviewTab::Alignments,
                            Some(conflict.clone()),
                        );
                    }),
                )
            })
        }
    };
    let counter_view = move || {
        has_counter.get().then(|| {
            view! {
                <span data-testid="align-item-counter" style=counter.to_style()>
                    {move || item_of.get().unwrap_or_default()}
                </span>
            }
        })
    };
    view! {
        <div style=row.to_style()>
            <span style=small.to_style()>{move || label.get()}</span>
            {marker}
            <div style="flex: 1;"></div>
            {counter_view}
        </div>
        <h1 style=h1.to_style()>{move || crate::quotation::quoted(&label.get()).inline()}</h1>
    }
}

/// "How alignment works" (tC4's `HowToggle`): the mockup's info toggle.
fn how_toggle(s: &AppState) -> impl IntoView + use<> {
    let how = s.a.how.clone();
    let button = crate::css! {
        "border": 0,
        "background": "transparent",
        "cursor": "pointer",
        "font-family": "inherit",
        "font-weight": 700,
        "font-size": "var(--fs-caption-lg)",
        "letter-spacing": "var(--track-12-5)",
        "color": "var(--text-tertiary)",
        "padding": 0,
        "margin": "0 0 14px",
        "display": "inline-flex",
        "align-items": "center",
        "gap": 6,
    };
    let circle = crate::css! {
        "width": 16,
        "height": 16,
        "border-radius": "var(--radius-pill)",
        "border": "var(--stroke-selected) solid currentColor",
        "display": "inline-flex",
        "align-items": "center",
        "justify-content": "center",
        "font-size": "var(--fs-badge)",
        "font-weight": 800,
        "flex": "none",
    };
    let body = crate::css! {
        "font-size": "var(--fs-ui)",
        "line-height": 1.6,
        "color": "var(--text-secondary)",
        "margin": "-6px 0 14px",
        "max-width": "62ch",
    };
    let (toggle, open) = (how.clone(), how.clone());
    view! {
        <button
            type="button"
            data-testid="align-how"
            aria-expanded=move || how.get().to_string()
            style=button.to_style()
            on:click=move |_| toggle.update(|v| *v = !*v)
        >
            <span aria-hidden="true" style=circle.to_style()>"ℹ"</span>
            {t(keys::align::HOW_TITLE, &[])}
        </button>
        {move || open.get().then(|| view! { <p style=body.to_style()>{t(keys::align::HOW_BODY, &[])}</p> })}
    }
}

#[derive(Clone, PartialEq)]
struct CardsData {
    cards: Vec<Card>,
    armed: bool,
    orig_dir: Direction,
    target_dir: Direction,
    /// How the gateway lens's words read, when the lens is available (#1137).
    gateway: Option<ScriptureLook>,
    original: ScriptureLook,
    target: ScriptureLook,
}

/// A word of the verse's translation that has a letter: it says which script the project is
/// written in. None when the verse is not drafted.
fn target_sample(view: &tc_api::align::AlignerView) -> &str {
    view.bank
        .iter()
        .chain(
            view.cards
                .iter()
                .flat_map(|c| c.placed.iter().chain(&c.suggested)),
        )
        .map(|w| w.word.as_str())
        .find(|w| w.chars().any(char::is_alphabetic))
        .unwrap_or_default()
}

/// The verse itself, mounted once per session so switching verses updates in place without
/// unmounting the workspace or dropping navigation focus (#1066).
fn ready_session(
    s: &AppState,
    actions: &Actions,
    cap: Memo<Option<WriteCap>>,
    book: BookId,
) -> AnyView {
    let screen = s.a.screen.clone();
    let switching = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(Screen::is_switching)
    });
    let edit_cap = Memo::new(move |_| (!switching.get()).then(|| cap.get()).flatten());
    let shown_place = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(|s| s.view().map(|v| v.place))
    });
    Effect::new({
        let screen = screen.clone();
        move |_| {
            if screen.with(|s| matches!(s, Screen::Ready(_))) {
                restore_focus();
            } else {
                FOCUS.with(|f| *f.borrow_mut() = None);
            }
        }
    });
    let gateway_available = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(|s| s.view().is_some_and(|v| v.gateway.is_some()))
    });
    let gateway_name_val = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(|s| s.view().map(gateway_name).unwrap_or_default())
    });
    let testament = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(|s| s.view().map_or(Testament::Nt, |v| v.testament))
    });
    let lens = s.a.lens.clone();
    let shown_lens = Memo::new(move |_| effective_lens(lens.get(), gateway_available.get()));
    let is_stale = Memo::new({
        let screen = screen.clone();
        move |_| screen.with(|s| s.view().is_some_and(|v| v.freshness == Freshness::Stale))
    });
    let dropped_words = Memo::new({
        let screen = screen.clone();
        move |_| {
            screen.with(|s| {
                s.view().filter(|v| !v.dropped.is_empty()).map(|v| {
                    v.dropped
                        .iter()
                        .map(|d| d.word.word.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            })
        }
    });
    let cards_data = Memo::new({
        let (app, screen) = (s.clone(), screen.clone());
        move |_| {
            screen.with(|s| {
                s.view().map(|v| CardsData {
                    cards: v.cards.clone(),
                    armed: armed(v),
                    orig_dir: v.orig_dir,
                    target_dir: v.target_dir,
                    gateway: v
                        .gateway
                        .as_ref()
                        .map(|g| ScriptureLook::of(g.dir, g.lang.as_deref(), &g.text)),
                    original: ScriptureLook::original(v.testament),
                    target: app.target_look(target_sample(v)),
                })
            })
        }
    });
    let stale = move || {
        is_stale.get().then(|| {
            let style = crate::css! {
                "font-size": "var(--fs-caption-lg)",
                "color": "var(--tc-warn-text)",
                "background": "var(--surface-warm)",
                "border": "var(--stroke) solid var(--tc-warn-border)",
                "border-radius": "var(--radius-md)",
                "padding": "10px 12px",
                "margin": "0 0 14px",
                "line-height": 1.5,
            };
            view! { <p data-testid="align-stale" style=style.to_style()>{t(keys::align::STALE, &[])}</p> }
        })
    };
    let panel = crate::css! {
        "background": "var(--surface-card)",
        "border": "var(--stroke) solid var(--border)",
        "border-radius": "var(--radius-xl)",
        "overflow": "hidden",
        "box-shadow": "var(--shadow-card)",
    };
    let cards_style = crate::css! {
        "display": "flex",
        "flex-wrap": "wrap",
        "gap": 8,
        "padding": "16px 20px 20px",
    };
    let cards = {
        let actions = actions.clone();
        move || {
            let cap = edit_cap.get();
            let lens = shown_lens.get();
            cards_data.with(|c| {
                let Some(c) = c.as_ref() else {
                    return Vec::new();
                };
                c.cards
                    .iter()
                    .map(|card| {
                        word_card(
                            &actions,
                            cap,
                            card,
                            c.armed,
                            lens,
                            &c.original,
                            c.target_dir,
                            &c.target,
                            c.gateway.as_ref(),
                        )
                        .into_any()
                    })
                    .collect::<Vec<_>>()
            })
        }
    };
    // Links a save or an open sent back to the word bank are listed, never silently gone
    // (owner answer Q30 (a), tC4 #825).
    let dropped = move || {
        dropped_words.get().map(|words| {
            let style = crate::css! {
                "font-size": "var(--fs-caption-lg)",
                "color": "var(--tc-warn-text)",
                "background": "var(--surface-warm)",
                "border": "var(--stroke) solid var(--tc-warn-border)",
                "border-radius": "var(--radius-md)",
                "padding": "10px 12px",
                "margin": "0 0 14px",
                "line-height": 1.5,
            };
            view! { <p data-testid="align-dropped" style=style.to_style()>{t(keys::align::DROPPED_LINKS, &[("words", &words)])}</p> }
        })
    };
    let session = view! {
        <div
            data-testid="align-session"
            data-verse=move || shown_place.get().map(|p| p.label()).unwrap_or_default()
        >
            {header(s, actions, shown_place, book)}
            {align_history(s, actions, shown_place, switching, book)}
            {how_toggle(s)}
            {stale}
            {dropped}
            <div style=panel.to_style()>
                {mode_bar(s, shown_lens, gateway_available, gateway_name_val, testament)}
                {ref_band(&screen, shown_lens)}
                {suggestions_row(s, actions, edit_cap, switching)}
                {bank(s, &screen, actions, edit_cap)}
                <div
                    style=cards_style.to_style()
                    dir=move || cards_data.with(|c| c.as_ref().map_or("ltr", |c| dir_name(c.orig_dir)))
                >
                    {cards}
                </div>
            </div>
            {mark_valid_bar(s, actions, edit_cap, shown_place)}
        </div>
    };
    session.into_any()
}

/// The verse's History under its reference (owner ruling H5); an alignment in conflict has its
/// review.
fn align_history(
    s: &AppState,
    actions: &Actions,
    shown_place: Memo<Option<tc_api::align::AlignPlace>>,
    switching: Memo<bool>,
    book: BookId,
) -> AnyView {
    let Some(at) = s
        .project
        .with_untracked(|p| p.as_ref().map(|p| p.at.clone()))
    else {
        return ().into_any();
    };
    let screen = s.a.screen.clone();
    let shown = Signal::derive(move || {
        screen.with(|s| {
            s.view()
                .filter(|v| v.marker.is_none())
                .and_then(|v| v.history.clone())
        })
    });
    let reference = Signal::derive(move || {
        shown_place
            .get()
            .map(|place| {
                t(
                    keys::align::REF,
                    &[("book", &book_name(book)), ("ref", &place.label())],
                )
            })
            .unwrap_or_default()
    });
    let (restoring, failed) = (s.a.restoring.clone(), s.a.restore_failed.clone());
    let actions = actions.clone();
    crate::views::history::record_history(crate::views::history::RecordHistory {
        test_id: "align-history",
        at,
        shown,
        open: s.a.history_open.clone(),
        busy: Signal::derive(move || restoring.get() || switching.get()),
        failed: Signal::derive(move || failed.get()),
        reference,
        restore: Callback::new(move |from| actions.restore_alignment(from)),
    })
}
