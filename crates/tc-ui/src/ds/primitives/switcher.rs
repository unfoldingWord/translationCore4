//! Switcher.jsx: an exclusive row of options. Tabs and a segmented control are the same
//! object; `indicator` is how the selection is marked: an underline, a filled pill, or colour
//! alone.

use leptos::ev::{self, KeyboardEvent};
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::ds::{
    Attrs, Css, Indicator, Size, Tag, Text, TextRole, TextTone, Tone, Tooltip, element, spread,
};
use crate::roving::{Axis, Move, roving};
use crate::tab_form::{Shows, TabForm, shows, tab_form};

/// One option of a Switcher.
#[derive(Debug, Clone)]
pub struct SwitcherOption {
    pub value: String,
    pub label: String,
    /// A count after the label (a number of notes, …).
    pub count: Option<String>,
    /// May change while the option is on screen: tC4 turns Understand and Check off while an
    /// editing card is open in Translate (#698), and the tab stays the same node.
    pub disabled: Signal<bool>,
    /// Keyboard shortcut advertised to assistive technology (`aria-keyshortcuts`, #569).
    pub key_shortcuts: Option<String>,
    /// Drawn instead of the label when the labels do not fit one row, if every option of the
    /// Switcher has one (#1052).
    pub icon: Option<fn() -> AnyView>,
}

