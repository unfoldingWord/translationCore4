//! The detail column of a tool's session (tC4 `CheckDetail`, `CompareCard`, `OrigPane`,
//! `UltPane`, `StoryPane`, `TargetWords`, `CheckMarks`, `CheckSessionNotices`, `AcademyDrawer`;
//! units B5b and C4): the check's place with `Edit in Translate`, its counter, quote, "What to
//! check", the Academy link, the compare card with Bookmark and Comment controls in the
//! "Your translation" header (and comment preview/editor at its footer), and the split action
//! bar (triage + History on inline-start, Previous + Next on inline-end). The compare card is
//! tC4's (#762: the source texts as cards in a wrapping row and "Your translation" a card of its
//! own), for a book and a story alike since tC4 rc.2.
//!
//! The detail is built once for a tool session and then follows its reads in place, so the focus on a
//! word, a button or the comment box survives the read that a mark makes. The words are the one
//! part rebuilt when a read changes them (the draft was edited): the caret starts before the
//! first word again.

use std::collections::BTreeSet;

use leptos::html;
use leptos::prelude::*;
use tc_api::check::{
    CheckNotice, CheckSources, CheckUnit, DecideEdit, DecisionStatus, GatewayText, GatewayView,
    OriginalVerse, OriginalView, SimplifiedPane, Testament,
};
use tc_api::helps::ArticleView;
use tc_api::shown::Direction as TextDir;
use wasm_bindgen::JsCast;

use super::icons;
use super::rail::category_name;
use crate::app::check::{draft_target, place_parts};
use crate::app::check_item::{self, MarkFailure, WordKey, WordNav, WordStep};
use crate::app::save::Source;
use crate::app::understand::{TextLook, bible_name, simplified_label};
use crate::app::web::check::{Academy, Detail, Marking};
use crate::app::web::{Actions, AppState, WriteCap};
use crate::attrs::Attrs;
use crate::css::Css;
use crate::ds::{
    Button, ButtonVariant, Callout, CalloutTone, Drawer, Overline, OverlineTone, Size,
};
use crate::i18n::{Key, TextDir as LocaleDir, book_name, keys, locale_of, shown_locale, t};
use crate::tokens::Script;
use crate::views::helps_panel::{
    block_text, expandable_note, list_indent, number_mark, quoted, with_tables,
};
use crate::views::off_look;

fn dir_attr(dir: TextDir) -> &'static str {
    match dir {
        TextDir::Ltr => "ltr",
        TextDir::Rtl => "rtl",
    }
}

fn interface_is_rtl() -> bool {
    locale_of(shown_locale()).dir == LocaleDir::Rtl
}

/// What the detail column shows now: no check yet, a read failure, or the current check.
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Nothing,
    Failed(String),
    Check,
}

/// The detail column of the open tool.
pub fn check_detail(s: &AppState, actions: &Actions, unit: CheckUnit) -> AnyView {
    let detail = s.c.detail.clone();
    let shown = Memo::new(move |_| {
        detail.with(|d| match d {
            None => Shown::Nothing,
            Some(Detail::Failed(_, error)) => Shown::Failed(error.clone()),
            Some(Detail::Ready(_)) => Shown::Check,
        })
    });
    let (s, actions) = (s.clone(), actions.clone());
    (move || match shown.get() {
        Shown::Nothing => ().into_any(),
        Shown::Failed(error) => {
            let p = crate::css! {
                "font-size": "var(--fs-ui)",
                "color": "var(--tc-invalid)",
                "line-height": "var(--lh-body)",
                "padding": "32px 40px",
            };
            view! { <p data-testid="check-error" style=p.to_style()>{error}</p> }.into_any()
        }
        Shown::Check => item_detail(&s, &actions, unit),
    })
    .into_any()
}

/// A paragraph that says what is absent (tC4's `paneAbsent`).
fn pane_absent(text: String) -> AnyView {
    let style = crate::css! {
        "font-size": "var(--fs-ui-md)",
        "color": "var(--text-tertiary)",
        "font-style": "italic",
        "margin": "8px 0 0",
    };
    view! { <p style=style.to_style()>{text}</p> }.into_any()
}

/// tC4's `sourceCardStyle` (#762): one source text of the compare card. Its `40ch` resolves in
/// the scripture font the row sets, so every card of a row is as wide as the others.
pub(super) fn source_card() -> Css {
    crate::css! {
        "flex": "1 1 calc(40ch + 40px)",
        "min-width": 0,
        "padding": "16px 20px",
        "background": "var(--surface-card)",
        "border": "var(--stroke) solid var(--border)",
        "border-radius": "var(--radius-xl)",
        "box-shadow": "var(--shadow-card)",
    }
}

fn verse_text_style() -> Css {
    crate::css! {
        "text-align": "start",
        "font-size": "var(--fs-verse)",
        "line-height": "var(--lh-verse-md)",
        "color": "var(--text-scripture)",
        "margin": "8px 0 0",
        "max-width": "80ch",
    }
}

/// A verse's tokens with the `lit` ones in a `<mark>` (tC4's `UltPane` highlight).
fn marked(tokens: &[String], lit: &[u32], testid: &'static str) -> impl IntoView + use<> {
    let mark = crate::css! {
        "background": "var(--tc-highlight-soft)",
        "color": "var(--text-heading)",
        "border-radius": "var(--radius-xs)",
        "padding": "0 .06em",
    }
    .to_style();
    tokens
        .iter()
        .enumerate()
        .map(|(i, token)| {
            if u32::try_from(i).is_ok_and(|i| lit.contains(&i)) {
                view! { <mark data-testid=testid style=mark.clone()>{token.clone()}</mark> }
                    .into_any()
            } else {
                token.clone().into_any()
            }
        })
        .collect_view()
}

/// The original-language card (tC4's `OrigPane`).
fn original_pane(original: &OriginalView) -> AnyView {
    let testament = match original {
        OriginalView::Ready { testament, .. }
        | OriginalView::CrossFrame { testament }
        | OriginalView::Unavailable { testament }
        | OriginalView::Error { testament, .. } => *testament,
    };
    let ot = testament == Testament::Ot;
    let body = match original {
        OriginalView::Ready {
            verse: Some(OriginalVerse { tokens, lit }),
            ..
        } => {
            let mut style = verse_text_style();
            style.set(
                "font-family",
                if ot {
                    "var(--font-hebrew)"
                } else {
                    "var(--font-greek)"
                },
            );
            view! {
                <p data-testid="orig-pane-text" dir=if ot { "rtl" } else { "ltr" } lang=if ot { "hbo" } else { "el" } style=style.to_style()>
                    {marked(tokens, lit, "orig-hl")}
                </p>
            }
            .into_any()
        }
        OriginalView::Ready { verse: None, .. } => pane_absent(t(keys::check::PANE_ABSENT, &[])),
        OriginalView::CrossFrame { .. } => pane_absent(t(keys::check::CROSS_FRAME, &[])),
        OriginalView::Unavailable { .. } => pane_absent(t(keys::check::ORIG_UNAVAILABLE, &[])),
        OriginalView::Error { reason, .. } => pane_absent(reason.clone()),
    };
    let label = if ot {
        keys::check::orig_label::OT
    } else {
        keys::check::orig_label::NT
    };
    view! {
        <div data-testid="orig-pane" style=source_card().to_style()>
            <Overline tone=OverlineTone::Muted>{t(label, &[])}</Overline>
            {body}
        </div>
    }
    .into_any()
}

