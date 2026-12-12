//! The one core of a field a translator types project text into (#1167,
//! INV-TYPED-TEXT-HAS-ONE-FIELD): a handle to one field of the save machine, and the wiring of
//! a design-system element to it. Every key reaches the draft buffer the same way from the
//! verse card, the section card, a story unit, both comment fields and the test probe, because
//! none of them wires an element itself. The two components on it are
//! [`ScriptureEditor`](super::scripture_editor::ScriptureEditor) and
//! [`CommentField`](super::comment_field::CommentField).

use leptos::ev::{CompositionEvent, FocusEvent, KeyboardEvent};
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use tc_api::ShownToken;
use tc_api::buffer::BufferKey;
use wasm_bindgen::JsCast;

use tc_api::shown::PersonLabel;

use crate::app::save::{FieldSave, FieldScope, Notice, Pair, Source};
use crate::app::web::Saves;
use std::sync::Arc;

use crate::app::typed::Typeable;

use crate::ds::{FieldEvents, FieldNode, Handler};

/// One open field of the save machine. It lives apart from its element: the card or box that
/// opens it closes it when it leaves, and the element may leave and come back meanwhile (the
/// section card's Place mode).
#[derive(Clone)]
pub struct TypedField {
    saves: SendWrapper<Saves>,
    key: BufferKey,
    shown: ArcRwSignal<String>,
    node: FieldNode,
}

/// The handlers run on the browser's one thread; the wrapper says so to the types, as
/// `SendWrapper<Saves>` does for the machine.
fn handler<E: 'static>(run: impl Fn(E) + 'static) -> Handler<E> {
    let run = SendWrapper::new(run);
    Arc::new(move |event| {
        let run = &*run;
        run(event)
    })
}

/// A hook from a closure of the owner's view.
pub fn hook<In: 'static, Out: 'static>(run: impl Fn(In) -> Out + 'static) -> Hook<In, Out> {
    let run = SendWrapper::new(run);
    Arc::new(move |input| {
        let run = &*run;
        run(input)
    })
}

/// What the field does with an input its owner saw first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Take,
    /// The input is not typed into the field (Understand's refusal to empty a comment).
    Skip,
}

/// What the field does with a blur its owner saw first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    Blur,
    /// The owner is gone (its box left the screen with the focus in it): the machine is not
    /// told.
    Gone,
}

/// A hook of a field's owner. It outlives the owner's view (see [`Handler`]), so it reads the
/// owner's signals with `try_…`.
pub type Hook<In, Out = ()> = Arc<dyn Fn(In) -> Out + Send + Sync>;

/// What the owner of a field adds to its wiring.
#[derive(Clone, Default)]
pub struct Hooks {
    /// Sees each input's text before it is typed.
    pub before_input: Option<Hook<String, Typing>>,
    /// Sees the element's text as the focus leaves, before the machine's blur. The text comes
    /// from the event: a card that closes blurs its field after the element is gone.
    pub before_blur: Option<Hook<String, Leaving>>,
    pub on_key: Option<Handler<KeyboardEvent>>,
}

/// When the field takes no typing: while its card's save runs, or while the project cannot be
/// written.
#[derive(Clone, Copy, Default)]
pub enum Locked {
    #[default]
    Never,
    /// Shown and selectable, takes no input (`readonly`).
    ReadOnly(Signal<bool>),
    /// Off (`disabled`).
    Disabled(Signal<bool>),
}

impl Locked {
    pub fn read_only(self) -> MaybeProp<bool> {
        match self {
            Self::ReadOnly(when) => MaybeProp::derive(move || Some(when.get())),
            Self::Never | Self::Disabled(_) => MaybeProp::default(),
        }
    }

    pub fn disabled(self) -> MaybeProp<bool> {
        match self {
            Self::Disabled(when) => MaybeProp::derive(move || Some(when.get())),
            Self::Never | Self::ReadOnly(_) => MaybeProp::default(),
        }
    }

    /// Whether the field takes typing now.
    pub fn typeable(self) -> Typeable {
        match self {
            Self::Never => Typeable::Open,
            // A key can arrive after the card that owns the signal is gone.
            Self::ReadOnly(when) | Self::Disabled(when) => match when.try_get_untracked() {
                Some(false) => Typeable::Open,
                Some(true) | None => Typeable::Held,
            },
        }
    }
}

/// Whether the element takes the focus when it comes on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusOnOpen {
    #[default]
    No,
    /// With the caret after the text, where the browser left it when the field's text was set
    /// on an empty element.
    Yes,
    /// With the caret at the start and the text scrolled to its top, as tC4's verse field.
    AtStart,
}

impl TypedField {
    /// Opens the field on the pair its editor shows (AD37). The owner in whose scope this runs
    /// closes it through the machine when it leaves.
    pub fn open(saves: &Saves, key: &BufferKey, scope: FieldScope, pair: Pair) -> Self {
        Self::mounted(saves, key, saves.open(key, scope, pair))
    }

    /// As [`open`](Self::open) for a section card: `rest` are the tokens of its other verses.
    pub fn open_over(
        saves: &Saves,
        key: &BufferKey,
        scope: FieldScope,
        pair: Pair,
        rest: Vec<ShownToken>,
    ) -> Self {
        Self::mounted(saves, key, saves.open_over(key, scope, pair, rest))
    }

    /// As [`open`](Self::open) for a comment, which has no token until its first save answers.
    pub fn open_comment(
        saves: &Saves,
        key: &BufferKey,
        scope: FieldScope,
        pair: Option<Pair>,
    ) -> Self {
        Self::mounted(saves, key, saves.open_comment(key, scope, pair))
    }