impl SwitcherOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            count: None,
            disabled: Signal::from(false),
            key_shortcuts: None,
            icon: None,
        }
    }

    #[must_use]
    pub fn icon(mut self, icon: fn() -> AnyView) -> Self {
        self.icon = Some(icon);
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

/// Whether the current tab's name in `list` is drawn shorter than it is.
fn measure_cut(list: &web_sys::Element, cut: RwSignal<bool>) {
    let now = list
        .query_selector("[role=\"tab\"][aria-selected=\"true\"] [data-name]")
        .ok()
        .flatten()
        .is_some_and(|n| n.scroll_width() > n.client_width());
    if now != cut.get_untracked() {
        cut.set(now);
    }
}

/// One option's inline style; the hidden row that measures the names draws it too.
fn item_css(
    size: Size,
    indicator: Indicator,
    grow: bool,
    on: bool,
    disabled: bool,
    face: Shows,
) -> Css {
    let pill = indicator == Indicator::Pill;
    let mut s = css! {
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
    };
    if face.icon && face.name {
        // The current tab among icons gives way, its name cut with "…" (owner, 2026-12-11).
        s.extend(&css! { "flex": "0 1 auto", "min-width": 0 });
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
        s.extend(&css! {
            // An icon alone takes less room, so the current tab's name fits beside the icons
            // at the helps panel's narrowest in every app language (#1052).
            "padding": if face.name { "14px 9px" } else { "14px 6px" },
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
    if disabled {
        s.set("color", "var(--disabled-fg)");
    }
    s
}

fn by_size(size: Size, sm: &'static str, md: &'static str, lg: &'static str) -> &'static str {
    match size {
        Size::Sm => sm,
        Size::Md => md,
        Size::Lg => lg,
    }
}

/// Arrow keys move the selection, as role="tablist" and a radio group both require; Tab
/// enters and leaves the whole control, because only the selected option is tabbable. In a
/// right-to-left row, Left moves to the next option.
///
/// When every option has an icon, the Switcher measures the row its labels need against the
/// room it has; with too little room every option shows its icon, and the selected one its
/// label too (#1052, [`tab_form`]).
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
    let options = StoredValue::new(options);
    let idx = move || {
        let v = value.get();
        options.with_value(|o| o.iter().position(|x| Some(&x.value) == v.as_ref()))
    };
    let all_icons = options.with_value(|o| !o.is_empty() && o.iter().all(|x| x.icon.is_some()));
    let form = RwSignal::new(TabForm::Names);
    // Whether the current tab's name is drawn cut: then its whole name is also its aria-label
    // and tooltip.
    let cut = RwSignal::new(false);
    let names_row = NodeRef::<html::Div>::new();
    if all_icons {
        Effect::new(move |_| {
            let Some(row) = names_row.get() else {
                return;
            };
            let Some(list) = row.parent_element().and_then(|w| w.parent_element()) else {
                return;
            };
            // A pill row is as wide as its options; its room is its container's.
            let room = if pill {
                list.parent_element()
            } else {
                Some(list.clone())
            };
            let measure = {
                let (row, list) = (row.clone(), list.clone());
                move || {
                    let available = room.as_ref().map_or(0, web_sys::Element::client_width);
                    let needed = row.get_bounding_client_rect().width();
                    let last = form.get_untracked();
                    let next = tab_form(needed, f64::from(available), true, last);
                    if next != last {
                        form.set(next);
                    }
                    measure_cut(&list, cut);
                }
            };
            measure();
            // A new current tab or form changes which name is drawn, not the row's size.
            Effect::new({
                let list = list.clone();
                move |_| {
                    form.track();
                    value.track();
                    measure_cut(&list, cut);
                }
            });
            let on_resize = Closure::<dyn FnMut()>::new(measure);
            let observer = web_sys::ResizeObserver::new(on_resize.as_ref().unchecked_ref()).ok();
            if let Some(o) = &observer {
                o.observe(&list);
                o.observe(&row);
            }
            let keep = send_wrapper::SendWrapper::new((on_resize, observer));
            on_cleanup(move || {
                let (_, observer) = keep.take();
                if let Some(o) = observer {
                    o.disconnect();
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
            .and_then(|t| window().get_computed_style(t).ok().flatten())
            .and_then(|s| s.get_property_value("direction").ok())
            .is_some_and(|d| d == "rtl");
        let key = match e.key().as_str() {
            "ArrowLeft" if rtl => "ArrowRight".to_owned(),
            "ArrowRight" if rtl => "ArrowLeft".to_owned(),
            k => k.to_owned(),
        };
        let Some(next) = Move::of_key(&key, Axis::Both).and_then(|step| roving(n, idx(), step))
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
        // A tab may sit inside its Tooltip's anchor, so the tabs are found by role.
        if let Some(button) = tabs
            .and_then(|t| t.query_selector_all("[role=\"tab\"]").ok())
            .and_then(|all| all.item(next as u32))
            && let Ok(button) = button.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = button.focus();
        }
    };

    let mut outer =
        css! { "display": if pill { "inline-flex" } else { "flex" }, "box-sizing": "border-box" };
    if pill {
        outer.extend(&css! { "gap": 3, "padding": 3, "background": "var(--fill-quiet-hover)", "border-radius": "var(--radius-pill)" });
    } else {
        outer.extend(&css! { "gap": 2, "padding-inline": 14, "border-bottom": "var(--stroke-hair) solid var(--border-hair)" });
    }
    outer.extend(&style);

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
                let show = {
                    let on = on.clone();
                    move || shows(form.get(), on(), on() && cut.get())
                };
                let item_style = {
                    let (on, show) = (on.clone(), show.clone());
                    move || {
                        item_css(size, indicator, grow, on(), disabled.get(), show()).to_style()
                    }
                };
                let count = o.count.clone().map(|c| {
                    let on = on.clone();
                    move || {
                        let c = c.clone();
                        view! { <Text role=TextRole::LabelNum tone=if on() { TextTone::Tone } else { TextTone::Faint }>{c}</Text> }
                    }
                });
                let (on_sel, on_tab, on_i) = (on.clone(), on.clone(), on.clone());
                let label = o.label.clone();
                let face = match o.icon {
                    Some(icon) if all_icons => {
                        let (s1, s2) = (show.clone(), show.clone());
                        view! {
                            <span style=move || if s1().icon { "display: inline-flex;" } else { "display: none;" }>{icon()}</span>
                            <span data-name="" style=move || {
                                let s = s2();
                                if !s.name {
                                    "display: none;"
                                } else if s.icon {
                                    "display: block; min-width: 0; overflow: hidden; text-overflow: ellipsis;"
                                } else {
                                    "display: inline-flex; align-items: center; gap: var(--control-gap);"
                                }
                            }>
                                {label.clone()}
                                {count}
                            </span>
                        }
                        .into_any()
                    }
                    _ => view! { {label.clone()} {count} }.into_any(),
                };
                let aria_label = {
                    let (show, label) = (show.clone(), label.clone());
                    move || (all_icons && show().hidden_name).then(|| label.clone())
                };
                let button = view! {
                    <button
                        type="button"
                        role="tab"
                        aria-label=aria_label
                        aria-selected=move || if on() { "true" } else { "false" }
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
                        {face}
                    </button>
                };
                if all_icons {
                    let hidden = {
                        let show = show.clone();
                        Signal::derive(move || !show().hidden_name)
                    };
                    let anchor = Signal::derive(move || {
                        let s = show();
                        if s.icon && s.name {
                            css! { "min-width": 0 }
                        } else {
                            Css::default()
                        }
                    });
                    view! { <Tooltip label=label hidden=hidden anchor_style=anchor>{button}</Tooltip> }.into_any()
                } else {
                    button.into_any()
                }
            })
            .collect_view()
    });

    // The labels in one row, unseen, for the measure: as wide as the row of names would be.
    let names = all_icons.then(|| {
        let mut row = css! { "display": "flex", "width": "max-content", "box-sizing": "border-box" };
        row.extend(&if pill {
            css! { "gap": 3, "padding": 3 }
        } else {
            css! { "gap": 2, "padding-inline": 14 }
        });
        let spans = options.with_value(|opts| {
            opts.iter()
                .map(|o| {
                    let count = o.count.clone().map(|c| view! { <Text role=TextRole::LabelNum>{c}</Text> });
                    view! { <span style=item_css(size, indicator, grow, false, false, shows(TabForm::Names, false, false)).to_style()>{o.label.clone()}{count}</span> }
                })
                .collect_view()
        });
        view! {
            <div aria-hidden="true" style="position: absolute; width: 0; height: 0; overflow: hidden; visibility: hidden; pointer-events: none;">
                <div node_ref=names_row style=row.to_style()>{spans}</div>
            </div>
        }
    });

    element(tag.unwrap_or("div".into()))
        .attr("role", "tablist")
        .attr("aria-label", label)
        .attr("aria-orientation", "horizontal")
        .attr("data-tone", tone.as_str())
        .attr("style", outer.to_style())
        .add_any_attr(spread(&attrs))
        .on(ev::keydown, on_key_down)
        .child((buttons, names))
}
