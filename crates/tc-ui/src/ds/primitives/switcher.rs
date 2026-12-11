//! Switcher.jsx: an exclusive row of options. Tabs and a segmented control are the same
//! object; `indicator` is how the selection is marked: an underline, a filled pill, or colour
//! alone.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use leptos::ev::{self, KeyboardEvent};
use leptos::prelude::*;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};

use crate::ds::{
    Attrs, Css, Indicator, Size, Tag, Text, TextRole, TextTone, Tone, Tooltip, element, spread,
};
use crate::roving::{Axis, Move, roving};
use crate::switcher::{TabForm, TabPresentation, tab_form, tab_presentation};

/// One option of a Switcher.
#[derive(Clone)]
pub struct SwitcherOption {
    pub value: String,
    pub label: String,
    /// A count after the label (a number of notes, …).
    pub count: Option<String>,
    /// Optional icon shown when the row switches to compact icon form (#1052).
    pub icon: Option<ViewFn>,
    /// May change while the option is on screen: tC4 turns Understand and Check off while an
    /// editing card is open in Translate (#698), and the tab stays the same node.
    pub disabled: Signal<bool>,
    /// Keyboard shortcut advertised to assistive technology (`aria-keyshortcuts`, #569).
    pub key_shortcuts: Option<String>,
}

impl SwitcherOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            count: None,
            icon: None,
            disabled: Signal::from(false),
            key_shortcuts: None,
        }
    }

    #[must_use]
    pub fn icon(mut self, icon: impl Fn() -> AnyView + Send + Sync + 'static) -> Self {
        self.icon = Some(ViewFn::from(icon));
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: impl Into<Signal<bool>>) -> Self {
        self.disabled = disabled.into();
        self
    }

    #[must_use]
    pub fn key_shortcuts(mut self, shortcuts: impl Into<String>) -> Self {
        self.key_shortcuts = Some(shortcuts.into());
        self
    }
}