    /// As [`open`](Self::open) for the test probe, whose field stays open when its screen
    /// leaves, so a test can read what an unclosed field keeps.
    #[cfg(feature = "test-hooks")]
    pub fn open_unclosed(saves: &Saves, key: &BufferKey, scope: FieldScope, pair: Pair) -> Self {
        Self::held(saves, key, saves.open(key, scope, pair))
    }

    fn held(saves: &Saves, key: &BufferKey, shown: ArcRwSignal<String>) -> Self {
        Self {
            saves: SendWrapper::new(saves.clone()),
            key: key.clone(),
            shown,
            node: FieldNode::new(),
        }
    }

    fn mounted(saves: &Saves, key: &BufferKey, shown: ArcRwSignal<String>) -> Self {
        let field = Self::held(saves, key, shown);
        let leaving = field.clone();
        on_cleanup(move || leaving.saves.close(&leaving.key));
        field
    }

    /// The text the machine shows in the field.
    pub fn shown(&self) -> ArcRwSignal<String> {
        self.shown.clone()
    }

    /// The text in the element now, as typed. None while no element is on screen.
    pub fn typed_now(&self) -> Option<String> {
        let el = self.node.get_untracked()?;
        js_sys::Reflect::get(&el, &wasm_bindgen::JsValue::from_str("value"))
            .ok()?
            .as_string()
    }

    /// A text the program wrote: a key rule, Place, a tidy before a save, a Cancel.
    pub fn write(&self, text: &str) {
        self.saves.typed(&self.key, text, Source::Program);
    }

    /// As [`write`](Self::write), and the element shows it.
    pub fn replace(&self, text: &str) {
        self.shown.set(text.to_owned());
        self.write(text);
    }

    pub fn blur(&self) {
        self.saves.blur(&self.key);
    }

    /// The Save button, or Done.
    pub fn save(&self) {
        self.saves.save(&self.key);
    }

    /// See [`Saves::revert_comment`].
    pub fn revert_comment(&self) -> String {
        self.saves.revert_comment(&self.key)
    }

    /// A refresh of the field's value under its editor (AD37, 6.3).
    pub fn refresh(&self, pair: Pair, by: Option<PersonLabel>) {
        self.saves.refresh(&self.key, pair, by);
    }

    /// Refreshes the field with each new pair of `current`.
    pub fn follow(&self, current: Memo<Option<Pair>>) {
        let field = self.clone();
        Effect::new(move |_| {
            if let Some(pair) = current.get() {
                field.refresh(pair, None);
            }
        });
    }

    /// The machine's state of the field.
    pub fn state(&self) -> Memo<Option<FieldSave>> {
        let (field, changes) = (self.clone(), self.saves.changes());
        Memo::new(move |_| {
            changes.track();
            field.saves.state(&field.key)
        })
    }

    /// The notice of a change that arrived under typed text.
    pub fn notice(&self) -> Memo<Option<Notice>> {
        let (field, changes) = (self.clone(), self.saves.changes());
        Memo::new(move |_| {
            changes.track();
            field.saves.notice(&field.key)
        })
    }

    /// The handle to the element, for the design-system component that draws it.
    pub fn node(&self) -> FieldNode {
        self.node
    }

    /// Gives the element the focus once it is on screen.
    pub fn focus_on_open(&self, how: FocusOnOpen) {
        if how == FocusOnOpen::No {
            return;
        }
        let node = self.node;
        super::each_frame(1, move || {
            if let Some(el) = node.get_untracked() {
                if let Some(area) = el.dyn_ref::<web_sys::HtmlTextAreaElement>() {
                    if how == FocusOnOpen::AtStart {
                        let _ = area.set_selection_range(0, 0);
                        area.set_scroll_top(0);
                    } else {
                        let end = area.text_length();
                        let _ = area.set_selection_range(end, end);
                    }
                }
                let _ = el.focus();
            }
            false
        });
    }

    /// One owner: a field a person types project text into, wired to the save machine (typing, keystroke, input event, draft buffer, focus, blur, composition, verse editor, comment field)
    ///
    /// The wiring of an element to the field: every input to the draft buffer, the focus
    /// (which registers the element, so `boot.js` writes each keystroke before the app sees
    /// it), the blur, and the start of a composition, which counts as input (AD37).
    pub fn events(&self, hooks: Hooks) -> FieldEvents {
        let on_change = {
            let (field, hook) = (self.clone(), hooks.before_input);
            handler(move |event: web_sys::Event| {
                let text = event_target_value(&event);
                let typing = hook
                    .as_ref()
                    .map_or(Typing::Take, |hook| hook(text.clone()));
                if typing == Typing::Take {
                    field.saves.typed(&field.key, &text, Source::Input);
                }
            })
        };
        let on_focus = {
            let field = self.clone();
            handler(move |event: FocusEvent| {
                if let Some(element) = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    field.saves.focus(&field.key, &element);
                }
            })
        };
        let on_blur = {
            let (field, hook) = (self.clone(), hooks.before_blur);
            handler(move |event: FocusEvent| {
                let leaving = hook
                    .as_ref()
                    .map_or(Leaving::Blur, |hook| hook(event_target_value(&event)));
                if leaving == Leaving::Blur {
                    field.blur();
                }
            })
        };
        let on_composition_start = {
            let field = self.clone();
            handler(move |_: CompositionEvent| field.saves.composition(&field.key))
        };
        FieldEvents {
            on_change: Some(on_change),
            on_key_down: hooks.on_key,
            on_focus: Some(on_focus),
            on_blur: Some(on_blur),
            on_composition_start: Some(on_composition_start),
        }
    }
}
