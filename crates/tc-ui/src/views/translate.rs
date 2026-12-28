//! The port of tC4's `Draft.jsx` (unit B4a): Translate, the source beside the translation, one
//! row per translator's section, verses running on as paragraphs; Section or Verse; the verse
//! card that revises one verse; the conflict markers; the book rail and the helps panel with
//! its Comments tab.
//!
//! The screen holds four reads: `editor/book` (the rail, the chapters, the comments) and
//! `editor/chapters` (the translation of every chapter, AD16) per book, and `editor/sources`
//! and `helps/passage` per chapter. The verse card is a save-machine field (6.5): its value and
//! token are the pair it opened with (AD37), a refresh of the chapter's read goes to the machine,
//! and the card says when a change came in while the person typed. The section card is
//! `section_editor`'s: it replaces the cell of the row that holds its first verse.

use std::sync::Arc;

use leptos::prelude::*;
use send_wrapper::SendWrapper;
use tc_api::buffer::BufferKey;
use tc_api::editor::{
    Book as BookRead, BookView, Chapters, ChaptersView, PaneChapter, PaneText, SourceFrame,
    SourcePane, Sources, SourcesView, VerseRow,
};
use tc_api::event::{ChangeScope, Event, SessionEvent};
use tc_api::helps::Passage;
use tc_api::ids::{Scope, ViewSeq};
use tc_api::resources::PaneTarget;
use tc_api::shown::{Direction as TextDir, PersonLabel};
use tc_core::{BookId, Testament};

use super::missing_pane::{active_pane_download, missing_source_pane};
use wasm_bindgen::JsCast;

use super::book_rail::book_rail;
use super::conflict_markers::{conflict_verse, conflicts_button};
use super::draft_chrome::{
    CardHeight, FooterPress, HAIR, cell, chip_style, draft_pill, editing_card, filling_cell,
};
use super::helps_panel::{HelpsPanel, HelpsToggleButton};
use super::panel_icons::rail_icon;
use super::scripture_editor::ScriptureEditor;
use super::section_editor::{ExplicitCard, SectionEditor, explicit_card};
use super::source_verse::source_verse;
use super::typed_field::{FocusOnOpen, TypedField};
use crate::app::save::{FieldScope, Pair, View};
use crate::app::section::CancelState;
use crate::app::shell::Editing;
use crate::app::translate::{
    PickedUnit, SourcePlace, box_text, changed_while_typing, editing_focus, editing_section,
    editing_verse, range_span, sections, shown_words, source_place, source_unit, target_paragraphs,
};
use crate::app::typed::ScriptureFormat;
use crate::app::understand::{
    HelpFocus, UnitMode, bible_long_name, bible_name, literal_pane, shown_source_tab,
};
use crate::app::web::{Actions, AppCtx, AppState, use_app, use_runtime};
use crate::attrs::Attrs;
use crate::ds::{
    Button, ButtonVariant, Callout, CalloutTone, FilterChip, IconButton, Indicator, Overline,
    OverlineTone, Paragraph, ScriptureLook, Size, Switcher, SwitcherOption, Tone, VerseNumber,
    first_with_letters,
};
use crate::i18n::{book_name, keys, t, t_dyn};

/// The reads of one open book.
#[derive(Clone, PartialEq)]
struct Open {
    at: Scope,
    book: BookId,
}

fn dir_of(s: &AppState) -> &'static str {
    match s.project.with_untracked(|p| p.as_ref().map(|p| p.dir)) {
        Some(TextDir::Rtl) => "rtl",
        _ => "ltr",
    }
}

/// tC4's `Draft`.
#[component]
pub fn Translate() -> impl IntoView {
    let (Some(AppCtx { s, actions }), Some(_)) = (use_app(), use_runtime()) else {
        return ().into_any();
    };
    let open = {
        let (project, book) = (s.project.clone(), s.u.book.clone());
        Memo::new(move |_| {
            let at = project.with(|p| p.as_ref().map(|p| p.at.clone()))?;
            Some(Open {
                at,
                book: book.get()?,
            })
        })
    };
    (move || match open.get() {
        Some(open) => translate_book(&s, &actions, open).into_any(),
        None => centred(t(keys::draft::LOADING, &[])).into_any(),
    })
    .into_any()
}

/// tC4's "Loading book…" and its load error.
fn centred(text: String) -> impl IntoView {
    let style = crate::css! {
        "flex": 1,
        "display": "flex",
        "align-items": "center",
        "justify-content": "center",
        "color": "var(--text-tertiary)",
        "font-size": "var(--fs-ui)",
    };
    view! { <div style=style.to_style()>{text}</div> }
}

fn translate_book(s: &AppState, actions: &Actions, open: Open) -> AnyView {
    let Some(runtime) = use_runtime() else {
        return ().into_any();
    };
    let book_read = runtime.cache().read(BookRead {
        at: open.at.clone(),
        book: open.book,
    });
    let text_read = runtime.cache().read(Chapters {
        at: open.at.clone(),
        book: open.book,
    });
    {
        let actions = actions.clone();
        Effect::new(move |_| {
            if book_read.with(|b| !b.is_pending()) && text_read.with(|b| !b.is_pending()) {
                actions.book_shown();
            }
        });
    }
    let book = Memo::new(move |_| book_read.with(|b| b.value().cloned()));
    let text = Memo::new(move |_| text_read.with(|b| b.value().cloned()));
    // Only whether the reads are in: a refreshed read (after a save) changes what the screen
    // shows in place, never the screen, so an open card keeps its field.
    let ready = Memo::new(move |_| book.with(Option::is_some) && text.with(Option::is_some));
    let failed = Memo::new(move |_| {
        book_read
            .with(|b| b.error().map(ToString::to_string))
            .or_else(|| text_read.with(|b| b.error().map(ToString::to_string)))
    });
    let s = s.clone();
    let actions = actions.clone();
    (move || match (ready.get(), failed.get()) {
        (true, _) => screen(&s, &actions, &open, book, text).into_any(),
        (false, Some(error)) => {
            centred(format!("{} {error}", t(keys::draft::LOAD_ERROR, &[]))).into_any()
        }
        (false, None) => centred(t(keys::draft::LOADING, &[])).into_any(),
    })
    .into_any()
}