fn by_size(size: Size, sm: &'static str, md: &'static str, lg: &'static str) -> &'static str {
    match size {
        Size::Sm => sm,
        Size::Md => md,
        Size::Lg => lg,
    }
}

fn outer_css(pill: bool, form: TabForm, extra: &Css) -> Css {
    let mut outer =
        css! { "display": if pill { "inline-flex" } else { "flex" }, "box-sizing": "border-box" };
    if pill {
        outer.extend(&css! {
            "gap": 3,
            "padding": 3,
            "background": "var(--fill-quiet-hover)",
            "border-radius": "var(--radius-pill)",
        });
    } else {
        let pad_inline = match form {
            TabForm::Names => 14,
            TabForm::Icons => 8,
        };
        outer.extend(&css! {
            "gap": 2,
            "padding-inline": pad_inline,
            "border-bottom": "var(--stroke-hair) solid var(--border-hair)",
        });
    }
    outer.extend(extra);
    outer
}

fn base_item_css(size: Size, grow: bool, disabled: bool) -> Css {
    css! {
        "box-sizing": "border-box",
        "font": "inherit",
        "font-family": "var(--font-ui)",
        "font-size": by_size(size, "var(--fs-caption)", "var(--fs-caption-lg)", "var(--fs-ui)"),
        "font-weight": "var(--fw-heavy)",
        "letter-spacing": by_size(size, "var(--track-12)", "var(--track-12-5)", "var(--track-13-5)"),
        "display": "inline-flex",
        "align-items": "center",
        "justify-content": "center",
        "gap": "var(--control-gap)",
        "white-space": "nowrap",
        "line-height": 1.2,
        "cursor": if disabled { "default" } else { "pointer" },
        "flex": if grow { "1 1 0" } else { "none" },
    }
}

fn available_row_width(el: &web_sys::Element, pill: bool) -> f64 {
    let total = el.get_bounding_client_rect().width();
    let borders = window()
        .get_computed_style(el)
        .ok()
        .flatten()
        .map_or(0.0, |s| {
            let parse = |prop: &str| {
                s.get_property_value(prop)
                    .ok()
                    .and_then(|v| v.strip_suffix("px").and_then(|n| n.parse::<f64>().ok()))
                    .unwrap_or(0.0)
            };
            parse("border-left-width") + parse("border-right-width")
        });
    // Always subtract the `Names`-form horizontal padding so switching into `Icons` never
    // changes the threshold used to evaluate whether names fit.
    let names_padding = if pill { 6.0 } else { 28.0 };
    (total - borders - names_padding).max(0.0)
}

/// Synchronously measures each option's full-name button width inside `el` and removes the
/// temporary probe before returning, leaving no hidden DOM nodes behind.
fn measure_name_widths(
    el: &web_sys::Element,
    labels: &[(String, Option<String>)],
    pill: bool,
    size: Size,
) -> Vec<f64> {
    let doc = document();
    let Ok(wrapper) = doc.create_element("div") else {
        return Vec::new();
    };
    let wrapper_css = css! {
        "position": "absolute",
        "top": 0,
        "left": 0,
        "width": 0,
        "height": 0,
        "overflow": "hidden",
        "visibility": "hidden",
        "pointer-events": "none",
    };
    let _ = wrapper.set_attribute("style", &wrapper_css.to_style());

    let Ok(strip) = doc.create_element("div") else {
        return Vec::new();
    };
    let strip_css = css! {
        "display": "inline-flex",
        "gap": if pill { 3 } else { 2 },
    };
    let _ = strip.set_attribute("style", &strip_css.to_style());

    let mut item_css = base_item_css(size, false, false);
    if pill {
        item_css.extend(&css! {
            "height": by_size(size, "var(--control-h-sm)", "var(--control-h-md)", "var(--control-h-lg)"),
            "padding-inline": "var(--action-px-sm)",
            "border": 0,
        });
    } else {
        item_css.extend(&css! {
            "padding": "14px 9px",
            "border": 0,
        });
    }
    let item_style = item_css.to_style();
    let count_style = css! {
        "font-size": "var(--fs-badge)",
        "font-weight": "var(--fw-heavy)",
        "letter-spacing": 0,
        "font-variant-numeric": "tabular-nums",
        "line-height": "var(--lh-ui)",
    }
    .to_style();

    let mut probes = Vec::with_capacity(labels.len());
    for (label, count) in labels {
        let Ok(probe) = doc.create_element("span") else {
            continue;
        };
        let _ = probe.set_attribute("style", &item_style);
        probe.set_text_content(Some(label));
        if let Some(c) = count
            && let Ok(count_el) = doc.create_element("span")
        {
            let _ = count_el.set_attribute("style", &count_style);
            count_el.set_text_content(Some(c));
            let _ = probe.append_child(&count_el);
        }
        let _ = strip.append_child(&probe);
        probes.push(probe);
    }

    let _ = wrapper.append_child(&strip);
    if el.append_child(&wrapper).is_err() {
        return Vec::new();
    }
    let widths = probes
        .iter()
        .map(|p| p.get_bounding_client_rect().width())
        .collect();
    let _ = el.remove_child(&wrapper);
    widths
}

/// Arrow keys move the selection, as role="tablist" and a radio group both require; Tab
/// enters and leaves the whole control, because only the selected option is tabbable.
#[component]
pub fn Switcher(
    #[prop(optional)] options: Vec<SwitcherOption>,
    #[prop(optional, into)] value: Signal<Option<String>>,
    #[prop(optional)] on_change: Option<Callback<String>>,
    #[prop(optional)] indicator: Indicator,
    #[prop(optional)] tone: Tone,
    #[prop(optional)] size: Size,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] grow: bool,
    #[prop(optional, into)] tag: Option<Tag>,
    #[prop(optional)] style: Css,
    #[prop(optional)] attrs: Attrs,
) -> impl IntoView {
    let pill = indicator == Indicator::Pill;
    let all_have_icons = !options.is_empty() && options.iter().all(|o| o.icon.is_some());
    let form = RwSignal::new(TabForm::Names);
    let active_truncated = RwSignal::new(false);
    let tablist = NodeRef::<leptos::tachys::html::element::Custom<Tag>>::new();
    let button_refs: Vec<NodeRef<leptos::html::Button>> =
        (0..options.len()).map(|_| NodeRef::new()).collect();
    let button_refs = StoredValue::new(button_refs);
    let label_refs: Vec<NodeRef<leptos::html::Span>> =
        (0..options.len()).map(|_| NodeRef::new()).collect();
    let label_refs = StoredValue::new(label_refs);
    let label_specs: Vec<(String, Option<String>)> = options
        .iter()
        .map(|o| (o.label.clone(), o.count.clone()))
        .collect();
    let options = StoredValue::new(options);

    let idx = move || {
        let v = value.get();
        options.with_value(|o| o.iter().position(|x| Some(&x.value) == v.as_ref()))
    };

    if all_have_icons {
        let refresh_truncated = move || {
            let is_truncated = if form.get_untracked() == TabForm::Icons {
                idx()
                    .and_then(|i| {
                        label_refs.with_value(|refs| refs.get(i).and_then(NodeRef::get_untracked))
                    })
                    .is_some_and(|span| span.scroll_width() > span.client_width())
            } else {
                false
            };
            if active_truncated.get_untracked() != is_truncated {
                active_truncated.set(is_truncated);
            }
        };

        Effect::new(move |_| {
            let _ = form.get();
            let _ = value.get();
            // Check truncation after Leptos commits the updated tab DOM and CSS flex layout.
            leptos::tachys::renderer::dom::queue_microtask(refresh_truncated);
        });

        Effect::new(move |_| {
            let Some(el) = tablist.get() else {
                return;
            };
            let el: web_sys::Element = el.into();
            let gap = if pill { 3.0 } else { 2.0 };
            let widths = Rc::new(RefCell::new(measure_name_widths(
                &el,
                &label_specs,
                pill,
                size,
            )));
            let update = {
                let el = el.clone();
                let widths = Rc::clone(&widths);
                move || {
                    let row_w = available_row_width(&el, pill);
                    let next = tab_form(&widths.borrow(), gap, row_w, true, form.get_untracked());
                    if form.get_untracked() != next {
                        form.set(next);
                    }
                    refresh_truncated();
                }
            };
            update();

            let on_resize = Closure::<dyn FnMut(js_sys::Array)>::new({
                let update = update.clone();
                move |_: js_sys::Array| update()
            });
            let observer = web_sys::ResizeObserver::new(on_resize.as_ref().unchecked_ref()).ok();
            if let Some(obs) = &observer {
                obs.observe(&el);
            }

            let alive = Rc::new(Cell::new(true));
            if let Ok(ready) = document().fonts().ready() {
                let el_fonts = el.clone();
                let widths_fonts = Rc::clone(&widths);
                let labels_fonts = label_specs.clone();
                let alive_fonts = Rc::clone(&alive);
                let cb = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
                    if !alive_fonts.get() {
                        return;
                    }
                    *widths_fonts.borrow_mut() =
                        measure_name_widths(&el_fonts, &labels_fonts, pill, size);
                    update();
                });
                let _ = ready.then(&cb);
                // Keep the one-shot callback alive until `fonts().ready()` resolves; `alive`
                // prevents touching disposed signals if the Switcher unmounts before then.
                cb.forget();
            }

            let cleanup = send_wrapper::SendWrapper::new((observer, on_resize, alive));
            on_cleanup(move || {
                let (observer, _on_resize, alive) = cleanup.take();
                alive.set(false);
                if let Some(obs) = observer {
                    obs.disconnect();
                }
            });
        });
    }

    let on_key_down = move |e: KeyboardEvent| {
        let n = options.with_value(Vec::len);
        let tabs = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let rtl = tabs
            .as_ref()
            .and_then(|el| window().get_computed_style(el).ok().flatten())
            .and_then(|s| s.get_property_value("direction").ok())
            .is_some_and(|d| d == "rtl");
        let Some(next) =
            Move::of_key_dir(&e.key(), Axis::Both, rtl).and_then(|step| roving(n, idx(), step))
        else {
            return;
        };
        e.prevent_default();
        let Some(opt) = options.with_value(|o| o.get(next).cloned()) else {
            return;
        };
        if opt.disabled.get_untracked() {
            return;
        }
        if let Some(cb) = on_change {
            cb.run(opt.value.clone());
        }
        if let Some(button) =
            button_refs.with_value(|refs| refs.get(next).and_then(NodeRef::get_untracked))
        {
            let _ = button.focus();
        }
    };

    let buttons = options.with_value(|opts| {
        opts.iter()
            .enumerate()
            .map(|(i, o)| {
                let v = o.value.clone();
                let on = {
                    let v = v.clone();
                    move || value.get().as_ref() == Some(&v)
                };
                let disabled = o.disabled;
                let pres = {
                    let on = on.clone();
                    move || {
                        if all_have_icons {
                            tab_presentation(form.get(), on())
                        } else {
                            TabPresentation::NameOnly
                        }
                    }
                };
                let item_style = {
                    let on = on.clone();
                    let pres = pres.clone();
                    move || {
                        let on = on();
                        let p = pres();
                        let mut s = base_item_css(size, grow, disabled.get());
                        if p == TabPresentation::IconAndName && !grow {
                            s.extend(&css! { "flex": "0 1 auto", "min-width": 0, "overflow": "hidden" });
                        }
                        if pill {
                            s.extend(&css! {
                                "height": by_size(size, "var(--control-h-sm)", "var(--control-h-md)", "var(--control-h-lg)"),
                                "padding-inline": "var(--action-px-sm)",
                                "border": 0,
                                "border-radius": "var(--radius-pill)",
                                "background": if on { "var(--tone-fill)" } else { "transparent" },
                                "color": if on { "var(--tone-on-fill)" } else { "var(--fg-muted)" },
                                "box-shadow": if on { "var(--shadow-raised)" } else { "none" },
                            });
                        } else {
                            let pad = match p {
                                TabPresentation::NameOnly => "14px 9px",
                                TabPresentation::IconAndName => "14px 8px",
                                TabPresentation::IconOnly => "14px 7px",
                            };
                            s.extend(&css! {
                                "padding": pad,
                                "border": 0,
                                "border-radius": 0,
                                "background": "transparent",
                                "color": if on { "var(--tone-text)" } else { "var(--fg-muted)" },
                                "box-shadow": if indicator == Indicator::None || !on {
                                    "none"
                                } else {
                                    "inset 0 calc(-1 * var(--stroke-control)) 0 0 var(--tone)"
                                },
                            });
                        }
                        if disabled.get() {
                            s.set("color", "var(--disabled-fg)");
                        }
                        s.to_style()
                    }
                };
                let count = o.count.clone().map(|c| {
                    let on = on.clone();
                    let pres = pres.clone();
                    move || {
                        pres().show_label().then(|| {
                            let c = c.clone();
                            view! { <Text role=TextRole::LabelNum tone=if on() { TextTone::Tone } else { TextTone::Faint }>{c}</Text> }
                        })
                    }
                });
                let icon_view = o.icon.clone().map(|ic| {
                    let pres = pres.clone();
                    move || pres().show_icon().then(|| ic.run())
                });
                let label_text = o.label.clone();
                let label_ref = label_refs.with_value(|refs| refs[i]);
                let label_view = {
                    let pres = pres.clone();
                    let label_text = label_text.clone();
                    move || {
                        pres().show_label().then(|| {
                            let text = label_text.clone();
                            if all_have_icons {
                                let ellipsis = css! {
                                    "min-width": 0,
                                    "overflow": "hidden",
                                    "text-overflow": "ellipsis",
                                    "white-space": "nowrap",
                                }
                                .to_style();
                                view! { <span node_ref=label_ref style=ellipsis>{text}</span> }
                                    .into_any()
                            } else {
                                text.into_any()
                            }
                        })
                    }
                };
                let is_truncated = {
                    let on = on.clone();
                    move || on() && active_truncated.get()
                };
                let aria_label = {
                    let pres = pres.clone();
                    let label_text = label_text.clone();
                    let is_truncated = is_truncated.clone();
                    move || pres().needs_aria_label(is_truncated()).then(|| label_text.clone())
                };
                let btn_ref = button_refs.with_value(|refs| refs[i]);
                let (on_sel, on_tab, on_i) = (on.clone(), on.clone(), on.clone());
                let button = view! {
                    <button
                        node_ref=btn_ref
                        type="button"
                        role="tab"
                        aria-selected=move || if on() { "true" } else { "false" }
                        aria-label=aria_label
                        aria-keyshortcuts=o.key_shortcuts.clone()
                        tabindex=move || if on_tab() || (idx().is_none() && i == 0) { "0" } else { "-1" }
                        disabled=move || disabled.get()
                        data-i=move || {
                            if disabled.get() {
                                None
                            } else if pill {
                                Some(if on_i() { "fill" } else { "quiet" })
                            } else {
                                Some("text")
                            }
                        }
                        data-selected=move || on_sel().then_some("true")
                        on:click=move |_| {
                            if !disabled.get_untracked()
                                && let Some(cb) = on_change {
                                    cb.run(v.clone());
                                }
                        }
                        style=item_style
                    >
                        {icon_view}
                        {label_view}
                        {count}
                    </button>
                };
                if all_have_icons {
                    let disabled_tip =
                        Signal::derive(move || !pres().needs_tooltip(is_truncated()));
                    view! {
                        <Tooltip label=label_text disabled=disabled_tip>
                            {button}
                        </Tooltip>
                    }
                    .into_any()
                } else {
                    button.into_any()
                }
            })
            .collect_view()
    });

    let outer = element(tag.unwrap_or("div".into()))
        .attr("role", "tablist")
        .attr("aria-label", label)
        .attr("aria-orientation", "horizontal")
        .attr("data-tone", tone.as_str())
        .add_any_attr(spread(&attrs))
        .on(ev::keydown, on_key_down)
        .child(buttons);
    if all_have_icons {
        outer
            .node_ref(tablist)
            .attr("style", move || {
                outer_css(pill, form.get(), &style).to_style()
            })
            .into_any()
    } else {
        outer
            .attr("style", outer_css(pill, TabForm::Names, &style).to_style())
            .into_any()
    }
}
