//! BT Servant tab in the helps panel and its consent/clear modals (J33, #1116).

use std::sync::Arc;

use leptos::prelude::*;
use tc_api::bts::{BtsPlace, BtsScope, ThreadNotice};
use wasm_bindgen::JsCast;

use super::helps_panel::quoted;
use crate::app::bts::{
    AskFlow, BtsItemState, BtsThreadId, ConsentNeed, build_display_groups, merge_thread_turns,
    place_heading, place_placeholder,
};
use crate::app::bts_markdown::{MdBlock, MdSpan, parse_markdown};
use crate::app::web::{AppCtx, use_app};
use crate::attrs::Attrs;
use crate::ds::{
    Button, ButtonVariant, Callout, CalloutTone, Modal, ModalProps, Overline, Size, TextArea,
};
use crate::i18n::{keys, t};

/// BT Servant conversation and ask composer in the helps panel.
#[component]
pub fn BtsTab(place: Memo<Option<BtsPlace>>, scope: Memo<Option<BtsScope>>) -> impl IntoView {
    let Some(AppCtx { s, actions }) = use_app() else {
        return ().into_any();
    };

    // Load or switch thread whenever the open project or scope changes while the tab is mounted.
    {
        let project = s.project.clone();
        let actions = actions.clone();
        Effect::new(move |_| {
            let proj = project.get();
            let sc = scope.get();
            if let (Some(proj), Some(sc)) = (proj, sc) {
                actions.bts_load_thread(proj.at, proj.id, sc);
            }
        });
    }

    let status = {
        let bts = s.server.bts.clone();
        Memo::new(move |_| bts.get())
    };
    let root = crate::css! {
        "display": "flex",
        "flex-direction": "column",
        "flex": 1,
        "min-height": 0,
        "gap": 10,
    };
    let top_bar = crate::css! {
        "display": "flex",
        "align-items": "center",
        "justify-content": "flex-end",
        "flex": "none",
        "padding": "12px 16px 0",
    };
    let thread_scroll = crate::css! {
        "flex": 1,
        "min-height": 0,
        "overflow-y": "auto",
        "padding": "0 16px",
        "display": "flex",
        "flex-direction": "column",
        "gap": 12,
    };
    let composer = crate::css! {
        "flex": "none",
        "padding": "10px 16px 14px",
        "border-top": "var(--stroke-hair) solid var(--border-hair)",
        "background": "var(--surface-panel)",
        "display": "flex",
        "flex-direction": "column",
        "gap": 8,
    };

    let current_thread = {
        let project = s.project.clone();
        Memo::new(move |_| {
            let proj = project.get()?;
            let sc = scope.get()?;
            Some(BtsThreadId {
                project: proj.id,
                scope: sc,
            })
        })
    };

    let has_items = {
        let persisted_turns = s.bts.persisted_turns.clone();
        let local_turns = s.bts.local_turns.clone();
        let flow = s.bts.flow.clone();
        Memo::new(move |_| {
            !persisted_turns.with(Vec::is_empty)
                || current_thread.with(|cur| {
                    cur.as_ref().is_some_and(|thread| {
                        local_turns.with(|map| map.get(thread).is_some_and(|v| !v.is_empty()))
                    })
                })
                || flow.with(|f| matches!(f, AskFlow::Waiting { .. } | AskFlow::Streaming { .. }))
        })
    };

    let is_in_flight = {
        let flow = s.bts.flow.clone();
        Memo::new(move |_| flow.with(AskFlow::is_in_flight))
    };

    let draft_signal = {
        let flow = s.bts.flow.clone();
        Signal::derive(move || flow.with(|f| f.draft().to_owned()))
    };

    let can_send = {
        let flow = s.bts.flow.clone();
        Memo::new(move |_| {
            place.get().is_some() && !flow.with(|f| f.is_busy() || f.draft().trim().is_empty())
        })
    };

    let placeholder_signal = Signal::derive(move || {
        place
            .get()
            .map_or_else(|| t(keys::bts::EMPTY, &[]), place_placeholder)
    });

    let send_now = {
        let s = s.clone();
        let actions = actions.clone();
        move || {
            let (Some(proj), Some(pl)) = (s.project.get_untracked(), place.get_untracked()) else {
                return;
            };
            actions.bts_send(proj.at.clone(), proj.id, pl);
        }
    };

    let notices_view = {
        let notice = s.bts.notice.clone();
        let not_kept = s.bts.not_kept_notice.clone();
        move || {
            let set_aside = matches!(notice.get(), Some(ThreadNotice::SetAside));
            let no_save = not_kept.get();
            view! {
                {set_aside.then(|| view! {
                    <Callout tone=CalloutTone::Warn attrs=Attrs::from([("data-testid", "bts-set-aside")])>
                        {t(keys::bts::msg::SET_ASIDE, &[])}
                    </Callout>
                })}
                {no_save.then(|| view! {
                    <Callout tone=CalloutTone::Warn attrs=Attrs::from([("data-testid", "bts-not-kept")])>
                        {t(keys::bts::msg::NOT_KEPT, &[])}
                    </Callout>
                })}
            }
        }
    };

    let thread_view = {
        let persisted_turns = s.bts.persisted_turns.clone();
        let persisted_failures = s.bts.persisted_failures.clone();
        let local_turns = s.bts.local_turns.clone();
        let flow = s.bts.flow.clone();
        let s = s.clone();
        let actions = actions.clone();
        move || {
            let groups = persisted_turns.with(|persisted| {
                persisted_failures.with(|p_failures| {
                    local_turns.with(|local_map| {
                        flow.with(|flow| {
                            current_thread.with(|cur| {
                                let local = cur
                                    .as_ref()
                                    .and_then(|t| local_map.get(t))
                                    .map_or(&[][..], Vec::as_slice);
                                let (merged_turns, merged_failures) =
                                    merge_thread_turns(persisted, p_failures, local);
                                build_display_groups(
                                    &merged_turns,
                                    &merged_failures,
                                    flow,
                                    cur.as_ref(),
                                )
                            })
                        })
                    })
                })
            });
            if groups.is_empty() {
                let empty_style = crate::css! {
                    "font-size": "var(--fs-caption-lg)",
                    "color": "var(--text-tertiary)",
                    "margin": "8px 0 0",
                };
                return view! {
                    <p data-testid="bts-empty" style=empty_style.to_style()>{t(keys::bts::EMPTY, &[])}</p>
                }
                .into_any();
            }
            groups
                .into_iter()
                .map(|group| {
                    let heading = place_heading(group.place);
                    let items = group
                        .items
                        .into_iter()
                        .map(|item| render_item(&s, &actions, item))
                        .collect_view();
                    view! {
                        <div style=crate::css! { "display": "flex", "flex-direction": "column", "gap": 8 }.to_style()>
                            <Overline attrs=Attrs::from([("data-testid", "bts-place-heading")])>{heading}</Overline>
                            {items}
                        </div>
                    }
                })
                .collect_view()
                .into_any()
        }
    };

    let top_bar_style = top_bar.to_style();
    let thread_scroll_style = thread_scroll.to_style();
    let composer_style = composer.to_style();
    let root_style = root.to_style();

    (move || {
        if !status.get().available {
            return view! {
                <div style=crate::css! { "padding": 16 }.to_style()>
                    <Callout tone=CalloutTone::Info attrs=Attrs::from([("data-testid", "bts-not-set-up")])>
                        {t(keys::bts::msg::NOT_SET_UP, &[])}
                    </Callout>
                </div>
            }
            .into_any();
        }
        let send_click = send_now.clone();
        let send_enter = send_now.clone();
        let actions_clear = actions.clone();
        let actions_edit = actions.clone();
        let actions_stop = actions.clone();
        let top_bar_style = top_bar_style.clone();
        view! {
            <div style=root_style.clone()>
                {move || has_items.get().then(|| {
                    let actions_clear = actions_clear.clone();
                    view! {
                        <div style=top_bar_style.clone()>
                            <Button
                                size=Size::Sm
                                variant=ButtonVariant::Outline
                                attrs=Attrs::from([("data-testid", "bts-clear")])
                                on_click=Callback::new(move |_| actions_clear.bts_open_clear())
                            >
                                {t(keys::bts::CLEAR, &[])}
                            </Button>
                        </div>
                    }
                })}
                <div data-testid="bts-thread" style=thread_scroll_style.clone()>
                    {notices_view.clone()}
                    {thread_view.clone()}
                </div>
                <div
                    data-testid="bts-composer"
                    style=composer_style.clone()
                    on:keydown=move |e: web_sys::KeyboardEvent| {
                        if e.key() == "Enter" && !e.shift_key() && !e.is_composing() && !is_in_flight.get_untracked() {
                            e.prevent_default();
                            send_enter();
                        }
                    }
                >
                    <TextArea
                        dir="auto"
                        rows=2
                        value=draft_signal
                        placeholder=placeholder_signal
                        attrs=Attrs::from([("data-testid", "bts-input")])
                        on_change=Callback::new(move |e: web_sys::Event| {
                            if let Some(el) = e
                                .target()
                                .and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
                            {
                                actions_edit.bts_edit_draft(el.value());
                            }
                        })
                    />
                    <div style=crate::css! { "display": "flex", "justify-content": "flex-end", "gap": 8 }.to_style()>
                        {move || if is_in_flight.get() {
                            let actions_stop = actions_stop.clone();
                            view! {
                                <Button
                                    size=Size::Sm
                                    variant=ButtonVariant::Outline
                                    attrs=Attrs::from([("data-testid", "bts-stop")])
                                    on_click=Callback::new(move |_| actions_stop.bts_stop())
                                >
                                    {t(keys::bts::STOP, &[])}
                                </Button>
                            }
                            .into_any()
                        } else {
                            let send_click = send_click.clone();
                            view! {
                                <Button
                                    size=Size::Sm
                                    disabled=Signal::derive(move || !can_send.get())
                                    attrs=Attrs::from([("data-testid", "bts-send")])
                                    on_click=Callback::new(move |_| send_click())
                                >
                                    {t(keys::bts::SEND, &[])}
                                </Button>
                            }
                            .into_any()
                        }}
                    </div>
                </div>
            </div>
        }
        .into_any()
    })
    .into_any()
}