/// The screen over the open book's reads.
fn screen(
    s: &AppState,
    actions: &Actions,
    open: &Open,
    book: Memo<Option<Arc<BookView>>>,
    text: Memo<Option<Arc<ChaptersView>>>,
) -> AnyView {
    let root = crate::css! { "flex": 1, "display": "flex", "min-height": 0 };
    let rail = {
        let (s2, actions) = (s.clone(), actions.clone());
        let on = s.u.rail.clone();
        move || {
            on.get()
                .then(|| book.get().map(|view| book_rail(&s2, &actions, &view)))
                .flatten()
        }
    };
    let chapter = s.u.chapter.clone();
    let rest = {
        let (s, actions, open) = (s.clone(), actions.clone(), open.clone());
        move || {
            let c = chapter.get();
            chapter_view(&s, &actions, &open, book, text, c)
        }
    };
    // While a card is open its exits are off; a press on one keeps the focus in the card. An
    // off control takes no pointer event (`[data-i][disabled]` has `pointer-events: none`), so
    // the press lands on what is under it: it is stopped on its way down when it falls on an
    // off button there. A press elsewhere can move focus while the card stays open.
    let editing = s.editing.clone();
    let keep_focus = move |e: web_sys::PointerEvent| {
        if editing.with_untracked(Editing::is_open) && press_on_off_button(&e) {
            e.prevent_default();
        }
    };
    leptos::html::div()
        .attr("style", root.to_style())
        .on(leptos::ev::capture(leptos::ev::pointerdown), keep_focus)
        .child((rail, rest))
        .into_any()
}

/// Whether a press falls on an off button: the one it reached, or one that takes no pointer
/// event inside the element it reached.
pub(super) fn press_on_off_button(e: &web_sys::PointerEvent) -> bool {
    let Some(target) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return false;
    };
    if target.closest("button:disabled").ok().flatten().is_some() {
        return true;
    }
    let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
    let Ok(buttons) = target.query_selector_all("button:disabled") else {
        return false;
    };
    (0..buttons.length())
        .filter_map(|i| buttons.item(i))
        .filter_map(|n| n.dyn_into::<web_sys::Element>().ok())
        .any(|b| {
            let r = b.get_bounding_client_rect();
            x >= r.left() && x <= r.right() && y >= r.top() && y <= r.bottom()
        })
}

/// The pane a source tab shows: a pane of the project, or the original-language text.
fn chosen_pane<'a>(view: &'a SourcesView, tab: &str) -> Option<&'a SourcePane> {
    if tab == "orig" {
        return view.original.as_ref();
    }
    view.panes.iter().find(|p| p.id == tab)
}

/// The tab shown: the chosen one when the project has it (or its English/gateway counterpart
/// when a book fell back to English), else its literal pane.
fn shown_tab(view: &SourcesView, tab: &str) -> Option<String> {
    if tab == "orig" && view.original.is_some() {
        return Some(tab.to_owned());
    }
    let ids: Vec<String> = view.panes.iter().map(|p| p.id.clone()).collect();
    shown_source_tab(&ids, tab)
}

fn testament_key(book: BookId) -> &'static str {
    match book.testament() {
        Testament::Old => "ot",
        Testament::New => "nt",
    }
}