/// A gateway text's verse with the quote's words lit, in the text's own direction, language and
/// face (#1139).
fn gateway_verse(
    tokens: &[String],
    lit: &[u32],
    dir: TextDir,
    lang: Option<&str>,
    testid: &'static str,
    lit_testid: &'static str,
) -> AnyView {
    let sample = tokens
        .iter()
        .find(|t| t.chars().any(char::is_alphabetic))
        .map_or("", String::as_str);
    let look = TextLook::of(dir, lang, sample);
    let mut style = verse_text_style();
    style.extend(&look.face());
    view! { <p data-testid=testid dir=look.dir_attr() lang=look.lang.clone() style=style.to_style()>{marked(tokens, lit, lit_testid)}</p> }
        .into_any()
}

/// The gateway card (tC4's `UltPane`): the project's literal text with the quote's words lit.
fn gateway_pane(gateway: &GatewayView) -> AnyView {
    // Named after its Bible alone (#1045): the abbreviation, else ULT or the pane's id.
    let label = match gateway {
        GatewayView::Pane {
            pane, abbreviation, ..
        }
        | GatewayView::CrossFrame { pane, abbreviation } => {
            bible_name(abbreviation.as_deref(), pane)
        }
        GatewayView::NoPane => t(keys::source::ULT, &[]),
    };
    let body = match gateway {
        GatewayView::NoPane => pane_absent(t(keys::check::NO_GATEWAY, &[])),
        GatewayView::CrossFrame { .. } => pane_absent(t(keys::check::CROSS_FRAME, &[])),
        GatewayView::Pane {
            text, dir, lang, ..
        } => match text {
            GatewayText::Verse { tokens, lit } => gateway_verse(
                tokens,
                lit,
                *dir,
                lang.as_deref(),
                "ult-pane-text",
                "ult-hl",
            ),
            GatewayText::Absent => pane_absent(t(keys::check::PANE_ABSENT, &[])),
            GatewayText::NotInstalled => pane_absent(t(keys::source::NOT_INSTALLED, &[])),
            GatewayText::Missing => pane_absent(t(keys::source::UNAVAILABLE, &[])),
            GatewayText::Error { reason } => pane_absent(reason.clone()),
        },
    };
    view! {
        <div data-testid="ult-pane" style=source_card().to_style()>
            <Overline tone=OverlineTone::Muted>{label}</Overline>
            {body}
        </div>
    }
    .into_any()
}

/// The simplified card (#996): the verse in the simplified Bible of the project's checking
/// package, named after the text it shows (`id_gst` → GST), with the quote's words lit.
fn simplified_pane(simplified: &SimplifiedPane) -> AnyView {
    let name = simplified
        .abbreviation
        .clone()
        .unwrap_or_else(|| simplified_label(Some(&simplified.repo)));
    view! {
        <div data-testid="simplified-pane" style=source_card().to_style()>
            <Overline tone=OverlineTone::Muted>{name}</Overline>
            {gateway_verse(
                &simplified.tokens,
                &simplified.lit,
                simplified.dir,
                simplified.lang.as_deref(),
                "simplified-pane-text",
                "simplified-hl",
            )}
        </div>
    }
    .into_any()
}

/// A notice above the compare card: tC4's red box (`invalidated-notice`, `save-error`).
fn red_notice(testid: &'static str, text: String) -> AnyView {
    let style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--tc-invalid)",
        "background": "var(--tc-invalid-surface)",
        "border": "var(--stroke) solid rgba(162,19,9,.25)",
        "border-radius": "var(--radius-md)",
        "padding": "10px 12px",
        "margin": "0 0 14px",
        "line-height": "var(--lh-body)",
    };
    view! { <p data-testid=testid style=style.to_style()>{text}</p> }.into_any()
}

/// A mark that was not saved, in words the person can act on: the buttons are still there.
fn failure_text(failure: &MarkFailure) -> String {
    match failure {
        MarkFailure::LookAgain => t(keys::check::MARK_LOOK_AGAIN, &[]),
        MarkFailure::ReadOnly(reason) => t(crate::app::offer::banner(*reason).sentence, &[]),
        MarkFailure::Other(reason) => t(keys::check::MARK_NOT_SAVED, &[("reason", reason)]),
    }
}

/// tC4's `triageStyle`.
fn triage_style(active: bool, tone: &'static str) -> Css {
    let (active_bg, idle_fg, idle_border) = match tone {
        "valid" => (
            "var(--tc-valid-strong)",
            "var(--tc-valid-strong)",
            "rgba(88,193,122,.55)",
        ),
        "invalid" => (
            "var(--tc-invalid)",
            "var(--tc-invalid)",
            "var(--border-danger)",
        ),
        _ => (
            "var(--uw-black)",
            "var(--text-secondary)",
            "var(--border-strong)",
        ),
    };
    crate::css! {
        "border": format!("var(--stroke-selected) solid {}", if active { active_bg } else { idle_border }),
        "background": if active { active_bg } else { "var(--surface-card)" },
        "color": if active { "var(--text-inverse)" } else { idle_fg },
        "cursor": "pointer",
        "font-family": "var(--font-ui)",
        "font-weight": "var(--fw-heavy)",
        "font-size": "var(--fs-ui-md)",
        "padding": "11px 20px",
        "border-radius": "var(--radius-md)",
    }
}

/// Quiet navigation pill for Previous and Next in the check action bar (#726). Its arrow follows
/// the interface direction.
fn item_nav_button(
    prev: bool,
    target: Signal<Option<u32>>,
    held: Memo<bool>,
    actions: &Actions,
    testid: &'static str,
) -> AnyView {
    // Words no mark saved hold the person on the check, and the button says what frees it (#853).
    let target = Memo::new(move |_| if held.get() { None } else { target.get() });
    let rtl = interface_is_rtl();
    let arrow = if prev == rtl { "→" } else { "←" };
    let label = t(
        if prev {
            keys::check::PREV_LABEL
        } else {
            keys::check::NEXT_LABEL
        },
        &[],
    );
    let text = if prev {
        format!("{arrow} {label}")
    } else {
        format!("{label} {arrow}")
    };
    let style = Signal::derive(move || {
        let mut style = Css::new();
        if target.get().is_some() {
            style.set("color", "var(--accent)");
        }
        style
    });
    let actions = actions.clone();
    view! {
        <Button
            variant=ButtonVariant::Secondary
            size=Size::Sm
            title=Signal::derive(move || Some(t(
                if held.get() {
                    keys::check::leave::MARK_FIRST
                } else if prev {
                    keys::check::PREV_ITEM
                } else {
                    keys::check::NEXT_ITEM
                },
                &[],
            )))
            disabled=Signal::derive(move || target.get().is_none())
            style=style
            attrs=Attrs::from([("data-testid", testid)])
            on_click=Callback::new(move |_| {
                if let Some(to) = target.get_untracked() {
                    actions.select_check(to);
                }
            })
        >
            {text}
        </Button>
    }
    .into_any()
}

fn focus_word(root: NodeRef<html::P>, at: usize) {
    let Some(root) = root.get_untracked() else {
        return;
    };
    let selector = format!("[data-testid=\"tw-{at}\"]");
    if let Some(word) = root
        .query_selector(&selector)
        .ok()
        .flatten()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = word.focus();
    }
}