fn render_item(
    s: &crate::app::web::AppState,
    actions: &crate::app::web::Actions,
    item: crate::app::bts::BtsDisplayItem,
) -> impl IntoView {
    let q_style = crate::css! {
        "align-self": "flex-end",
        "max-width": "90%",
        "background": "var(--surface-muted)",
        "border": "var(--stroke-hair) solid var(--border)",
        "border-radius": "var(--radius-lg)",
        "padding": "8px 12px",
        "font-size": "var(--fs-ui-sm)",
        "line-height": "var(--lh-body)",
        "white-space": "pre-wrap",
        "overflow-wrap": "anywhere",
    };
    let a_card = crate::css! {
        "border": "var(--stroke) solid var(--border)",
        "border-radius": "var(--radius-lg)",
        "padding": 12,
        "background": "var(--surface-card)",
        "display": "flex",
        "flex-direction": "column",
        "gap": 6,
    };
    let from_style = crate::css! {
        "font-size": "var(--fs-caption)",
        "font-weight": "var(--fw-bold)",
        "color": "var(--text-tertiary)",
    };
    let body_style = crate::css! {
        "font-size": "var(--fs-ui-sm)",
        "line-height": "var(--lh-body)",
        "color": "var(--text-secondary)",
        "overflow-wrap": "anywhere",
    };
    let status_style = crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "color": "var(--text-tertiary)",
        "margin": 0,
    };

    let question = item.question.clone();
    let place = item.place;
    let body = match item.state {
        BtsItemState::Waiting { queued } => {
            let msg = t(
                if queued {
                    keys::bts::msg::QUEUED
                } else {
                    keys::bts::WORKING
                },
                &[],
            );
            view! {
                <p data-testid="bts-status" style=status_style.to_style()>{msg}</p>
            }
            .into_any()
        }
        BtsItemState::Streaming { so_far } => {
            let rendered = render_markdown(&so_far);
            view! {
                <div data-testid="bts-answer-body" dir="auto" style=body_style.to_style()>{rendered}</div>
            }
            .into_any()
        }
        BtsItemState::Answered { text } => {
            let rendered = render_markdown(&text);
            view! {
                <div data-testid="bts-answer-body" dir="auto" style=body_style.to_style()>{rendered}</div>
            }
            .into_any()
        }
        BtsItemState::Incomplete {
            so_far,
            message_key,
        } => {
            let partial = (!so_far.is_empty()).then(|| {
                let rendered = render_markdown(&so_far);
                view! { <div data-testid="bts-answer-body" dir="auto" style=body_style.to_style()>{rendered}</div> }
            });
            let retry_s = s.clone();
            let retry_actions = actions.clone();
            let retry_q = item.question;
            view! {
                {partial}
                <p data-testid="bts-turn-status" style=status_style.to_style()>{t(message_key, &[])}</p>
                <div>
                    <Button
                        size=Size::Sm
                        variant=ButtonVariant::Outline
                        attrs=Attrs::from([("data-testid", "bts-ask-again")])
                        on_click=Callback::new(move |_| {
                            if let Some(proj) = retry_s.project.get_untracked() {
                                retry_actions.bts_ask_again(proj.at.clone(), proj.id, place, retry_q.clone());
                            }
                        })
                    >
                        {t(keys::bts::ASK_AGAIN, &[])}
                    </Button>
                </div>
            }
            .into_any()
        }
    };

    view! {
        <div style=crate::css! { "display": "flex", "flex-direction": "column", "gap": 6 }.to_style()>
            <div data-testid="bts-question" dir="auto" style=q_style.to_style()>{question}</div>
            <div data-testid="bts-answer" style=a_card.to_style()>
                <span data-testid="bts-answer-from" style=from_style.to_style()>{t(keys::bts::FROM, &[])}</span>
                {body}
            </div>
        </div>
    }
}