fn chapter_view(
    s: &AppState,
    actions: &Actions,
    open: &Open,
    book: Memo<Option<Arc<BookView>>>,
    text: Memo<Option<Arc<ChaptersView>>>,
    chapter: u16,
) -> AnyView {
    let Some(runtime) = use_runtime() else {
        return ().into_any();
    };
    let sources = runtime.cache().read(Sources {
        at: open.at.clone(),
        book: open.book,
        chapter,
    });
    let helps = runtime.cache().read(Passage {
        at: open.at.clone(),
        book: open.book,
        chapter,
    });
    let book_id = open.book;
    let panes = Memo::new(move |_| sources.with(|l| l.value().cloned()));
    let tab = s.u.source_tab.clone();
    let chosen = Memo::new(move |_| {
        let tab = tab.get();
        panes.with(|p| p.as_ref().and_then(|v| shown_tab(v, &tab)))
    });
    let pane_text = Memo::new(move |_| {
        let id = chosen.get();
        panes.with(|p| {
            p.as_ref()
                .and_then(|v| id.as_deref().and_then(|id| chosen_pane(v, id)))
                .map(|pane| pane.text.clone())
        })
    });
    let pane_look = Memo::new(move |_| {
        let id = chosen.get();
        panes.with(|p| {
            p.as_ref()
                .and_then(|v| id.as_deref().and_then(|id| chosen_pane(v, id)))
                .map_or_else(ScriptureLook::unknown, ScriptureLook::of_pane)
        })
    });
    let frame = Memo::new(move |_| {
        panes.with(|p| p.as_ref().map_or(SourceFrame::Same, |v| v.frame.clone()))
    });
    let cross_frame = Memo::new(move |_| frame.with(|f| !matches!(f, SourceFrame::Same)));
    let chapter_text = Memo::new(move |_| {
        text.with(|v| {
            v.as_ref()
                .and_then(|v| v.chapters.iter().find(|c| c.chapter == chapter).cloned())
        })
    });
    // A draft a reload restored, with no card open: its card opens over the same
    // verses, so the draft is on the page for Save (FIX-HIDE2).
    {
        let actions = SendWrapper::new(actions.clone());
        let changes = runtime.saves().changes();
        let editing = s.editing.clone();
        Effect::new(move |_| {
            changes.track();
            if editing.with(Editing::is_open) {
                return;
            }
            let keys: Vec<String> = chapter_text.with(|c| {
                c.as_ref().map_or_else(Vec::new, |c| {
                    c.verses.iter().map(|v| v.key.as_str().to_owned()).collect()
                })
            });
            if !keys.is_empty() {
                actions.reopen_unsaved_editor(book_id, chapter, &keys);
            }
        });
    }
    let mode = {
        let unit = s.u.unit_mode.clone();
        Memo::new(move |_| {
            if cross_frame.get() {
                UnitMode::Verse
            } else {
                unit.get()
            }
        })
    };
    let all = Memo::new(move |_| {
        let ready = pane_text.with(|p| match p {
            Some(PaneText::Ready(c)) => Some(c.clone()),
            _ => None,
        });
        let fallback = panes.with(|p| {
            p.as_ref()
                .map_or_else(Vec::new, |v| v.fallback_sections.clone())
        });
        let cross = cross_frame.get();
        chapter_text.with(|c| {
            c.as_ref()
                .map(|c| sections(ready.as_ref(), c, &fallback, cross))
                .unwrap_or_default()
        })
    });
    let editing = s.editing.clone();
    let off = {
        let editing = editing.clone();
        Signal::derive(move || editing.with(Editing::is_open))
    };
    // #991: the helps follow the open card, and once it closes, the unit it was opened on or the
    // unit clicked last, until another is picked or the person leaves the chapter.
    let picked: RwSignal<Option<PickedUnit>> = RwSignal::new(None);
    {
        let editing = editing.clone();
        Effect::new(move |_| {
            if let Some(unit) = editing.with(|e| PickedUnit::of_editing(e, book_id, chapter)) {
                picked.set(Some(unit));
            }
        });
    }
    let focus_verses = {
        let editing = editing.clone();
        Memo::new(move |_| {
            editing
                .with(|e| editing_focus(e, book_id, chapter))
                .or_else(|| picked.with(|p| p.as_ref().map(|p| all.with(|all| p.verses(all)))))
        })
    };
    // tC4's `crossFrameSafeFocus`: in another numbering no help lights the pane.
    let pane_focus = {
        let (hover, active) = (s.u.helps_hover.clone(), s.u.helps_active.clone());
        Memo::new(move |_| {
            if cross_frame.get() {
                None
            } else {
                hover.get().or_else(|| active.get())
            }
        })
    };
    let conflicts = Memo::new(move |_| text.with(|v| v.as_ref().map_or(0, |v| v.conflicts)));
    let main = crate::css! {
        "flex": 1,
        "display": "flex",
        "flex-direction": "column",
        "min-width": 0,
        "min-height": 0,
    };
    let bar = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 12,
        "padding": "10px 22px",
        "border-bottom": HAIR,
        "background": "var(--surface-card)",
        "flex": "none",
    };
    let h2 = crate::css! {
        "font-size": "var(--fs-title)",
        "letter-spacing": "var(--track-17)",
        "margin": 0,
    };
    let scroll = crate::css! { "flex": 1, "overflow": "auto", "min-height": 0 };
    let grid = crate::css! {
        "display": "grid",
        "grid-template-columns": "1fr 1fr",
        "max-width": 1100,
        "margin": "0 auto",
    };
    let toggle = {
        let actions = actions.clone();
        Callback::new(move |_| actions.toggle_rail())
    };
    let button = review_entry_button(s, actions, open.at.clone(), conflicts.into(), off);
    let tabs = source_tabs(s, actions, book_id, panes, chosen, pane_text);
    let head = target_head(s, actions, cross_frame, mode, off);
    let rows = {
        let (s, actions, open) = (s.clone(), actions.clone(), open.clone());
        move || {
            all.with(|groups| {
                groups
                    .iter()
                    .map(|keys| {
                        let span = range_span(keys);
                        let label = format!("{} {chapter}:{span}", book_name(book_id));
                        // #1057: the source is one cell per section in both modes, so in Verse
                        // mode the click names the verse under the pointer.
                        let pick = {
                            let keys = keys.clone();
                            Callback::new(move |verse: Option<String>| {
                                let unit = PickedUnit::clicked(
                                    mode.get_untracked(),
                                    off.get_untracked(),
                                    &keys,
                                    verse.as_deref(),
                                );
                                if let Some(unit) = unit {
                                    picked.set(Some(unit));
                                }
                            })
                        };
                        let source = {
                            let keys = keys.clone();
                            move || {
                                let pane = chosen.get().unwrap_or_default();
                                let plain_missing = panes.with(|p| {
                                    p.as_ref()
                                        .and_then(|v| chosen_pane(v, &pane))
                                        .map(|meta| {
                                            let name = if pane == "orig" {
                                                t_dyn(
                                                    &format!(
                                                        "source.orig.{}",
                                                        testament_key(book_id)
                                                    ),
                                                    &[],
                                                    None,
                                                )
                                            } else {
                                                bible_name(meta.abbreviation.as_deref(), &meta.id)
                                            };
                                            crate::app::pane_download::pane_label(
                                                &name,
                                                meta.version.as_deref(),
                                            )
                                        })
                                });
                                let place = frame.with(|f| match keys.as_slice() {
                                    [key] => source_place(chapter, key, f),
                                    _ => SourcePlace::Same,
                                });
                                pane_text.with(|text| {
                                    source_cell(
                                        book_id,
                                        &pane,
                                        &pane_look.get(),
                                        text.as_ref(),
                                        &keys,
                                        &label,
                                        &place,
                                        pane_focus,
                                        pick,
                                        plain_missing.as_deref(),
                                    )
                                })
                            }
                        };
                        view! {
                            {source}
                            {target_cell(&s, &actions, book_id, chapter, text, keys, &span, mode, off, &open, picked)}
                        }
                    })
                    .collect_view()
            })
        }
    };
    let comments = Signal::derive(move || {
        book.with(|b| b.as_ref().map(|b| b.comments.clone()).unwrap_or_default())
    });
    let panel = move || {
        let pane = chosen
            .get()
            .filter(|id| id != "orig")
            .or_else(|| {
                panes.with(|p| {
                    p.as_ref().and_then(|v| {
                        literal_pane(&v.panes.iter().map(|p| p.id.clone()).collect::<Vec<_>>())
                    })
                })
            })
            .unwrap_or_default();
        view! { <HelpsPanel chapter=chapter focus_verses=focus_verses helps=helps pane=pane sections=all comments=comments /> }
    };
    let dropped = dropped_links(runtime.saves().dropped(), open.at.clone());
    view! {
        <main style=main.to_style()>
            <div style=bar.to_style()>
                <IconButton title=t(keys::draft::TOGGLE_RAIL, &[]) on_click=toggle>{rail_icon()}</IconButton>
                <h2 style=h2.to_style()>{move || book_name(book_id)}" "{chapter}</h2>
                <div style="flex: 1;"></div>
                {button}
                <HelpsToggleButton />
            </div>
            {dropped}
            <div style=scroll.to_style()>
                <div style=grid.to_style()>
                    {tabs}
                    {head}
                    {rows}
                </div>
            </div>
        </main>
        {panel}
    }
    .into_any()
}