/// The line of draft words (tC4's `TargetWords`): one Tab stop, Left and Right between the
/// words in the order drawn, Shift selects as a word processor does, a press and a drag selects
/// whole words (#737), and the text stays selectable for copying. Each finished change of the
/// selection (a click, a key, a drag's release) tells the server the words changed (#853).
fn target_words(
    s: &AppState,
    actions: &Actions,
    words: Vec<String>,
    direction: TextDir,
    saving: Memo<bool>,
) -> AnyView {
    let selection = s.c.selection.clone();
    let changed = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        move || actions.words_changed()
    };
    // The pointer changed the words during this press. A read that lands under a press changes
    // the line too, and is no act of the person's.
    let dragged_words = StoredValue::new_local(false);
    // A mark or a restore that leaves ends the press: its release is no change of the words.
    Effect::new(move |_| {
        if saving.get() {
            dragged_words.try_set_value(false);
        }
    });
    // The line never writes the words it shows: it tells the check's words what the person
    // selected, and shows what they answer.
    let select = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        move |words: BTreeSet<u32>| actions.select_words(words)
    };
    let nav = StoredValue::new_local(WordNav::default());
    let root: NodeRef<html::P> = NodeRef::new();
    let len = words.len();
    // The word that is the line's Tab stop follows the caret (tC4's roving tab index).
    let stop_at = RwSignal::new(0usize);
    let sync_stop = move || {
        if let Some(at) = nav.try_with_value(|nav| nav.tab_stop(len)) {
            stop_at.try_set(at);
        }
    };
    let rtl = direction == TextDir::Rtl;
    let apply = {
        let (selection, changed, select) = (selection.clone(), changed.clone(), select.clone());
        move |step: WordStep| {
            if let Some(next) = step.selection
                && next != selection.get_untracked()
            {
                select(next);
                changed();
            }
            if let Some(at) = step.focus {
                focus_word(root, at);
            }
        }
    };
    // The words selected when the button went down: a drag that ends on the same words changed
    // nothing.
    let before_drag = StoredValue::new_local(std::collections::BTreeSet::<u32>::new());
    let dragged = (selection.clone(), changed.clone());
    // The release can land anywhere, so the window hears it; the click that follows a drag must
    // not toggle the last word back, and is over by the next task.
    let released = window_event_listener(leptos::ev::mouseup, move |_| {
        if nav.try_update_value(WordNav::release).unwrap_or(false) {
            let (selection, changed) = &dragged;
            if dragged_words.try_get_value() == Some(true)
                && before_drag.try_get_value() != selection.try_get_untracked()
            {
                changed();
            }
            set_timeout(
                move || {
                    nav.try_update_value(WordNav::clear_dragged);
                },
                std::time::Duration::ZERO,
            );
        }
    });
    on_cleanup(move || released.remove());
    let on_keydown = {
        let (selection, apply) = (selection.clone(), apply.clone());
        move |e: web_sys::KeyboardEvent| {
            if saving.get_untracked() {
                return;
            }
            let key = WordKey::of(&e.key(), e.shift_key());
            let step = nav
                .try_update_value(|nav| nav.key(key, len, rtl, &selection.get_untracked()))
                .unwrap_or_default();
            if step.handled {
                e.prevent_default();
            }
            apply(step);
            sync_stop();
        }
    };
    let on_blur = move |e: web_sys::FocusEvent| {
        let Some(line) = root.try_get_untracked().flatten() else {
            return;
        };
        let stays = e
            .related_target()
            .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
            .is_some_and(|to| line.contains(Some(&to)));
        if !stays {
            nav.try_update_value(WordNav::left_the_line);
        }
    };
    let line = crate::css! {
        "direction": dir_attr(direction),
        "text-align": "start",
        "font-family": "var(--font-scripture)",
        "font-size": "var(--fs-title-lg)",
        "line-height": 1.9,
        "color": "var(--text-scripture)",
        "margin": "8px 0 0",
        "max-width": "80ch",
    };
    let spans = words
        .into_iter()
        .enumerate()
        .map(|(i, word)| {
            let selected = {
                let selection = selection.clone();
                move || selection.with(|s| s.contains(&(i as u32)))
            };
            let style = {
                let selected = selected.clone();
                move || {
                    crate::css! {
                        "display": "inline-block",
                        "cursor": "pointer",
                        "border-radius": 4,
                        "padding": "0 .1em",
                        "margin-inline-end": ".22em",
                        "background": if selected() { "var(--tc-highlight-soft)" } else { "transparent" },
                    }
                    .to_style()
                }
            };
            let on_down = {
                let selection = selection.clone();
                move |e: web_sys::MouseEvent| {
                    if e.button() != 0 || saving.get_untracked() {
                        return;
                    }
                    dragged_words.try_set_value(false);
                    // A press on a word starts a word drag, never a text selection; the browser
                    // no longer focuses the word, so it is focused here.
                    e.prevent_default();
                    focus_word(root, i);
                    before_drag.try_set_value(selection.get_untracked());
                    nav.try_update_value(|nav| nav.press(i, &selection.get_untracked()));
                    sync_stop();
                }
            };
            let on_enter = {
                let select = select.clone();
                move |_: web_sys::MouseEvent| {
                    if saving.get_untracked() {
                        return;
                    }
                    if let Some(next) = nav.try_update_value(|nav| nav.enter(i)).flatten() {
                        dragged_words.try_set_value(true);
                        select(next);
                    }
                }
            };
            let on_click = {
                let (selection, changed, select) =
                    (selection.clone(), changed.clone(), select.clone());
                move |_: web_sys::MouseEvent| {
                    if saving.get_untracked() {
                        return;
                    }
                    let next = nav
                        .try_update_value(|nav| nav.click(i, &selection.get_untracked()))
                        .flatten();
                    if let Some(next) = next {
                        select(next);
                        changed();
                    }
                    sync_stop();
                }
            };
            let stop = move || stop_at.get() == i;
            view! {
                <span
                    data-testid=format!("tw-{i}")
                    data-selected={let selected = selected.clone(); move || if selected() { "1" } else { "0" }}
                    role="button"
                    aria-pressed={let selected = selected.clone(); move || if selected() { "true" } else { "false" }}
                    tabindex=move || if stop() { "0" } else { "-1" }
                    on:mousedown=on_down
                    on:mouseenter=on_enter
                    on:click=on_click
                    style=style
                >
                    {word}
                </span>
            }
        })
        .collect_view();
    view! {
        <p
            node_ref=root
            data-testid="check-target"
            data-words="target"
            data-drafted="1"
            data-saving=move || if saving.get() { "1" } else { "0" }
            aria-disabled=move || if saving.get() { "true" } else { "false" }
            role="group"
            aria-label=t(keys::check::TARGET_WORDS_LABEL, &[])
            on:keydown=on_keydown
            on:focusout=on_blur
            style=line.to_style()
        >
            {spans}
        </p>
    }
    .into_any()
}