fn render_markdown(input: &str) -> AnyView {
    parse_markdown(input)
        .into_iter()
        .map(render_block)
        .collect_view()
        .into_any()
}

fn render_block(block: MdBlock) -> AnyView {
    match block {
        MdBlock::Heading { level, spans } => {
            let fs = match level {
                1 => "var(--fs-ui-md)",
                2 => "var(--fs-ui-sm)",
                _ => "var(--fs-caption-lg)",
            };
            let style = crate::css! {
                "font-size": fs,
                "font-weight": "var(--fw-heavy)",
                "color": "var(--uw-ocean)",
                "margin": "8px 0 4px",
            };
            view! { <p style=style.to_style()>{render_spans(spans)}</p> }.into_any()
        }
        MdBlock::Paragraph { quote, spans } => {
            let style = crate::css! { "margin": "0 0 6px" };
            quoted(
                quote,
                view! { <p style=style.to_style()>{render_spans(spans)}</p> }.into_any(),
            )
        }
        MdBlock::BulletItem {
            quote,
            depth,
            spans,
        } => {
            let pad = 14 + 14 * u32::from(depth);
            let style = crate::css! {
                "margin": "0 0 4px",
                "padding-inline-start": pad,
            };
            quoted(
                quote,
                view! { <div style=style.to_style()>{"• "}{render_spans(spans)}</div> }.into_any(),
            )
        }
        MdBlock::NumberedItem {
            quote,
            depth,
            number,
            spans,
        } => {
            let pad = 14 + 14 * u32::from(depth);
            let style = crate::css! {
                "margin": "0 0 4px",
                "padding-inline-start": pad,
            };
            quoted(
                quote,
                view! { <div style=style.to_style()>{format!("{number}. ")}{render_spans(spans)}</div> }
                    .into_any(),
            )
        }
        MdBlock::CodeBlock { text } => {
            let style = crate::css! {
                "margin": "4px 0 8px",
                "padding": 8,
                "background": "var(--surface-muted)",
                "border-radius": "var(--radius-sm)",
                "overflow-x": "auto",
                "font-size": "var(--fs-caption-lg)",
            };
            view! { <pre style=style.to_style()><code>{text}</code></pre> }.into_any()
        }
        MdBlock::Table { rows } => {
            let table = crate::css! {
                "border-collapse": "collapse",
                "margin": "4px 0 8px",
                "font-size": "inherit",
            };
            let cell = crate::css! {
                "border": "var(--stroke-hair) solid var(--border)",
                "padding": "4px 8px",
                "text-align": "start",
                "vertical-align": "top",
            }
            .to_style();
            let body = rows
                .into_iter()
                .enumerate()
                .map(|(idx, row)| {
                    let cells = row
                        .into_iter()
                        .map(|spans| {
                            let inner = render_spans(spans);
                            if idx == 0 {
                                view! { <th style=cell.clone()>{inner}</th> }.into_any()
                            } else {
                                view! { <td style=cell.clone()>{inner}</td> }.into_any()
                            }
                        })
                        .collect_view();
                    view! { <tr>{cells}</tr> }
                })
                .collect_view();
            view! { <table style=table.to_style()><tbody>{body}</tbody></table> }.into_any()
        }
    }
}