/// The links a save sent back to the word bank, in Align's words, with the verse each was in,
/// until the person dismisses them: a link never goes back silently (tC4 #825, owner answer
/// Q30 (a)). Only the links of the open shown are listed; another project's stay its own.
fn dropped_links(
    dropped: ArcRwSignal<Vec<(Scope, tc_api::write::DroppedLinks)>>,
    at: Scope,
) -> impl IntoView {
    move || {
        let words = dropped.with(|d| {
            d.iter()
                .filter(|(scope, _)| *scope == at)
                .map(|(_, v)| v)
                .flat_map(|v| {
                    v.links.iter().map(move |l| {
                        format!(
                            "{} ({} {}:{})",
                            l.word.word,
                            book_name(v.book),
                            v.chapter,
                            v.verse
                        )
                    })
                })
                .collect::<Vec<_>>()
                .join(", ")
        });
        (!words.is_empty()).then(|| {
            let (dropped, at) = (dropped.clone(), at.clone());
            let dismiss =
                Callback::new(move |_| dropped.update(|d| d.retain(|(scope, _)| *scope != at)));
            view! {
                <Callout tone=CalloutTone::Warn style=crate::css! { "margin": "10px 22px 0", "flex": "none" } attrs=Attrs::from([("role", "status"), ("data-testid", "translate-dropped")])>
                    {t(keys::align::DROPPED_LINKS, &[("words", &words)])}" "
                    <Button variant=ButtonVariant::Ghost size=Size::Sm on_click=dismiss>{t(keys::common::DISMISS, &[])}</Button>
                </Callout>
            }
        })
    }
}

/// tC4's `SourceTabs`: a chip per source pane and the original's, the chosen text's name and
/// pinned version, and the single inline download banner when that pane's version is missing.
fn source_tabs(
    s: &AppState,
    actions: &Actions,
    book: BookId,
    panes: Memo<Option<Arc<SourcesView>>>,
    chosen: Memo<Option<String>>,
    pane_text: Memo<Option<PaneText>>,
) -> impl IntoView + use<> {
    let style = crate::css! {
        "position": "sticky",
        "top": 0,
        "background": "var(--surface-app)",
        "z-index": 2,
        "padding": "13px 26px 8px",
        "border-inline-end": HAIR,
    };
    let row = crate::css! {
        "display": "flex",
        "align-items": "center",
        "gap": 6,
        "margin-bottom": 6,
        "flex-wrap": "wrap",
    };
    let testament = testament_key(book);
    let chips = {
        let actions = actions.clone();
        move || {
            let tab = chosen.get();
            panes.with(|p| {
                p.as_ref().map(|v| {
                    let mut chips: Vec<AnyView> = v
                        .panes
                        .iter()
                        .map(|pane| {
                            let label = bible_name(pane.abbreviation.as_deref(), &pane.id);
                            chip(
                                &actions,
                                &pane.id,
                                label,
                                tab.as_deref() == Some(pane.id.as_str()),
                            )
                        })
                        .collect();
                    if v.original.is_some() {
                        let label = t_dyn(&format!("source.orig.{testament}"), &[], None);
                        chips.push(chip(
                            &actions,
                            "orig",
                            label,
                            tab.as_deref() == Some("orig"),
                        ));
                    }
                    chips.collect_view()
                })
            })
        }
    };
    let caption = move || {
        let tab = chosen.get()?;
        let (version, abbreviation, title) = panes.with(|p| {
            p.as_ref()
                .and_then(|v| chosen_pane(v, &tab))
                .map(|pane| {
                    (
                        pane.version.clone(),
                        pane.abbreviation.clone(),
                        pane.title.clone(),
                    )
                })
                .unwrap_or_default()
        });
        let name = if tab == "orig" {
            t_dyn(&format!("source.orig.{testament}.name"), &[], None)
        } else {
            bible_long_name(abbreviation.as_deref(), title.as_deref(), &tab)
        };
        let pinned = version
            .map(|v| format!(" · {}", t(keys::draft::PINNED, &[("version", &v)])))
            .unwrap_or_default();
        let style = crate::css! {
            "font-size": "var(--fs-label)",
            "letter-spacing": "var(--track-11)",
            "color": "var(--text-tertiary)",
            "font-weight": "var(--fw-medium)",
        };
        Some(view! { <span data-testid="source-name" style=style.to_style()>{name}{pinned}</span> })
    };
    let missing_banner = {
        let (s, actions) = (s.clone(), actions.clone());
        move || {
            if !pane_text.with(|t| matches!(t, Some(PaneText::NotInstalled))) {
                return Some(active_pane_download(&s, &actions));
            }
            let tab = chosen.get()?;
            let (name, version, source_book) = panes.with(|p| {
                let v = p.as_ref()?;
                let meta = chosen_pane(v, &tab)?;
                let name = if tab == "orig" {
                    let t_key = testament_key(v.source_book);
                    t_dyn(&format!("source.orig.{t_key}"), &[], None)
                } else {
                    bible_name(meta.abbreviation.as_deref(), &meta.id)
                };
                Some((name, meta.version.clone(), v.source_book))
            })?;
            let target = if tab == "orig" {
                PaneTarget::Original { book: source_book }
            } else {
                PaneTarget::Pane {
                    id: tab,
                    book: source_book,
                }
            };
            let body = missing_source_pane(&s, &actions, target, name, version);
            Some(view! { <div style="margin-top: 8px;">{body}</div> }.into_any())
        }
    };
    view! {
        <div style=style.to_style()>
            <div style=row.to_style()>{chips}</div>
            {caption}
            {missing_banner}
        </div>
    }
}

fn chip(actions: &Actions, id: &str, label: String, selected: bool) -> AnyView {
    let actions = actions.clone();
    let click = id.to_owned();
    let test_id = format!("source-tab-{id}");
    view! {
        <FilterChip
            selected=selected
            style=chip_style(selected)
            attrs=Attrs::from([("data-testid", test_id.as_str())])
            on_click=Callback::new(move |_| actions.set_source_tab(click.clone()))
        >
            {label.clone()}
        </FilterChip>
    }
    .into_any()
}