/// The check's detail, once a check is shown.
fn item_detail(s: &AppState, actions: &Actions, unit: CheckUnit) -> AnyView {
    let c = s.c.clone();
    let detail = c.detail.clone();
    let session = c.session.clone();
    // Each part reads the detail through a memo of its own, so a read changes only what differs.
    let index = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.index,
                _ => 0,
            })
        }
    });
    let total = Memo::new({
        let session = session.clone();
        move |_| {
            session.with(|s| match s {
                Some(crate::app::web::check::Session::Open(rail)) => rail.rows.len() as u32,
                _ => 0,
            })
        }
    });
    let story = matches!(unit, CheckUnit::Story(_));
    let unit = match unit {
        CheckUnit::Book(book) => book_name(book),
        CheckUnit::Story(story) => crate::app::story::story_label(story),
    };
    let direction = s
        .project
        .with_untracked(|p| p.as_ref().map(|p| p.dir))
        .unwrap_or(TextDir::Ltr);

    let reference = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => {
                    let (chapter, verse) = place_parts(&view.place);
                    format!(
                        "{unit} {}",
                        t(keys::check::REF, &[("c", &chapter), ("v", &verse)])
                    )
                }
                _ => String::new(),
            })
        }
    });
    let quote = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.title.clone(),
                _ => String::new(),
            })
        }
    });
    // The heading's words are the gateway Bible's, else the original's: their language is the
    // server's, their face that of their script (#1139).
    let quote_lang = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.title_lang.clone(),
                _ => None,
            })
        }
    });
    let history_reference = Memo::new(move |_| format!("{} · {}", reference.get(), quote.get()));
    let pending = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.check_item_pending())
    };
    let edit_target = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => draft_target(&view.place),
                _ => None,
            })
        }
    });

    // ---- the header
    let header = {
        let row = crate::css! {
            "display": "flex",
            "align-items": "center",
            "gap": 10,
            "flex-wrap": "wrap",
            "margin-bottom": 14,
        };
        let place = crate::css! {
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
        let fill = crate::css! { "flex": 1 };
        // A decision with two versions (a teammate's check arrived) is marked, and its review
        // opens over the screen.
        let marker = {
            let (detail, actions) = (detail.clone(), actions.clone());
            let marker = Memo::new(move |_| {
                detail.with(|d| match d {
                    Some(Detail::Ready(view)) => view.decision.marker.clone(),
                    _ => None,
                })
            });
            move || {
                marker.get().map(|marker| {
                    let actions = actions.clone();
                    let conflict = marker.conflict.clone();
                    crate::views::conflict_markers::versions_marker(
                        "check-conflict-marker",
                        &reference.get(),
                        marker.versions,
                        Callback::new(move |()| {
                            actions.open_review(
                                tc_api::conflicts::ReviewTab::Checks,
                                Some(conflict.clone()),
                            );
                        }),
                    )
                })
            }
        };
        let has_edit_target = Memo::new(move |_| edit_target.get().is_some());
        let edit_draft = {
            let actions = actions.clone();
            move || {
                has_edit_target.get().then(|| {
                    let actions = actions.clone();
                    view! {
                        <Button
                            variant=ButtonVariant::Ghost
                            size=Size::Sm
                            disabled=Signal::derive(move || pending.get())
                            attrs=Attrs::from([("data-testid", "check-edit-draft")])
                            on_click=Callback::new(move |_| {
                                actions.edit_check_in_draft(edit_target.get_untracked());
                            })
                        >
                            {t(keys::check::EDIT_IN_DRAFT, &[])}
                        </Button>
                    }
                })
            }
        };
        view! {
            <div style=row.to_style()>
                <span style=place.to_style()>
                    {move || reference.get()}
                </span>
                {marker}
                {edit_draft}
                <div style=fill.to_style()></div>
                <span data-testid="check-item-counter" style=counter.to_style()>
                    {move || t(keys::check::ITEM_OF, &[("n", &(index.get() + 1).to_string()), ("total", &total.get().to_string())])}
                </span>
            </div>
        }
    };

    // ---- the quote, "What to check" and the Academy link
    let title = {
        let style = crate::css! {
            "font-family": "var(--font-scripture)",
            "font-size": "var(--fs-h1)",
            "font-weight": "var(--fw-bold)",
            "color": "var(--text-heading)",
            "margin": "0 0 14px",
        };
        let heading = move || {
            let phrase = quote.get();
            let face = Script::of_text(&phrase).face().to_style();
            crate::quotation::quoted(&phrase).inline_in(quote_lang.get(), face)
        };
        view! { <h1 data-testid="check-quote" data-check-index=move || index.get() style=style.to_style()>{heading}</h1> }
    };
    let note = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => {
                    (view.note.clone(), view.helps_dir, view.helps_lang.clone())
                }
                _ => (Vec::new(), None, None),
            })
        }
    });
    let note = move || {
        let (note, helps_dir, helps_lang) = note.get();
        (!note.is_empty()).then(|| {
        let boxed = crate::css! {
            "font-size": "var(--fs-title-sm)",
            "max-width": "calc(80ch + 36px)",
            "margin-bottom": 8,
            "border-radius": "var(--radius-lg)",
            "padding": "16px 18px",
            "background": "var(--surface-warm)",
            "border": "var(--stroke) solid var(--tc-warn-border)",
        };
        let text = crate::css! {
            "font-size": "var(--fs-title-sm)",
            "letter-spacing": "var(--track-16)",
            "line-height": "var(--lh-body)",
            "font-weight": "var(--fw-medium)",
            "color": "var(--uw-ink)",
            "margin": "7px 0 0",
            "max-width": "80ch",
        };
        let overline = crate::css! { "color": "var(--tc-warn-text-2)" };
        view! {
            <div data-testid="check-note" style=boxed.to_style()>
                <Overline style=overline>{t(keys::check::WHAT_TO_CHECK, &[])}</Overline>
                <div dir=helps_dir.map(dir_attr) lang=helps_lang data-testid="check-note-text" style=text.to_style()>
                    {expandable_note(note)}
                </div>
            </div>
        }
        })
    };
    let learn_more = {
        let detail = detail.clone();
        let actions = actions.clone();
        let label = move || {
            let title = detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.article.title.clone(),
                _ => None,
            });
            t(
                keys::check::LEARN_MORE,
                &[(
                    "title",
                    &title.unwrap_or_else(|| t(keys::check::ACADEMY_FALLBACK, &[])),
                )],
            )
        };
        view! {
            <Button
                variant=ButtonVariant::Ghost
                style=crate::css! { "margin": "0 0 24px" }
                disabled=Signal::derive(move || pending.get())
                attrs=Attrs::from([("data-testid", "open-academy")])
                on_click=Callback::new(move |_| actions.open_academy())
            >
                {label}
            </Button>
        }
    };

    // ---- the notices
    let notices = {
        let detail = detail.clone();
        let marking = c.marking.clone();
        move || {
            let counts: Vec<u32> = detail.with(|d| match d {
                Some(Detail::Ready(view)) => view
                    .notices
                    .iter()
                    .map(|CheckNotice::Invalidated { count }| *count)
                    .collect(),
                _ => Vec::new(),
            });
            let failed = marking.with(|m| match m {
                Marking::Failed(failure) => Some(failure_text(failure)),
                _ => None,
            });
            let invalidated = counts
                .into_iter()
                .map(|n| {
                    red_notice(
                        "invalidated-notice",
                        t(keys::check::INVALIDATED_NOTICE, &[("n", &n.to_string())]),
                    )
                })
                .collect_view();
            let save_error = failed.map(|text| {
                let style = crate::css! {
                    "font-size": "var(--fs-caption-lg)",
                    "color": "var(--tc-invalid)",
                    "background": "var(--tc-invalid-surface)",
                    "border": "var(--stroke) solid rgba(162,19,9,.25)",
                    "border-radius": "var(--radius-md)",
                    "padding": "10px 12px",
                    "margin": "0 0 14px",
                    "line-height": "var(--lh-body)",
                };
                view! { <div data-testid="save-error" role="alert" style=style.to_style()>{text}</div> }
            });
            view! { {invalidated}{save_error} }
        }
    };

    // ---- the compare card (#762)
    let sources = {
        let detail = detail.clone();
        move || {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => Some(match &view.sources {
                    CheckSources::Verse {
                        original,
                        gateway,
                        simplified,
                    } => view! {
                        {original_pane(original)}
                        {gateway_pane(gateway)}
                        {simplified.as_deref().map(simplified_pane)}
                    }
                    .into_any(),
                    CheckSources::Story { pane } => super::story::story_pane(pane),
                }),
                _ => None,
            })
        }
    };
    let words = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.target.words.clone(),
                _ => Vec::new(),
            })
        }
    });
    // While a mark or a restore is being saved the line takes no act: nothing of the person's
    // can cross a save that may still fail.
    let saving = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.words_saving() || actions.check_item_pending())
    };
    let translation = {
        let s = s.clone();
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        move || {
            let words = words.get();
            if words.is_empty() {
                let style = crate::css! {
                    "font-size": "var(--fs-ui-md)",
                    "color": "var(--text-tertiary)",
                    "font-style": "italic",
                    "margin": "8px 0 0",
                    "max-width": "80ch",
                };
                let line = if story {
                    keys::check::NOT_DRAFTED_FRAME
                } else {
                    keys::check::NOT_DRAFTED
                };
                return view! {
                    <p data-testid="check-target" data-drafted="0" style=style.to_style()>
                        {t(line, &[])}
                    </p>
                }
                .into_any();
            }
            target_words(&s, &actions, words, direction, saving)
        }
    };
    let comment_toggle_ref: NodeRef<html::Button> = NodeRef::new();
    let compare = {
        let column = crate::css! { "display": "flex", "flex-direction": "column", "gap": 24 };
        let row = crate::css! {
            "display": "flex",
            "flex-wrap": "wrap",
            "gap": 6,
            "font-family": "var(--font-scripture)",
            "font-size": "var(--fs-verse)",
        };
        let yours = crate::css! {
            "padding": "16px 20px",
            "background": "var(--surface-accent-soft)",
            "border": "var(--stroke) solid var(--accent-ring)",
            "border-top": "3px solid var(--accent)",
            "border-radius": "var(--radius-xl)",
            "box-shadow": "var(--shadow-card)",
        };
        let card_header = crate::css! {
            "display": "flex",
            "align-items": "center",
            "justify-content": "space-between",
            "gap": 10,
            "flex-wrap": "wrap",
        };
        let hint_row = crate::css! {
            "display": "flex",
            "align-items": "center",
            "flex-wrap": "wrap",
            "gap": 8,
            "margin": "8px 0 0",
        };
        let hint = crate::css! {
            "font-size": "var(--fs-caption)",
            "letter-spacing": "var(--track-12)",
            "color": "var(--text-tertiary)",
            "margin": 0,
        };
        let selection = c.selection.clone();
        let clear_actions = send_wrapper::SendWrapper::new(actions.clone());
        let header_marks = target_header_marks(s, actions, comment_toggle_ref);
        let footer = comment_footer(s, actions, comment_toggle_ref);
        view! {
        <div data-testid="compare-card" style=column.to_style()>
            <div data-testid="compare-sources" style=row.to_style()>{sources}</div>
            <div data-testid="compare-translation" style=yours.to_style()>
                <div style=card_header.to_style()>
                    <Overline tone=OverlineTone::Accent>{t(keys::check::YOUR_TRANSLATION, &[])}</Overline>
                    {header_marks}
                </div>
                {translation}
                <div style=hint_row.to_style()>
                    <p style=hint.to_style()>{t(keys::check::SELECT_HINT, &[])}</p>
                    <Button
                        variant=ButtonVariant::Outline
                        size=Size::Sm
                        attrs=Attrs::from([("data-testid", "check-clear-selection")])
                        disabled=Signal::derive(move || saving.get() || selection.with(BTreeSet::is_empty))
                        on_click=Callback::new(move |_| {
                            clear_actions.select_words(BTreeSet::new());
                            clear_actions.words_changed();
                        })
                    >
                        {t(keys::check::CLEAR_SELECTION, &[])}
                    </Button>
                </div>
                {footer}
            </div>
        </div>
    }
    .into_any()
    };

    // ---- the bottom action bar (#726) + History (H5)
    let status = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.decision.value.status,
                _ => None,
            })
        }
    });
    let active = c.active.clone();
    let nav = Memo::new(move |_| check_item::item_nav(active.get().unwrap_or(0), total.get()));
    let cap = write_cap(actions);
    let words_saving = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.words_saving())
    };
    let read_only = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.read_only_words())
    };
    let (history_has_record, history) = check_history(s, actions, history_reference.into());
    let bottom = {
        let action_bar = crate::css! {
            "display": "flex",
            "align-items": "center",
            "justify-content": "space-between",
            "gap": 12,
            "margin-top": 22,
            "flex-wrap": "wrap",
        };
        let triage_group = crate::css! {
            "display": "flex",
            "align-items": "center",
            "gap": 10,
            "flex-wrap": "wrap",
        };
        let nav_group = crate::css! {
            "display": "flex",
            "align-items": "center",
            "gap": 8,
        };
        let sep = crate::css! {
            "width": 1,
            "height": 20,
            "background": "var(--border)",
            "flex": "none",
        };
        let triage = |testid: &'static str,
                      tone: &'static str,
                      which: DecisionStatus,
                      label: String,
                      on: Callback<()>| {
            view! {
                <button
                    type="button"
                    data-testid=testid
                    disabled=move || cap.get().is_none()
                    // Off while a mark is being saved, but still the focus's place: a disabled
                    // button would drop the keyboard focus the mark was pressed with.
                    aria-disabled=move || if words_saving.get() { "true" } else { "false" }
                    on:click=move |_| {
                        if !words_saving.get_untracked() {
                            on.run(());
                        }
                    }
                    style=move || {
                        let mut css = triage_style(status.get() == Some(which), tone);
                        if cap.get().is_none() || words_saving.get() {
                            css.extend(&off_look());
                        }
                        css.to_style()
                    }
                >
                    {label}
                </button>
            }
        };
        let (valid, invalid, todo) = {
            let (a, b, c2) = (actions.clone(), actions.clone(), actions.clone());
            let selection = c.selection.clone();
            (
                Callback::new(move |()| {
                    if let Some(cap) = cap.get_untracked() {
                        a.mark(cap, check_item::valid_edit(&selection.get_untracked()));
                    }
                }),
                Callback::new(move |()| {
                    if let Some(cap) = cap.get_untracked() {
                        b.mark(cap, DecideEdit::Invalid);
                    }
                }),
                Callback::new(move |()| {
                    if let Some(cap) = cap.get_untracked() {
                        c2.mark(cap, DecideEdit::Todo);
                    }
                }),
            )
        };
        let (prev_actions, next_actions) = (actions.clone(), actions.clone());
        let held = {
            let actions = send_wrapper::SendWrapper::new(actions.clone());
            Memo::new(move |_| actions.words_unsaved())
        };
        // Previous and Next wait for a mark being saved, so one that fails finds the person
        // still on the check (#995).
        let nav = Memo::new(move |_| {
            if words_saving.get() {
                check_item::ItemNav {
                    prev: None,
                    next: None,
                }
            } else {
                nav.get()
            }
        });
        history.into_stack(|toggle| {
            view! {
                <div data-testid="check-action-bar" style=action_bar.to_style()>
                    <div style=triage_group.to_style()>
                        {triage("mark-valid", "valid", DecisionStatus::Valid, t(keys::check::MARK_VALID, &[]), valid)}
                        {triage("mark-invalid", "invalid", DecisionStatus::Invalid, t(keys::check::MARK_INVALID, &[]), invalid)}
                        {triage("mark-todo", "todo", DecisionStatus::Todo, t(keys::check::MARK_TODO, &[]), todo)}
                        {move || history_has_record.get().then(|| view! { <span aria-hidden="true" style=sep.to_style()></span> })}
                        {toggle}
                    </div>
                    <div data-testid="check-nav-group" style=nav_group.to_style()>
                        {item_nav_button(true, Signal::derive(move || nav.get().prev), held, &prev_actions, "check-prev")}
                        {item_nav_button(false, Signal::derive(move || nav.get().next), held, &next_actions, "check-next")}
                    </div>
                </div>
            }
            .into_any()
        })
    };

    let page = crate::css! { "padding": "28px 32px 60px" };
    view! {
        <div style=page.to_style()>
            {header}
            {title}
            {note}
            {learn_more}
            {notices}
            {compare}
            {move || read_only.get().map(|text| red_notice("check-read-only", text))}
            {bottom}
        </div>
    }
    .into_any()
}