fn render_spans(spans: Vec<MdSpan>) -> AnyView {
    spans
        .into_iter()
        .map(|span| match span {
            MdSpan::Text(s) => render_text_lines(&s),
            MdSpan::Bold(s) => view! { <strong>{s}</strong> }.into_any(),
            MdSpan::Italic(s) => view! { <em>{s}</em> }.into_any(),
            MdSpan::BoldItalic(s) => view! { <strong><em>{s}</em></strong> }.into_any(),
            MdSpan::Code(s) => view! { <code>{s}</code> }.into_any(),
            MdSpan::Link { label, href } => {
                let open_href = href.clone();
                view! {
                    <a
                        href=href
                        style="color: var(--accent); text-decoration: underline;"
                        on:click=move |e: web_sys::MouseEvent| {
                            e.prevent_default();
                            crate::app::web::bridge::open_external(&open_href);
                        }
                    >
                        {label}
                    </a>
                }
                .into_any()
            }
        })
        .collect_view()
        .into_any()
}

fn render_text_lines(text: &str) -> AnyView {
    text.split('\n')
        .enumerate()
        .map(|(idx, line)| {
            let line = line.to_owned();
            if idx == 0 {
                line.into_any()
            } else {
                view! { <br/>{line} }.into_any()
            }
        })
        .collect_view()
        .into_any()
}