/// The translation's column head: the project's name and language, and the Section/Verse
/// switch, which an open card turns off (tC4's `DraftUnitSwitch`).
fn target_head(
    s: &AppState,
    actions: &Actions,
    cross_frame: Memo<bool>,
    mode: Memo<UnitMode>,
    off: Signal<bool>,
) -> impl IntoView + use<> {
    let style = crate::css! {
        "position": "sticky",
        "top": 0,
        "background": "var(--surface-app)",
        "z-index": 2,
        "padding": "13px 26px 8px",
        "display": "flex",
        "align-items": "center",
    };
    let project = s.project.clone();
    let name = move || {
        project.with(|p| {
            p.as_ref()
                .map(|p| format!("{} · {}", p.name, p.language_tag))
                .unwrap_or_default()
        })
    };
    let actions = actions.clone();
    let switch = move || {
        if cross_frame.get() {
            return view! {
                <Overline attrs=Attrs::from([("data-testid", "draft-verse-only")])>
                    {t(keys::understand::CROSS_FRAME_VERSE_ONLY, &[])}
                </Overline>
            }
            .into_any();
        }
        let value = Signal::derive(move || {
            Some(
                match mode.get() {
                    UnitMode::Section => "section",
                    UnitMode::Verse => "verse",
                }
                .to_owned(),
            )
        });
        let options = vec![
            SwitcherOption {
                disabled: off,
                ..SwitcherOption::new("section", t(keys::understand::BY_SECTION, &[]))
            },
            SwitcherOption {
                disabled: off,
                ..SwitcherOption::new("verse", t(keys::understand::BY_VERSE, &[]))
            },
        ];
        let actions = actions.clone();
        let on_change = Callback::new(move |v: String| {
            actions.set_unit_mode(if v == "verse" {
                UnitMode::Verse
            } else {
                UnitMode::Section
            });
        });
        let switcher = view! {
            <Switcher indicator=Indicator::Pill size=Size::Sm tone=Tone::Ocean value=value on_change=on_change options=options />
        };
        // Chromium sends no mousedown to a disabled button: a press is stopped at pointerdown
        // so the focus stays in the card (tC4 wraps the switch only while it is off).
        if off.get() {
            leptos::html::span()
                .on(
                    leptos::ev::capture(leptos::ev::pointerdown),
                    |e: web_sys::PointerEvent| e.prevent_default(),
                )
                .child(switcher)
                .into_any()
        } else {
            switcher.into_any()
        }
    };
    view! {
        <div style=style.to_style()>
            <Overline tone=OverlineTone::Accent>{name}</Overline>
            <div style="flex: 1;"></div>
            {switch}
        </div>
    }
}

/// tC4's `SourceCell`: the section's place and its source verses. A click on the verses runs
/// `pick` with the verse under the pointer.
#[expect(
    clippy::too_many_arguments,
    reason = "a view's inputs: the state, handles and signals it reads"
)]
fn source_cell(
    book: BookId,
    pane: &str,
    look: &ScriptureLook,
    text: Option<&PaneText>,
    keys: &[String],
    label: &str,
    place: &SourcePlace,
    focus: Memo<Option<HelpFocus>>,
    pick: Callback<Option<String>>,
    plain_missing_label: Option<&str>,
) -> AnyView {
    let mut style = cell();
    style.set("border-inline-end", HAIR);
    let italic = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "color": "var(--uw-haze)",
        "font-style": "italic",
        "margin": "6px 0 0",
    };
    // In another numbering the section is one project verse, labelled with the source verse it
    // shows, or stating why it shows none (#131, as Understand's units do).
    let (label, number) = match place {
        SourcePlace::Verse { label, number } => (label.clone(), Some(number.clone())),
        _ => (label.to_owned(), None),
    };
    let overline = view! { <Overline style=crate::css! { "margin-bottom": 6 }>{label}</Overline> };
    let stated = match place {
        SourcePlace::OtherBook { at, to } => Some(t(
            keys::understand::VERSE_CROSS_BOOK,
            &[
                ("ref", at as &dyn std::fmt::Display),
                ("to", to as &dyn std::fmt::Display),
            ],
        )),
        SourcePlace::Unmapped { at } => Some(t(
            keys::understand::VERSE_UNMAPPED,
            &[("ref", at as &dyn std::fmt::Display)],
        )),
        SourcePlace::Unknown => Some(t(keys::understand::FRAME_UNAVAILABLE, &[])),
        SourcePlace::Same | SourcePlace::Verse { .. } => None,
    };
    if let Some(stated) = stated {
        return view! {
            <div style=style.to_style()>
                {overline}
                <p data-testid="draft-source-stated" style=italic.to_style()>{stated}</p>
            </div>
        }
        .into_any();
    }
    let body = match text {
        Some(PaneText::NotInstalled) => {
            let msg = match plain_missing_label {
                Some(name) => t(keys::source::NOT_INSTALLED_NAMED, &[("name", &name)]),
                None => t(keys::source::NOT_INSTALLED, &[]),
            };
            view! { <p style=italic.to_style()>{msg}</p> }.into_any()
        }
        Some(PaneText::Missing) => {
            view! { <p style=italic.to_style()>{t(keys::source::UNAVAILABLE, &[])}</p> }.into_any()
        }
        Some(PaneText::Error { reason }) => view! {
            <p style=italic.to_style()>{t(keys::understand::SOURCE_ERROR, &[])}" "{reason.clone()}</p>
        }
        .into_any(),
        Some(PaneText::Ready(chapter)) => {
            source_paragraphs(book, pane, look, chapter, keys, number.as_deref(), focus, pick)
        }
        None => ().into_any(),
    };
    view! { <div style=style.to_style()>{overline}{body}</div> }.into_any()
}

#[expect(
    clippy::too_many_arguments,
    reason = "a view's inputs: the state, handles and signals it reads"
)]
fn source_paragraphs(
    book: BookId,
    pane: &str,
    look: &ScriptureLook,
    chapter: &PaneChapter,
    keys: &[String],
    number: Option<&str>,
    focus: Memo<Option<HelpFocus>>,
    pick: Callback<Option<String>>,
) -> AnyView {
    let number = number.map(str::to_owned);
    // The original is Hebrew or Greek by its book's testament; a gateway Bible reads as its
    // pane says (#1137).
    let look = if pane == "orig" {
        ScriptureLook::original(book.testament())
    } else {
        look.clone()
    };
    let waiting = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "color": "var(--uw-haze)",
        "font-style": "italic",
        "margin": 0,
        "margin-inline-end": ".3em",
    }
    .to_style();
    // tC4's `paragraphsOf` over the source keys, in order: a verse opens a paragraph when it
    // is the section's first, or a paragraph mark stands before its text; a key the pane lacks
    // runs on, saying the source is loading.
    let mut shown: Vec<Vec<String>> = Vec::new();
    for (i, key) in source_unit(keys, chapter).verses.into_iter().enumerate() {
        let opens = i == 0
            || chapter
                .verses
                .iter()
                .find(|v| v.key.as_str() == key)
                .is_some_and(|v| v.before.is_some() || v.lead.is_some());
        match shown.last_mut() {
            Some(para) if !opens => para.push(key),
            _ => shown.push(vec![key]),
        }
    }
    let pane = pane.to_owned();
    shown
        .into_iter()
        .map(|keys| {
            let body = keys
                .into_iter()
                .map(|k| {
                    let verse = chapter.verses.iter().find(|v| v.key.as_str() == k).cloned();
                    let text = match verse.filter(|v| !v.text.is_empty()) {
                        Some(verse) => {
                            let pane = pane.clone();
                            view! { {move || focus.with(|f| source_verse(&verse, &pane, f.as_ref()))}" " }.into_any()
                        }
                        None => view! { <span style=waiting.clone()>{t(keys::draft::SOURCES_LOAD, &[])}</span> }.into_any(),
                    };
                    let shown = number.clone().unwrap_or_else(|| k.clone());
                    view! { <span data-verse=k><VerseNumber n=shown />{text}</span> }
                })
                .collect_view();
            let on_click = move |e: web_sys::MouseEvent| pick.run(clicked_verse(&e));
            view! {
                <Paragraph
                    look=look.clone()
                    style=crate::css! { "margin": "0 0 10px" }
                    attrs=Attrs::from([("data-testid", "draft-source-text")])
                    on:click=on_click
                >
                    {body}
                </Paragraph>
            }
        })
        .collect_view()
        .into_any()
}