/// The open's write proof, followed (6.4): the marks turn off the moment it goes read-only.
fn write_cap(actions: &Actions) -> Memo<Option<WriteCap>> {
    let actions = send_wrapper::SendWrapper::new(actions.clone());
    Memo::new(move |_| {
        (!actions.check_item_pending())
            .then(|| actions.write_cap())
            .flatten()
    })
}

/// State of the check comment icon button on "Your translation".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommentControl {
    Empty,
    Written,
    Open,
}

impl CommentControl {
    fn of(open: bool, written: bool) -> Self {
        if open {
            Self::Open
        } else if written {
            Self::Written
        } else {
            Self::Empty
        }
    }

    fn aria_label_key(self) -> Key {
        match self {
            Self::Empty => keys::check::comment::ADD,
            Self::Written => keys::check::comment::WRITTEN,
            Self::Open => keys::check::comment::HIDE,
        }
    }

    fn shows_label(self) -> bool {
        !matches!(self, Self::Empty)
    }

    fn interaction(self) -> &'static str {
        match self {
            Self::Empty => "quiet",
            Self::Written => "outline",
            Self::Open => "fill",
        }
    }

    fn button_style(self) -> Css {
        let (bg, fg, border) = match self {
            Self::Empty => ("transparent", "var(--text-secondary)", "transparent"),
            Self::Written => (
                "var(--surface-card)",
                "var(--uw-ocean)",
                "var(--accent-ring)",
            ),
            Self::Open => ("var(--uw-ocean)", "var(--text-inverse)", "var(--uw-ocean)"),
        };
        card_icon_chip(self.shows_label(), bg, fg, border)
    }
}