/// One-time consent notice and clear-conversation confirmation modals.
#[component]
pub fn BtsModals() -> impl IntoView {
    let Some(AppCtx { s, actions }) = use_app() else {
        return ().into_any();
    };
    let show_notice = {
        let flow = s.bts.flow.clone();
        Memo::new(move |_| {
            flow.with(|f| {
                matches!(
                    f,
                    AskFlow::AskingConsent {
                        need: ConsentNeed::FirstNotice,
                        ..
                    }
                )
            })
        })
    };
    let show_clear = {
        let clear = s.bts.clear_confirm.clone();
        Memo::new(move |_| clear.get())
    };
    let body_style = crate::css! {
        "margin": 0,
        "font-size": "var(--fs-ui-sm)",
        "line-height": "var(--lh-body)",
        "color": "var(--text-body)",
    }
    .to_style();

    let notice_modal = {
        let actions = actions.clone();
        let body_style = body_style.clone();
        move || {
            let body_style = body_style.clone();
            show_notice.get().then(|| {
                let cancel = {
                    let actions = actions.clone();
                    Callback::new(move |()| actions.bts_consent_not_now())
                };
                let confirm = {
                    let actions = actions.clone();
                    Callback::new(move |()| actions.bts_consent_yes())
                };
                let footer: ChildrenFn = Arc::new(move || {
                    view! {
                        <Button
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "bts-notice-cancel")])
                            on_click=Callback::new(move |_| cancel.run(()))
                        >
                            {t(keys::bts::notice::CANCEL, &[])}
                        </Button>
                        <Button
                            attrs=Attrs::from([("data-testid", "bts-notice-confirm")])
                            on_click=Callback::new(move |_| confirm.run(()))
                        >
                            {t(keys::bts::notice::CONFIRM, &[])}
                        </Button>
                    }
                    .into_any()
                });
                let children: ChildrenFn = Arc::new(move || {
                    view! { <p style=body_style.clone()>{t(keys::bts::notice::BODY, &[])}</p> }
                        .into_any()
                });
                let on_close = {
                    let actions = actions.clone();
                    Callback::new(move |()| actions.bts_consent_not_now())
                };
                Modal(ModalProps {
                    title: Some((move || move || t(keys::bts::notice::TITLE, &[])).into()),
                    width: Some(460.into()),
                    close_label: Some(Signal::derive(|| t(keys::common::CLOSE, &[]))),
                    on_close: Some(on_close),
                    footer: Some(footer),
                    attrs: Attrs::from([("data-testid", "bts-notice-dialog")]),
                    children: Some(children),
                    ..Default::default()
                })
                .into_any()
            })
        }
    };

    let clear_modal = {
        let s = s.clone();
        let actions = actions.clone();
        move || {
            let body_style = body_style.clone();
            show_clear.get().then(|| {
                let cancel = {
                    let actions = actions.clone();
                    Callback::new(move |()| actions.bts_cancel_clear())
                };
                let confirm = {
                    let s = s.clone();
                    let actions = actions.clone();
                    Callback::new(move |()| {
                        if let (Some(proj), Some(thread)) =
                            (s.project.get_untracked(), s.bts.thread_id.get_untracked())
                        {
                            actions.bts_confirm_clear(proj.at, proj.id, thread.scope);
                        } else {
                            actions.bts_cancel_clear();
                        }
                    })
                };
                let footer: ChildrenFn = Arc::new(move || {
                    view! {
                        <Button
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "bts-clear-cancel")])
                            on_click=Callback::new(move |_| cancel.run(()))
                        >
                            {t(keys::bts::clear::CANCEL, &[])}
                        </Button>
                        <Button
                            attrs=Attrs::from([("data-testid", "bts-clear-confirm")])
                            on_click=Callback::new(move |_| confirm.run(()))
                        >
                            {t(keys::bts::clear::CONFIRM, &[])}
                        </Button>
                    }
                    .into_any()
                });
                let children: ChildrenFn = Arc::new(move || {
                    view! { <p style=body_style.clone()>{t(keys::bts::clear::BODY, &[])}</p> }
                        .into_any()
                });
                let on_close = {
                    let actions = actions.clone();
                    Callback::new(move |()| actions.bts_cancel_clear())
                };
                Modal(ModalProps {
                    title: Some((move || move || t(keys::bts::clear::TITLE, &[])).into()),
                    width: Some(440.into()),
                    close_label: Some(Signal::derive(|| t(keys::common::CLOSE, &[]))),
                    on_close: Some(on_close),
                    footer: Some(footer),
                    attrs: Attrs::from([("data-testid", "bts-clear-dialog")]),
                    children: Some(children),
                    ..Default::default()
                })
                .into_any()
            })
        }
    };

    view! {
        {notice_modal}
        {clear_modal}
    }
    .into_any()
}