/// The key of the source verse a click fell on; none for a click between verses.
fn clicked_verse(e: &web_sys::MouseEvent) -> Option<String> {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())?
        .closest("[data-verse]")
        .ok()
        .flatten()?
        .get_attribute("data-verse")
}

/// tC4's `TargetCell`: the section's "Draft section" pill, its verses as paragraphs, and the
/// verse card under them while one of its verses is open. The paragraphs follow the chapter's
/// read; the card follows only which verse is open, so a refresh never closes it.
#[expect(
    clippy::too_many_arguments,
    reason = "a view's inputs: the state, handles and signals it reads"
)]
fn target_cell(
    s: &AppState,
    actions: &Actions,
    book: BookId,
    chapter: u16,
    text: Memo<Option<Arc<ChaptersView>>>,
    keys: &[String],
    span: &str,
    mode: Memo<UnitMode>,
    off: Signal<bool>,
    open: &Open,
    picked: RwSignal<Option<PickedUnit>>,
) -> AnyView {
    let mut style = cell();
    style.set("position", "relative");
    let head = crate::css! {
        "display": "flex",
        "align-items": "center",
        "justify-content": "flex-end",
        "margin-bottom": 6,
        "min-height": 14,
    };
    let editing = s.editing.clone();
    let open_verse = {
        let editing = editing.clone();
        let keys = keys.to_vec();
        Memo::new(move |_| {
            editing
                .with(|e| editing_verse(e, book, chapter))
                .filter(|v| keys.contains(v))
        })
    };
    // The row that holds a section card's first verse hosts the card, whatever the rows regroup
    // to meanwhile: the card keeps the verse set it was opened with (tC4's `startSection`).
    let open_section = {
        let (editing, keys) = (editing.clone(), keys.to_vec());
        Memo::new(move |_| {
            editing.with(|e| {
                editing_section(e, book, chapter)
                    .filter(|open| open.first().is_some_and(|first| keys.contains(first)))
                    .map(<[String]>::to_vec)
            })
        })
    };
    let pill = {
        let (span, keys, actions) = (span.to_owned(), keys.to_vec(), actions.clone());
        move || {
            let (span, keys, actions) = (span.clone(), keys.clone(), actions.clone());
            (mode.get() == UnitMode::Section).then(move || {
                // #728: a quiet pill at rest, so it reads as a button. It opens the section
                // card; while a card is open it is off, as the switch is.
                let style = Signal::derive(move || {
                    if off.get() {
                        crate::css::Css::new()
                    } else {
                        crate::css! { "color": "var(--accent)" }
                    }
                });
                // A press on an off pill keeps the focus in the open card.
                let hold = Callback::new(move |e: web_sys::PointerEvent| {
                    if off.get_untracked() {
                        e.prevent_default();
                    }
                });
                view! {
                    <Button
                        variant=ButtonVariant::Secondary
                        size=Size::Sm
                        disabled=off
                        style=style
                        on_pointer_down_capture=hold
                        on_click=Callback::new(move |_| {
                            // It picks the section also when the open is read-only and no card
                            // opens (#991).
                            if let Some(first) = keys.first() {
                                picked.set(Some(PickedUnit::Section(first.clone())));
                            }
                            actions.start_section(chapter, &keys);
                        })
                    >
                        {t(keys::draft::DRAFT_SECTION, &[("span", &span)])}
                    </Button>
                }
            })
        }
    };
    let dir = dir_of(s);
    let rows = {
        let keys = keys.to_vec();
        Memo::new(move |_| {
            text.with(|v| {
                let verses = v
                    .as_ref()
                    .and_then(|v| v.chapters.iter().find(|c| c.chapter == chapter))
                    .map(|c| c.verses.as_slice())
                    .unwrap_or_default();
                keys.iter()
                    .filter_map(|k| verses.iter().find(|v| v.key.as_str() == k).cloned())
                    .collect::<Vec<VerseRow>>()
            })
        })
    };
    // A click on a section's translation filters the helps to it without opening its card
    // (#991); a click while a card is open leaves the filter on that card. In Verse mode the
    // verse's own click picks it (`target_verse`).
    let pick = {
        let keys = keys.to_vec();
        move |_| {
            if let Some(unit) =
                PickedUnit::clicked(mode.get_untracked(), off.get_untracked(), &keys, None)
            {
                picked.set(Some(unit));
            }
        }
    };
    let target_look = {
        let s = s.clone();
        Memo::new(move |_| {
            text.with(|v| {
                let texts = v
                    .iter()
                    .flat_map(|v| v.chapters.iter())
                    .filter(|c| c.chapter == chapter)
                    .flat_map(|c| c.verses.iter())
                    .map(|v| v.text.as_str());
                s.target_look(first_with_letters(texts))
            })
        })
    };
    let paras = {
        let actions = actions.clone();
        move || {
            rows.with(|rows| {
                let refs: Vec<&VerseRow> = rows.iter().collect();
                // An undrafted verse has no letters: the chapter's first drafted text says
                // which script the project is written in.
                let look = target_look.get();
                target_paragraphs(&refs)
                    .into_iter()
                    .map(|(verses, level)| {
                        let body = verses
                            .into_iter()
                            .map(|v| {
                                target_verse(
                                    &actions, book, chapter, v, mode, open_verse, off, picked,
                                )
                            })
                            .collect_view();
                        view! {
                            <Paragraph
                                look=look.clone()
                                level=level
                                style=crate::css! { "margin": "0 0 10px" }
                                attrs=Attrs::from([("data-testid", "draft-target-text")])
                                on:click=pick.clone()
                            >
                                {body}
                            </Paragraph>
                        }
                    })
                    .collect_view()
            })
        }
    };
    let card = {
        let (actions, open, editing) = (actions.clone(), open.clone(), editing.clone());
        move || {
            let verse = open_verse.get()?;
            let key = editing.with_untracked(|e| match e {
                Editing::Verse(key) => Some(key.clone()),
                _ => None,
            })?;
            Some(view! {
                <VerseEditor key=key verse=verse text=text at=open.at.clone() chapter=chapter look=target_look.get_untracked() actions=actions.clone() />
            })
        }
    };
    let section_card = {
        let (actions, open) = (actions.clone(), open.clone());
        move |keys: Vec<String>| {
            let key = editing.with_untracked(|e| match e {
                Editing::Section { key, .. } => Some(key.clone()),
                _ => None,
            })?;
            Some(view! {
                <SectionEditor key=key keys=keys text=text at=open.at.clone() chapter=chapter dir=dir look=target_look.get_untracked() actions=actions.clone() />
            })
        }
    };
    // A section card replaces the whole cell, the pill and the paragraphs with it (tC4).
    let content = move || match open_section.get() {
        Some(keys) => section_card(keys).into_any(),
        None => view! {
            <div style=head.to_style()>{pill.clone()}</div>
            {paras.clone()}
            {card.clone()}
        }
        .into_any(),
    };
    let style = move || {
        let mut style = style.clone();
        if open_section.get().is_some() {
            style.extend(&filling_cell());
        }
        style.to_style()
    };
    view! { <div style=style>{content}</div> }.into_any()
}