fn card_icon_chip(labelled: bool, bg: &'static str, fg: &'static str, border: &'static str) -> Css {
    crate::css! {
        "display": "inline-flex",
        "align-items": "center",
        "justify-content": "center",
        "gap": 6,
        "height": 30,
        "padding": if labelled { "0 10px" } else { "0 8px" },
        "border-radius": "var(--radius-md)",
        "border": format!("var(--stroke) solid {border}"),
        "background": bg,
        "color": fg,
        "cursor": "pointer",
        "font-family": "inherit",
        "font-size": "var(--fs-caption)",
        "font-weight": "var(--fw-bold)",
        "letter-spacing": "var(--track-11)",
        "white-space": "nowrap",
    }
}

fn bookmark_button_style(active: bool) -> Css {
    if active {
        card_icon_chip(
            true,
            "var(--tc-warn-surface)",
            "var(--tc-warn-text)",
            "var(--tc-warn-border)",
        )
    } else {
        card_icon_chip(false, "transparent", "var(--text-secondary)", "transparent")
    }
}

/// Bookmark and Comment icon controls on the inline-end of the "Your translation" header.
fn target_header_marks(s: &AppState, actions: &Actions, toggle: NodeRef<html::Button>) -> AnyView {
    let detail = s.c.detail.clone();
    let open = s.c.comment_open.clone();
    let bookmarked = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.decision.value.bookmarked,
                _ => false,
            })
        }
    });
    let written = Memo::new({
        let detail = detail.clone();
        move |_| {
            detail.with(|d| match d {
                Some(Detail::Ready(view)) => view.decision.value.comment.is_some(),
                _ => false,
            })
        }
    });
    let comment_state = {
        let open = open.clone();
        Memo::new(move |_| CommentControl::of(open.get(), written.get()))
    };
    let cap = write_cap(actions);
    // The check's words refuse a bookmark while a mark or a restore is being saved, so the
    // button is off then: a press it would drop must not look taken (#853).
    let saving = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.words_saving())
    };
    let off = Signal::derive(move || cap.get().is_none() || saving.get());
    let pending = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.check_item_pending())
    };
    let row = crate::css! { "display": "flex", "align-items": "center", "gap": 6 };
    let bookmark = {
        let actions = actions.clone();
        view! {
            <button
                type="button"
                data-testid="bookmark"
                data-i=move || if bookmarked.get() { "outline" } else { "quiet" }
                data-tone="warn"
                data-active=move || if bookmarked.get() { "1" } else { "0" }
                aria-pressed=move || if bookmarked.get() { "true" } else { "false" }
                aria-label=move || t(if bookmarked.get() { keys::check::bookmark::ON } else { keys::check::bookmark::OFF }, &[])
                title=move || t(if bookmarked.get() { keys::check::bookmark::REMOVE_HINT } else { keys::check::bookmark::HINT }, &[])
                disabled=move || off.get()
                on:click=move |_| {
                    if let Some(cap) = cap.get_untracked() {
                        actions.mark(cap, DecideEdit::Bookmark { on: !bookmarked.get_untracked() });
                    }
                }
                style=move || {
                    let mut css = bookmark_button_style(bookmarked.get());
                    if off.get() {
                        css.extend(&off_look());
                    }
                    css.to_style()
                }
            >
                {move || icons::bookmark_icon(bookmarked.get())}
                {move || bookmarked.get().then(|| view! { <span>{t(keys::check::bookmark::ON, &[])}</span> })}
            </button>
        }
    };
    let comment_button = {
        let (open, actions) = (open.clone(), actions.clone());
        view! {
            <button
                type="button"
                node_ref=toggle
                data-testid="comment-toggle"
                data-i=move || comment_state.get().interaction()
                data-tone="accent"
                disabled=move || pending.get()
                data-written=move || if written.get() { "1" } else { "0" }
                data-open={let open = open.clone(); move || if open.get() { "1" } else { "0" }}
                aria-expanded={let open = open.clone(); move || if open.get() { "true" } else { "false" }}
                aria-label=move || t(comment_state.get().aria_label_key(), &[])
                title=move || t(comment_state.get().aria_label_key(), &[])
                on:click=move |_| actions.toggle_comment()
                style=move || {
                    let mut css = comment_state.get().button_style();
                    if pending.get() {
                        css.extend(&off_look());
                    }
                    css.to_style()
                }
            >
                {move || icons::comment_icon(comment_state.get() != CommentControl::Empty)}
                {move || comment_state.get().shows_label().then(|| view! {
                    <span>{t(keys::check::comment::SHORT, &[])}</span>
                })}
            </button>
        }
    };
    view! {
        <div data-testid="check-marks" style=row.to_style()>
            {bookmark}
            {comment_button}
        </div>
    }
    .into_any()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenFocus {
    KeepToggle,
    Textarea,
}