/// tC4's `TargetVerse` with its number: the drafted words (a click revises the verse in Verse
/// mode), "Draft verse N", or "Editing below" while its card is open; a verse in conflict
/// carries the marker. A click picks the verse for the helps, also when the open is read-only
/// and no card opens (#991).
#[expect(
    clippy::too_many_arguments,
    reason = "a view's inputs: the state, handles and signals it reads"
)]
fn target_verse(
    actions: &Actions,
    book: BookId,
    chapter: u16,
    v: &VerseRow,
    mode: Memo<UnitMode>,
    open_verse: Memo<Option<String>>,
    off: Signal<bool>,
    picked: RwSignal<Option<PickedUnit>>,
) -> AnyView {
    let key = v.key.as_str().to_owned();
    let start = {
        let (actions, key) = (actions.clone(), key.clone());
        move || {
            if off.get_untracked() {
                return;
            }
            picked.set(Some(PickedUnit::Verse(key.clone())));
            actions.start_verse(chapter, &key);
        }
    };
    let number = view! { <VerseNumber n=key.clone() /> }.into_any();
    // One memo per verse: a keystroke redraws only the verse whose unsaved text it changes.
    let unsaved = {
        let (actions, key) = (SendWrapper::new(actions.clone()), key.clone());
        Memo::new(move |_| actions.unsaved_verse(book, chapter, &key))
    };
    let verse = {
        let (v, key) = (v.clone(), key.clone());
        move || {
            if open_verse.get().as_deref() == Some(key.as_str()) {
                let style = crate::css! {
                    "display": "inline-block",
                    "border-radius": "var(--radius-sm)",
                    "padding": "2px 10px",
                    "margin-inline-end": ".3em",
                    "background": "var(--surface-accent-soft)",
                    "font-family": "var(--font-ui)",
                    "font-size": "var(--fs-caption-lg)",
                    "letter-spacing": "var(--track-12-5)",
                    "font-weight": "var(--fw-bold)",
                    "color": "var(--text-accent)",
                    "vertical-align": "middle",
                };
                return Some(view! { <span style=style.to_style()>{t(keys::draft::EDITING_BELOW, &[])}</span> }.into_any());
            }
            let verse_mode = mode.get() == UnitMode::Verse;
            // A closed card whose save has not landed: its text, not the stored one, stays on
            // the page until it is stored (INV-NEVER-HIDE-UNSAVED-TEXT); an emptied verse shows
            // its pill, as an undrafted one does.
            let unsaved = unsaved.get();
            let cleared = unsaved.as_deref().is_some_and(|t| t.trim().is_empty());
            let unsaved = unsaved.filter(|t| !t.trim().is_empty());
            if (v.drafted && !cleared) || unsaved.is_some() {
                let word = crate::css! {
                    "display": "inline-block",
                    "border-radius": "var(--radius-xs)",
                    "padding": "0 .06em",
                }
                .to_style();
                let text = unsaved.as_deref().unwrap_or(&v.text);
                let words = shown_words(text)
                    .into_iter()
                    .map(|w| view! { <span data-i="quiet" style=word.clone()>{w.to_owned()}</span>" " })
                    .collect_view();
                let span = if verse_mode {
                    let start = start.clone();
                    leptos::html::span()
                        .attr("title", t(keys::draft::EDIT_VERSE, &[]))
                        .attr("style", "cursor: text;")
                        .on(leptos::ev::click, move |_| start())
                        .child(words)
                        .into_any()
                } else {
                    view! { <span>{words}</span> }.into_any()
                };
                return Some(span);
            }
            if !verse_mode {
                return None;
            }
            let start = start.clone();
            Some(draft_pill(
                t(keys::draft::DRAFT_VERSE, &[("n", &key)]),
                t(keys::draft::START_VERSE, &[]),
                crate::css! { "margin-inline-end": ".3em" },
                Callback::new(move |()| start()),
            ))
        }
    };
    match &v.words.marker {
        Some(marker) => {
            let review = {
                let (actions, conflict) = (actions.clone(), marker.conflict.clone());
                Callback::new(move |()| {
                    actions.open_review(tc_api::conflicts::ReviewTab::Text, Some(conflict.clone()));
                })
            };
            let place = format!("{chapter}:{key}");
            let reference = format!("{} {place}", book_name(book));
            view! {
                {conflict_verse(place, reference, marker.versions, number, verse.into_any(), off, review)}
                " "
            }
            .into_any()
        }
        None => view! { {number}{verse} }.into_any(),
    }
}

/// The author of the verse's record in each `Changed` frame of its open, for the notice.
fn listen_for_authors(
    at: Scope,
    record: tc_api::ids::RecordRef,
) -> StoredValue<Option<PersonLabel>> {
    let by: StoredValue<Option<PersonLabel>> = StoredValue::new(None);
    if let Some(runtime) = use_runtime() {
        let id = runtime.listen(move |frame| {
            let Event::Session {
                at: frame_at,
                event: SessionEvent::Changed { scope, .. },
            } = &frame.event
            else {
                return;
            };
            if *frame_at != at {
                return;
            }
            if let ChangeScope::Parts(parts) = scope
                && let Some(change) = parts.records.iter().find(|r| r.record == record)
            {
                by.try_set_value(change.by.clone());
            }
        });
        let runtime = SendWrapper::new(runtime);
        on_cleanup(move || runtime.unlisten(id));
    }
    by
}

/// The open verse's row and the session view of the read it came from.
fn row_of(
    text: &Option<Arc<ChaptersView>>,
    chapter: u16,
    verse: &str,
) -> Option<(VerseRow, ViewSeq)> {
    let view = text.as_ref()?;
    let row = view
        .chapters
        .iter()
        .find(|c| c.chapter == chapter)?
        .verses
        .iter()
        .find(|v| v.key.as_str() == verse)?
        .clone();
    Some((row, view.view))
}

/// tC4's `VerseEditor`: the editing card of one verse. Its text is the verse's whole words
/// (#786). Save stores it and then closes the card; Cancel durably discards its draft.
/// Blur and idle preserve the draft without committing the verse (#1061).
#[component]
fn VerseEditor(
    key: BufferKey,
    verse: String,
    text: Memo<Option<Arc<ChaptersView>>>,
    at: Scope,
    chapter: u16,
    look: ScriptureLook,
    actions: Actions,
) -> impl IntoView {
    let (Some(runtime), Some((row, view))) = (
        use_runtime(),
        text.with_untracked(|t| row_of(t, chapter, &verse)),
    ) else {
        return ().into_any();
    };
    let saves = runtime.saves().clone();
    let pair = {
        let at = at.clone();
        move |row: &VerseRow, view: ViewSeq| Pair {
            value: box_text(&row.words.value).to_owned(),
            token: row.words.token.clone(),
            view: Some(View::of(Some(&at), view)),
        }
    };
    // The card opens on the pair of the read its row came from (AD37).
    let opened = (row.words.value.clone(), row.words.token.clone());
    let field = TypedField::open(
        &saves,
        &key,
        FieldScope::Project(Some(at.clone())),
        pair(&row, view),
    );
    let by = listen_for_authors(at.clone(), row.record.clone());
    // A refresh of the chapter's read: the machine swaps the pair, keeps it back, or shows the
    // notice (6.3).
    {
        let field = field.clone();
        let current = Memo::new(move |_| text.with(|t| row_of(t, chapter, &verse)));
        Effect::new(move |_| {
            let Some((row, view)) = current.get() else {
                return;
            };
            if (row.words.value.clone(), row.words.token.clone()) == opened {
                return;
            }
            field.refresh(pair(&row, view), by.get_value());
        });
    }
    let notice = {
        let notice = field.notice();
        Memo::new(move |_| notice.get().map(|n| changed_while_typing(n.by.as_ref())))
    };
    let close = {
        let actions = actions.clone();
        Callback::new(move |()| actions.close_verse())
    };
    let ExplicitCard {
        save,
        cancel,
        saving,
        cancel_state,
    } = explicit_card(&saves, &key, close);
    // Escape moves the focus to Save, and neither saves nor closes.
    let to_save = {
        let node = field.node();
        Callback::new(move |()| {
            if let Some(button) = node
                .get_untracked()
                .and_then(|el| el.owner_document())
                .and_then(|doc| {
                    doc.query_selector("[data-testid='verse-save']")
                        .ok()
                        .flatten()
                })
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = button.focus();
            }
        })
    };
    let n = row.key.as_str().to_owned();
    let label = t(keys::draft::VERSE_LABEL, &[("n", &n)]);
    let header = view! {
        <Overline tone=OverlineTone::Accent>{t(keys::draft::DRAFTING, &[])}" "{n}</Overline>
    }
    .into_any();
    let notice_view = move || {
        notice.get().map(|text| {
            view! {
                <Callout tone=CalloutTone::Warn style=crate::css! { "margin-top": 8 } attrs=Attrs::from([("role", "status"), ("data-testid", "verse-changed-notice")])>
                    {text}
                </Callout>
            }
        })
    };
    let textarea = view! {
        <ScriptureEditor
            field=field
            format=ScriptureFormat::Verse
            look=look
            label=label
            placeholder=t(keys::draft::PLACEHOLDER, &[])
            focus=FocusOnOpen::AtStart
            on_escape=to_save
        />
        {notice_view}
    }
    .into_any();
    let cancel_style = crate::css! {
        "color": "var(--text-tertiary)",
        "font-size": "var(--fs-caption)",
        "letter-spacing": "var(--track-12)",
    };
    let footer = view! {
        <Button size=Size::Sm disabled=saving attrs=Attrs::from([("data-testid", "verse-save")]) on_click=Callback::new(move |_| save.run(()))>{t(keys::draft::SAVE_VERSE, &[])}</Button>
        <Button variant=ButtonVariant::Ghost style=cancel_style disabled=saving on_click=cancel>{move || {
            if cancel_state.with(|state| matches!(state, CancelState::Error(_))) { t(keys::app::RETRY, &[]) }
            else { t(keys::draft::CANCEL_VERSE, &[]) }
        }}</Button>
        {move || cancel_state.with(|state| match state {
            CancelState::Error(error) => Some(view! { <span role="alert" data-testid="verse-cancel-error">{error.message()}</span> }),
            CancelState::Idle | CancelState::Pending => None,
        })}
    }
    .into_any();
    editing_card(
        header,
        textarea,
        footer,
        FooterPress::KeepsFocus,
        CardHeight::Content,
        Attrs::default(),
    )
}

/// The toolbar's way into the conflict review: the open verse conflicts and the kept copies
/// of outside edits (`review_entry`), in Translate and in a story's Translate.
pub(super) fn review_entry_button(
    s: &AppState,
    actions: &Actions,
    at: Scope,
    conflicts: Signal<u32>,
    off: Signal<bool>,
) -> impl Fn() -> Option<AnyView> + Send + Sync + 'static {
    let sessions = s.server.sessions.clone();
    let entry = Memo::new(move |_| {
        let kept = sessions.with(|sessions| {
            sessions.iter().find(|s| s.at == at).map_or(0, |s| {
                s.outside.kept.len() + s.outside.read_only_changed.len()
            })
        });
        crate::app::outside::review_entry(conflicts.get(), kept)
    });
    let actions = actions.clone();
    move || {
        let (count, tab) = entry.get()?;
        let actions = actions.clone();
        conflicts_button(
            count,
            off,
            Callback::new(move |()| actions.open_review(tab, None)),
        )
    }
}