/// Foot of the "Your translation" card: a 1-line clickable preview when a comment is saved and
/// closed, or the inline comment editor when open. Keeping this at the card's bottom stops the
/// target words from shifting when a comment is opened.
fn comment_footer(s: &AppState, actions: &Actions, toggle: NodeRef<html::Button>) -> AnyView {
    let detail = s.c.detail.clone();
    let open = s.c.comment_open.clone();
    let comment_text = Memo::new(move |_| {
        detail.with(|d| match d {
            Some(Detail::Ready(view)) => view
                .decision
                .value
                .comment
                .as_deref()
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            _ => None,
        })
    });
    let pending = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.check_item_pending())
    };
    let preview_style = crate::css! {
        "margin-top": 12,
        "width": "100%",
        "display": "flex",
        "align-items": "center",
        "gap": 8,
        "padding": "8px 12px",
        "border-radius": "var(--radius-md)",
        "border": "var(--stroke) solid var(--accent-ring)",
        "background": "var(--surface-card)",
        "color": "var(--text-body)",
        "font-family": "inherit",
        "font-size": "var(--fs-caption)",
        "text-align": "start",
        "cursor": "pointer",
    };
    let icon_wrap = crate::css! {
        "color": "var(--uw-ocean)",
        "display": "inline-flex",
        "flex": "none",
    };
    let lead = crate::css! {
        "color": "var(--uw-ocean)",
        "font-weight": "var(--fw-bold)",
        "flex": "none",
    };
    let snippet = crate::css! {
        "flex": 1,
        "min-width": 0,
        "overflow": "hidden",
        "text-overflow": "ellipsis",
        "white-space": "nowrap",
    };
    let edit_hint = crate::css! {
        "color": "var(--text-accent)",
        "font-weight": "var(--fw-bold)",
        "flex": "none",
    };
    let focus_on_open = ArcRwSignal::new(OpenFocus::KeepToggle);
    let actions = actions.clone();
    (move || {
        if open.get() {
            let initial = focus_on_open.get_untracked();
            focus_on_open.try_set(OpenFocus::KeepToggle);
            return Some(comment_editor(&actions, toggle, initial));
        }
        let focus_on_open = focus_on_open.clone();
        comment_text.get().map(|text| {
            let actions = actions.clone();
            let focus_on_open = focus_on_open.clone();
            view! {
                <button
                    type="button"
                    data-testid="comment-preview"
                    data-i="outline"
                    data-tone="accent"
                    disabled=move || pending.get()
                    on:click=move |_| {
                        focus_on_open.try_set(OpenFocus::Textarea);
                        actions.toggle_comment();
                    }
                    style={
                        let preview_style = preview_style.clone();
                        move || {
                            let mut css = preview_style.clone();
                            if pending.get() {
                                css.extend(&off_look());
                            }
                            css.to_style()
                        }
                    }
                >
                    <span style=icon_wrap.to_style()>{icons::comment_icon(true)}</span>
                    <span style=lead.to_style()>{t(keys::check::comment::SHORT, &[])}":"</span>
                    <span dir="auto" style=snippet.to_style()>{text}</span>
                    <span style=edit_hint.to_style()>{t(keys::check::comment::EDIT, &[])}</span>
                </button>
            }
            .into_any()
        })
    })
    .into_any()
}

/// The inline comment editor. Its text is a field of the save machine: it saves on Done and on
/// leaving the check while the editor is open (A-10), and a draft of it is kept in the buffer
/// between. Done and Delete give the focus back to the button that opened it (#42).
fn comment_editor(
    actions: &Actions,
    toggle: NodeRef<html::Button>,
    initial_focus: OpenFocus,
) -> AnyView {
    let Some((key, pair, scope)) = actions.comment_field() else {
        return ().into_any();
    };
    let cap = write_cap(actions);
    let stored = pair.value.clone();
    let saves = send_wrapper::SendWrapper::new(actions.runtime().saves().clone());
    let text = saves.open(&key, scope, pair);
    // The editor leaving saves what is typed in it (A-10), whatever closed it.
    {
        let (saves, key) = (saves.clone(), key.clone());
        on_cleanup(move || saves.close(&key));
    }
    // What is in the box now, for the Delete button; the machine's own text follows the reads.
    let draft = ArcRwSignal::new(text.get_untracked());
    {
        let (draft, text) = (draft.clone(), text.clone());
        Effect::new(move |_| {
            draft.try_set(text.get());
        });
    }
    let on_input = {
        let (actions, key, draft) = (actions.clone(), key.clone(), draft.clone());
        move |e: leptos::ev::Event| {
            let typed = event_target_value(&e);
            draft.try_set(typed.clone());
            actions.comment_typed(&key, &typed);
        }
    };
    let on_focus = {
        let (saves, key) = (saves.clone(), key.clone());
        move |e: leptos::ev::FocusEvent| {
            if let Some(element) = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
            {
                saves.focus(&key, &element);
            }
        }
    };
    let on_blur = {
        let (saves, key) = (saves.clone(), key.clone());
        move |_: leptos::ev::FocusEvent| saves.blur(&key)
    };
    let on_composition = {
        let (saves, key) = (saves.clone(), key.clone());
        move |_: leptos::ev::CompositionEvent| saves.composition(&key)
    };
    let close = {
        let c = actions.clone();
        move || {
            c.toggle_comment();
            // The editor unmounts with the toggle; the button is still there.
            request_animation_frame(move || {
                if let Some(button) = toggle.get_untracked() {
                    let _ = button.focus();
                }
            });
        }
    };
    // What is typed is in the box: the field's signal holds only what the machine put there.
    let area_ref: NodeRef<html::Textarea> = NodeRef::new();
    if initial_focus == OpenFocus::Textarea {
        request_animation_frame(move || {
            if let Some(area) = area_ref.get_untracked() {
                let _ = area.focus();
            }
        });
    }
    let typed_now = move || {
        area_ref
            .get_untracked()
            .map(|a| a.value())
            .unwrap_or_default()
    };
    let done = {
        let (saves, key, stored, close) =
            (saves.clone(), key.clone(), stored.clone(), close.clone());
        move |_| {
            let draft = typed_now();
            match check_item::done_text(&draft, Some(stored.as_str()).filter(|s| !s.is_empty())) {
                Some(trimmed) => {
                    saves.typed(&key, &trimmed, Source::Program);
                    saves.save(&key);
                }
                // Nothing to save: only spaces were typed, or the text is the stored one.
                None => saves.typed(&key, &stored, Source::Program),
            }
            close();
        }
    };
    let delete = {
        let (saves, key, close) = (saves.clone(), key.clone(), close.clone());
        move |_| {
            saves.typed(&key, "", Source::Program);
            saves.save(&key);
            close();
        }
    };
    let can_delete = {
        let (draft, stored) = (draft.clone(), stored.clone());
        move || stored.is_empty() && draft.get().is_empty()
    };
    let boxed = crate::css! {
        "margin-top": 12,
        "padding-top": 12,
        "border-top": "var(--stroke) solid var(--accent-ring)",
    };
    let area = crate::css! {
        "width": "100%",
        "box-sizing": "border-box",
        "margin-top": 8,
        "border": "var(--stroke) solid var(--border-input)",
        "border-radius": "var(--radius-md)",
        "padding": "10px 12px",
        "font-family": "inherit",
        "font-size": "var(--fs-ui-md)",
        "line-height": "var(--lh-body)",
        "color": "var(--text-body)",
        "background": "var(--surface-card)",
        "resize": "vertical",
    };
    let actions_row =
        crate::css! { "display": "flex", "align-items": "center", "gap": 8, "margin-top": 10 };
    let fill = crate::css! { "flex": 1 };
    view! {
        <div data-testid="comment-editor" style=boxed.to_style()>
            <Overline tone=OverlineTone::Accent>{t(keys::check::comment::TITLE, &[])}</Overline>
            <textarea
                node_ref=area_ref
                data-testid="comment-text"
                rows="3"
                dir="auto"
                prop:value=move || text.get()
                readonly=move || cap.get().is_none()
                placeholder=t(keys::check::comment::PLACEHOLDER, &[])
                on:input=on_input
                on:focus=on_focus
                on:blur=on_blur
                on:compositionstart=on_composition
                style=area.to_style()
            ></textarea>
            <div style=actions_row.to_style()>
                <Button size=Size::Sm attrs=Attrs::from([("data-testid", "comment-done")]) on_click=Callback::new(done)>
                    {t(keys::check::comment::DONE, &[])}
                </Button>
                <div style=fill.to_style()></div>
                <Button
                    size=Size::Sm
                    variant=ButtonVariant::Ghost
                    disabled=Signal::derive(move || can_delete() || cap.get().is_none())
                    attrs=Attrs::from([("data-testid", "comment-delete")])
                    on_click=Callback::new(delete)
                >
                    {t(keys::check::comment::DELETE, &[])}
                </Button>
            </div>
        </div>
    }
    .into_any()
}

/// The Academy drawer (tC4's `AcademyDrawer` and `ArticleBody`): the article behind the check,
/// in the direction and language of the package it came from (#650, #1145).
pub fn academy_drawer(s: &AppState, actions: &Actions) -> impl IntoView + use<> {
    let academy = s.c.academy.clone();
    let detail = s.c.detail.clone();
    let actions = actions.clone();
    move || {
        let state = academy.get()?;
        let (title, dir, category) = detail.with(|d| match d {
            Some(Detail::Ready(view)) => (
                view.article.title.clone(),
                view.helps_dir,
                category_name(view.article.category),
            ),
            _ => (None, None, ""),
        });
        let read_title = match &state {
            Academy::Read(ArticleView::Found { title, .. }) => Some(title.clone()),
            _ => None,
        };
        let title = read_title
            .or(title)
            .unwrap_or_else(|| t(keys::check::ACADEMY_FALLBACK, &[]));
        let close = {
            let actions = actions.clone();
            Callback::new(move |()| actions.close_academy())
        };
        let article_dir = match &state {
            Academy::Read(ArticleView::Found { dir, .. }) => Some(*dir),
            _ => dir,
        };
        let eyebrow = t(keys::check::ACADEMY_EYEBROW, &[("cat", &category)]);
        let attrs = Attrs::from([("data-testid", "academy-drawer")]);
        let close_label = Signal::derive(|| t(keys::common::CLOSE, &[]));
        // A title that is the article's own reads in the article's direction.
        Some(match article_dir.map(|d| dir_attr(d).to_owned()) {
            Some(title_dir) => view! {
                <Drawer eyebrow=eyebrow title=title title_dir=title_dir width="var(--drawer-width)"
                    on_close=close close_label=close_label attrs=attrs>
                    {article_body(&state)}
                </Drawer>
            }
            .into_any(),
            None => view! {
                <Drawer eyebrow=eyebrow title=title width="var(--drawer-width)"
                    on_close=close close_label=close_label attrs=attrs>
                    {article_body(&state)}
                </Drawer>
            }
            .into_any(),
        })
    }
}

/// The article inside the drawer (tC4's `ArticleBody`): loading, a stated failure, "missing",
/// or the blocks. Never an empty panel.
fn article_body(state: &Academy) -> AnyView {
    match state {
        Academy::Loading => {
            let style = crate::css! {
                "font-size": "var(--fs-caption-lg)",
                "color": "var(--text-tertiary)",
                "margin": 0,
            };
            view! { <p style=style.to_style()>{t(keys::check::ARTICLE_LOADING, &[])}</p> }
                .into_any()
        }
        Academy::Failed(error) => {
            let error = error.clone();
            view! {
                <Callout tone=CalloutTone::Warn
                    style=crate::css! { "overflow-wrap": "anywhere" }
                    attrs=Attrs::from([("role", "alert"), ("data-testid", "article-error")])>
                    {t(keys::understand::ARTICLE_ERROR, &[])}" "{error}
                </Callout>
            }
            .into_any()
        }
        Academy::Read(ArticleView::Missing) => view! {
            <Callout tone=CalloutTone::Warn attrs=Attrs::from([("data-testid", "article-missing")])>
                {t(keys::check::ARTICLE_MISSING, &[])}
            </Callout>
        }
        .into_any(),
        Academy::Read(ArticleView::Found {
            blocks,
            path,
            dir,
            lang,
            ..
        }) => {
            let paras = with_tables(blocks, |b| {
                use tc_api::model::BlockKind;
                let mut style = Css::new();
                match b.kind {
                    BlockKind::H => {
                        style.set("font-size", "var(--fs-caption-lg)");
                        style.set("font-weight", "var(--fw-heavy)");
                        style.set("color", "var(--uw-ocean)");
                        style.set("margin", "12px 0 4px");
                        style.set("letter-spacing", "var(--track-helps)");
                    }
                    BlockKind::Li | BlockKind::Ol => {
                        style.set("font-size", "var(--fs-body)");
                        style.set("color", "var(--text-body)");
                        style.set("line-height", 1.7);
                        style.set("margin", "0 0 4px");
                        style.set("padding-inline-start", list_indent(b));
                    }
                    _ => {
                        style.set("font-size", "var(--fs-body)");
                        style.set("color", "var(--text-body)");
                        style.set("line-height", 1.7);
                        style.set("margin", "0 0 16px");
                    }
                }
                let number = number_mark(b);
                quoted(
                    b.quote,
                    view! { <p style=style.to_style()>{number}{block_text(b)}</p> }.into_any(),
                )
            });
            let footer = crate::css! {
                "font-size": "var(--fs-micro)",
                "color": "var(--text-tertiary)",
                "font-family": "var(--font-mono)",
                "margin": "10px 0 0",
            };
            view! {
                <div data-testid="article-panel" dir=dir_attr(*dir) lang=lang.clone()>
                    {paras}
                    {(!path.is_empty()).then(|| view! { <p style=footer.to_style()>{path.clone()}</p> })}
                </div>
            }
            .into_any()
        }
    }
}

/// The check's History (owner ruling H5) split into its inline toggle and expandable body; a
/// decision in conflict has its review instead.
fn check_history(
    s: &AppState,
    actions: &Actions,
    reference: Signal<String>,
) -> (Memo<bool>, crate::views::history::HistoryParts) {
    let Some(at) = s
        .project
        .with_untracked(|p| p.as_ref().map(|p| p.at.clone()))
    else {
        return (
            Memo::new(|_| false),
            crate::views::history::HistoryParts {
                test_id: "check-history",
                toggle: ().into_any(),
                body: ().into_any(),
            },
        );
    };
    let c = s.c.clone();
    let detail = c.detail.clone();
    let shown = Memo::new(move |_| {
        detail.with(|d| match d {
            Some(Detail::Ready(view)) if view.decision.marker.is_none() => {
                Some(view.decision.token.clone())
            }
            _ => None,
        })
    });
    let has_record = Memo::new(move |_| shown.get().is_some());
    let (restoring, failed) = (c.restoring.clone(), c.restore_failed.clone());
    // The check's words refuse a restore while a mark or a restore is being saved, until the
    // restored check is on screen: Restore is off then, not pressed for nothing (#853).
    let saving = {
        let actions = send_wrapper::SendWrapper::new(actions.clone());
        Memo::new(move |_| actions.words_saving() || actions.check_item_pending())
    };
    let actions = actions.clone();
    let parts = crate::views::history::history_parts(
        crate::views::history::RecordHistory {
            test_id: "check-history",
            at,
            shown: shown.into(),
            open: c.history_open.clone(),
            busy: Signal::derive(move || restoring.get() || saving.get()),
            failed: Signal::derive(move || failed.get()),
            reference,
            restore: Callback::new(move |from| actions.restore_check(from)),
        },
        Some(icons::history_icon),
    );
    (has_record, parts)
}
