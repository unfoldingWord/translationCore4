//! New Bible (M2) and New Open Bible Stories (M3), `tC4:src/views/modals/NewBible.jsx` and
//! `NewObs.jsx`: one form, `np`. New Open Bible Stories has no versification. Create is C6's.
//!
//! When a chosen language's Door43 code is not one a project can hold, the Code box gets one it
//! can and one sentence says so (owner's answer to Q35); when none can be made, the box stays
//! empty and the sentence says why.
//!
//! New Bible first asks how to start (J9c, owner 2026-11-06; a change from tC4 in
//! `docs/DIFFERENCES.md`): blank, from USFM files, or from a Scripture Burrito (#845). From USFM
//! files, the files are picked and checked first; then the fields open with the versification
//! the files fit (H13), and Create makes the project and its books in one write. From a
//! Scripture Burrito (J9d), the `.zip` is opened and checked first; then the fields open filled
//! from its metadata, with its own versification kept and no choice shown (H13), the books and
//! the files it brings listed, and a name already in use flagged with Create off (#436).

use std::sync::Arc;

use leptos::prelude::*;
use tc_api::home::List;
use tc_api::refusal::CreateRefusal;
use tc_api::shown::Direction;

use super::language_name_field::LanguageNameField;
use crate::app::forms::{
    BurritoPick, CodeOffer, CopyrightKind, CreateGatewayState, LicenseKind, MdRow, MdRowState,
    NewKind, NewProjectForm, NewStart, NewStep, SCRIPT_FONTS, code_offer, is_default_english,
    md_problem_words,
};
use crate::app::web::{Actions, AppCtx, use_app, use_runtime};
use crate::ds::{
    Attrs, Button, ButtonVariant, Callout, CalloutTone, Corner, DropZone, Edge, Fill, FilterChip,
    IconButton, IconButtonVariant, OptionCard, Overline, Select, SelectOption, Status, StatusDot,
    Surface, Text, TextArea, TextField, TextRole, TextTone,
};
use crate::i18n::{book_name, keys, t};

fn note_style() -> String {
    crate::css! {
        "font-size": "var(--fs-caption-lg)",
        "letter-spacing": "var(--track-12-5)",
        "color": "var(--text-secondary)",
        "margin": "0 0 8px",
        "line-height": "var(--lh-body)",
    }
    .to_style()
}

/// New Bible, while `s.modal` is NewProject.
#[component]
pub fn NewBible() -> impl IntoView {
    new_project(NewKind::Bible)
}

/// New Open Bible Stories, while `s.modal` is NewObs.
#[component]
pub fn NewObs() -> impl IntoView {
    new_project(NewKind::Stories)
}

fn new_project(kind: NewKind) -> AnyView {
    let Some(AppCtx { s, actions }) = use_app() else {
        return ().into_any();
    };
    let bible = kind == NewKind::Bible;
    let np = s.new_project_form();
    let read = move |get: fn(&NewProjectForm) -> String| {
        Signal::derive(move || np.with(|np| np.as_ref().map(get).unwrap_or_default()))
    };
    let busy = {
        let np = s.new_project_form();
        Signal::derive(move || np.with(|np| np.as_ref().is_some_and(|np| np.busy)))
    };
    let step = Memo::new(move |_| np.with(|np| np.as_ref().map_or(NewStep::Details, |np| np.step)));
    // Every entry of the projects folder, for the name check of a project from a Burrito
    // (tC4 `nameClash`, #436).
    let listing = use_runtime().map(|runtime| runtime.cache().read(List {}));
    let name_in_use = Signal::derive(move || {
        let names: Vec<String> = listing
            .and_then(|list| {
                list.with(|l| {
                    l.value().map(|view| {
                        view.cards
                            .iter()
                            .map(|c| c.project.as_str().to_owned())
                            .chain(view.unusable.iter().map(|u| u.name.clone()))
                            .chain(view.others.iter().cloned())
                            .collect()
                    })
                })
            })
            .unwrap_or_default();
        np.with(|np| {
            np.as_ref()
                .is_some_and(|np| np.burrito_name_in_use(names.iter().map(String::as_str)))
        })
    });
    let create_disabled = Signal::derive(move || busy.get() || name_in_use.get());
    let next_disabled =
        Signal::derive(move || !np.with(|np| np.as_ref().is_some_and(NewProjectForm::files_ready)));
    let footer: ChildrenFn = {
        let actions = actions.clone();
        Arc::new(move || {
            let actions = actions.clone();
            (move || match step.get() {
                NewStep::Start => ().into_any(),
                NewStep::Burrito => {
                    let back = actions.clone();
                    view! {
                        <Button variant=ButtonVariant::Secondary on_click=Callback::new(move |_| back.np_back_to_start())>
                            {move || t(keys::importer::kind::BACK, &[])}
                        </Button>
                    }
                    .into_any()
                }
                NewStep::Files => {
                    let (back, next) = (actions.clone(), actions.clone());
                    view! {
                        <Button variant=ButtonVariant::Secondary on_click=Callback::new(move |_| back.np_back_to_start())>
                            {move || t(keys::importer::kind::BACK, &[])}
                        </Button>
                        <Button
                            disabled=next_disabled
                            attrs=Attrs::from([("data-testid", if bible { "nb-usfm-next" } else { "no-md-next" })])
                            on_click=Callback::new(move |_| next.np_files_next())
                        >
                            {move || t(keys::share_dialog::NEXT, &[])}
                        </Button>
                    }
                    .into_any()
                }
                NewStep::Details => {
                    let (cancel, create) = (actions.clone(), actions.clone());
                    let gw_state = Signal::derive(move || {
                        np.with(|np| {
                            np.as_ref()
                                .map(|np| np.gateway_state.clone())
                                .unwrap_or_default()
                        })
                    });
                    let cancel_disabled = Signal::derive(move || match gw_state.get() {
                        CreateGatewayState::Downloading { cancelling, .. } => cancelling,
                        CreateGatewayState::StartingDownload
                        | CreateGatewayState::Creating
                        | CreateGatewayState::AskingInternet => true,
                        CreateGatewayState::Idle => false,
                    });
                    let cancel_testid = if bible { "nb-cancel" } else { "no-cancel" };
                    view! {
                        <Button
                            variant=ButtonVariant::Secondary
                            disabled=cancel_disabled
                            attrs=Attrs::from([("data-testid", cancel_testid)])
                            on_click=Callback::new(move |_| {
                                if matches!(gw_state.get_untracked(), CreateGatewayState::Downloading { .. }) {
                                    cancel.cancel_create_download();
                                } else {
                                    cancel.close_modal();
                                }
                            })
                        >
                            {move || t(keys::new_bible::CANCEL, &[])}
                        </Button>
                        <Button
                            disabled=create_disabled
                            on_click=Callback::new(move |_| if bible { create.create_bible() } else { create.create_obs() })
                        >
                            {move || t(if bible { keys::new_bible::CREATE } else { keys::new_obs::CREATE }, &[])}
                        </Button>
                    }
                    .into_any()
                }
            })
            .into_any()
        })
    };
    let details: ChildrenFn = {
        let (actions, np) = (actions.clone(), s.new_project_form());
        let name = read(|np| np.name.clone());
        let code = read(|np| np.code.clone());
        let font = read(|np| np.font.clone());
        Arc::new(move || {
            let (actions, np) = (actions.clone(), np);
            let id = |part: &str| format!("{}-{part}", if bible { "nb" } else { "no" });
            let on_name = {
                let actions = actions.clone();
                Callback::new(move |e: web_sys::Event| {
                    let value = event_target_value(&e);
                    actions.patch_np(|np| np.name = value);
                })
            };
            let on_code = {
                let actions = actions.clone();
                Callback::new(move |e: web_sys::Event| {
                    let value = event_target_value(&e);
                    actions.patch_np(|np| np.type_code(value));
                })
            };
            let on_font = {
                let actions = actions.clone();
                Callback::new(move |value: String| actions.patch_np(|np| np.font = value))
            };
            let offer = {
                move || {
                    np.with(|np| {
                        let np = np.as_ref()?;
                        let text = match code_offer(np) {
                            CodeOffer::None => return None,
                            CodeOffer::Adjusted { door43, code } => t(
                                keys::new_bible::CODE_ADJUSTED,
                                &[("door43", &door43), ("code", &code)],
                            ),
                            CodeOffer::Unusable { door43 } => {
                                t(keys::new_bible::CODE_UNUSABLE, &[("door43", &door43)])
                            }
                        };
                        Some(view! {
                            <p data-testid="code-offer" style="font-size: var(--fs-caption); color: var(--text-secondary); margin: -6px 0 0; line-height: var(--lh-body);">
                                {text}
                            </p>
                        })
                    })
                }
            };
            let fonts: Vec<SelectOption> = SCRIPT_FONTS
                .iter()
                .map(|f| SelectOption::from(*f))
                .collect();
            let own =
                np.with_untracked(|np| np.as_ref().is_some_and(NewProjectForm::own_versification));
            let is_burrito =
                np.with_untracked(|np| np.as_ref().is_some_and(|np| np.burrito_found().is_some()));
            let versification = (bible && !own).then(|| versification(&actions, &np));
            let burrito_fields = is_burrito.then(|| burrito_meta_fields(&actions, &np));
            let in_use = move || {
                name_in_use.get().then(|| {
                    let abbr = np.with(|np| {
                        np.as_ref()
                            .and_then(|np| np.details().folder().ok())
                            .map(|folder| folder.to_string())
                            .unwrap_or_default()
                    });
                    view! {
                        <Callout tone=CalloutTone::Warn attrs=Attrs::from([("data-testid", "nb-name-in-use")])>
                            {crate::i18n::refusal_text(&CreateRefusal::NameInUse { abbr })}
                        </Callout>
                    }
                })
            };
            let error = {
                move || {
                    np.with(|np| np.as_ref().and_then(|np| np.error.clone())).map(|error| {
                        view! { <Callout tone=CalloutTone::Warn attrs=Attrs::from([("role", "alert")])>{error}</Callout> }
                    })
                }
            };
            view! {
                <TextField
                    id=id("name")
                    label=Signal::derive(move || t(if bible { keys::new_bible::NAME } else { keys::new_obs::NAME }, &[]))
                    value=name
                    invalid=name_in_use
                    placeholder=untrack(|| t(if bible { keys::new_bible::NAME_PLACEHOLDER } else { keys::new_obs::NAME_PLACEHOLDER }, &[]))
                    on_change=on_name
                />
                {in_use}
                <div style="display: grid; grid-template-columns: 1fr 130px; gap: 12px;">
                    <LanguageNameField id=if bible { "nb-lang" } else { "no-lang" } />
                    <TextField
                        id=id("code")
                        label=Signal::derive(move || t(keys::new_bible::CODE, &[]))
                        value=code
                        placeholder=untrack(|| t(keys::new_bible::CODE_PLACEHOLDER, &[]))
                        on_change=on_code
                    />
                </div>
                {offer}
                {direction(&actions, &np)}
                {(!np.with_untracked(|np| np.as_ref().is_some_and(NewProjectForm::burrito_has_pins))).then(|| gateway_picker(&actions, &np, bible, busy))}
                <Select
                    id=id("font")
                    label=Signal::derive(move || t(keys::new_bible::FONT, &[]))
                    value=Signal::derive(move || Some(font.get()))
                    on_change=on_font
                    options=fonts
                />
                {versification}
                {burrito_fields}
                {from_files(&np)}
                {from_markdown(&np)}
                {from_burrito(&np)}
                {error}
            }
            .into_any()
        })
    };
    let children: ChildrenFn = {
        let actions = actions.clone();
        Arc::new(move || {
            let (actions, details) = (actions.clone(), details.clone());
            (move || match step.get() {
                NewStep::Start => start_step(&actions, bible).into_any(),
                NewStep::Burrito => burrito_step(&actions, &np).into_any(),
                NewStep::Files => {
                    if bible {
                        let rows = Signal::derive(move || {
                            np.with(|np| np.as_ref().map(NewProjectForm::rows).unwrap_or_default())
                        });
                        let error = Signal::derive(move || {
                            np.with(|np| np.as_ref().and_then(|np| np.error.clone()))
                        });
                        super::add_book::usfm_step(&actions, rows, error, "nb").into_any()
                    } else {
                        obs_markdown_step(&actions, &np).into_any()
                    }
                }
                NewStep::Details => details().into_any(),
            })
            .into_any()
        })
    };
    let close = actions.clone();
    let (title, subtitle) = if bible {
        (keys::new_bible::TITLE, keys::new_bible::SUBTITLE)
    } else {
        (keys::new_obs::TITLE, keys::new_obs::SUBTITLE)
    };
    let subtitle = move || {
        move || match step.get() {
            NewStep::Start => t(keys::new_bible::START_SUBTITLE, &[]),
            NewStep::Files | NewStep::Burrito | NewStep::Details => t(subtitle, &[]),
        }
    };
    crate::ds::Modal(crate::ds::ModalProps {
        title: Some((move || move || t(title, &[])).into()),
        subtitle: Some(subtitle.into()),
        close_label: Some(Signal::derive(|| t(keys::new_bible::CLOSE, &[]))),
        on_close: Some(Callback::new(move |()| close.close_modal())),
        closable: Signal::derive(move || !busy.get()),
        footer: Some(footer),
        footer_shown: Some(Signal::derive(move || step.get() != NewStep::Start)),
        children: Some(children),
        ..Default::default()
    })
    .into_any()
}

/// How New Bible or New Open Bible Stories starts: a card for each way.
fn start_step(actions: &Actions, bible: bool) -> impl IntoView + use<> {
    let prefix = if bible { "nb" } else { "no" };
    let options = if bible {
        NewStart::ALL.as_slice()
    } else {
        NewStart::OBS.as_slice()
    };
    let cards = options
        .iter()
        .copied()
        .map(|start| {
            let actions = actions.clone();
            let icon: crate::ds::Content = match start.icon_key() {
                Some(key) => (move || t(key, &[])).into(),
                None => "+".into(),
            };
            let (title, desc) = match start {
                NewStart::Blank => (
                    keys::new_bible::START_BLANK,
                    if bible {
                        keys::new_bible::START_BLANK_DESC
                    } else {
                        keys::new_obs::START_BLANK_DESC
                    },
                ),
                NewStart::Usfm => (
                    keys::new_bible::START_USFM,
                    keys::importer::kind::usfm::DESC,
                ),
                NewStart::Burrito => (
                    keys::new_bible::START_BURRITO,
                    keys::importer::kind::burrito::DESC,
                ),
                NewStart::Markdown => (
                    keys::new_obs::START_MARKDOWN,
                    keys::new_obs::START_MARKDOWN_DESC,
                ),
            };
            view! {
                <OptionCard
                    icon=icon
                    title=move || t(title, &[])
                    description=move || t(desc, &[])
                    trailing="→"
                    attrs=Attrs::new().with("data-testid", format!("{prefix}-start-{}", start.id()))
                    on_click=Callback::new(move |_| actions.np_choose_start(start))
                />
            }
        })
        .collect_view();
    view! {
        <div style="display: flex; flex-direction: column; gap: 10px; padding-bottom: 18px;">
            {cards}
        </div>
    }
}

fn md_row_words(row: &MdRow) -> String {
    match &row.state {
        MdRowState::Reading => t(keys::new_obs::MD_READING, &[]),
        MdRowState::Stories(stories) => {
            if let [only] = stories.as_slice() {
                t(keys::new_obs::MD_ONE_STORY, &[("story", &only.to_string())])
            } else {
                let list = stories
                    .iter()
                    .take(6)
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let list = if stories.len() > 6 {
                    format!("{list}, …")
                } else {
                    list
                };
                t(
                    keys::new_obs::MD_STORIES_COUNT,
                    &[("count", &stories.len().to_string()), ("stories", &list)],
                )
            }
        }
        MdRowState::Refused(problem) => md_problem_words(problem, &row.name),
        MdRowState::Unreadable(reason) => reason.clone(),
    }
}

fn md_row(actions: &Actions, row: MdRow) -> impl IntoView + use<> {
    let valid = matches!(row.state, MdRowState::Stories(_) | MdRowState::Reading);
    let remove = {
        let actions = actions.clone();
        let id = row.id;
        Callback::new(move |_| actions.np_remove_md_file(id))
    };
    let words = md_row_words(&row);
    let tone = if valid {
        TextTone::Muted
    } else {
        TextTone::Default
    };
    view! {
        <Surface
            fill=Fill::Card
            border=Edge::Line
            radius=Corner::Md
            pad="10px 10px 10px 14px"
            attrs=Attrs::new()
                .with("data-testid", "no-md-file")
                .with("data-status", if valid { "valid" } else { "refused" })
        >
            <div style="display: flex; align-items: baseline; gap: 10px;">
                <StatusDot status=if valid { Status::Valid } else { Status::Warn } size=8.0 />
                <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px;">
                    <Text role=TextRole::Strong truncate=true>{row.name.clone()}</Text>
                    <Text role=TextRole::Caption tone=tone>{words}</Text>
                </div>
                <IconButton
                    variant=IconButtonVariant::Plain
                    title=t(keys::importer::files::REMOVE, &[])
                    on_click=Callback::new(move |_| remove.run(()))
                >
                    "✕"
                </IconButton>
            </div>
        </Surface>
    }
}

fn obs_markdown_step(
    actions: &Actions,
    np: &Signal<Option<NewProjectForm>>,
) -> impl IntoView + use<> {
    let file_input: NodeRef<leptos::html::Input> = NodeRef::new();
    let folder_input: NodeRef<leptos::html::Input> = NodeRef::new();
    let pick_files = {
        let actions = actions.clone();
        move |files: Option<web_sys::FileList>| {
            if let Some(list) = files {
                actions.np_md_files(list, false);
            }
        }
    };
    let pick_folder = {
        let actions = actions.clone();
        move |files: Option<web_sys::FileList>| {
            if let Some(list) = files {
                actions.np_md_files(list, true);
            }
        }
    };
    let on_files_change = {
        let pick_files = pick_files.clone();
        move |_| {
            if let Some(input) = file_input.get() {
                pick_files(input.files());
                input.set_value("");
            }
        }
    };
    let on_folder_change = {
        move |_| {
            if let Some(input) = folder_input.get() {
                pick_folder(input.files());
                input.set_value("");
            }
        }
    };
    let on_drop = move |event: web_sys::DragEvent| {
        event.prevent_default();
        pick_files(event.data_transfer().and_then(|transfer| transfer.files()));
    };
    let click_files = Callback::new(move |_: web_sys::Event| {
        if let Some(input) = file_input.get() {
            input.click();
        }
    });
    let click_folder = Callback::new(move |_: web_sys::MouseEvent| {
        if let Some(input) = folder_input.get() {
            input.click();
        }
    });
    Effect::new(move |_| {
        if let Some(input) = folder_input.get() {
            let _ = input.set_attribute("webkitdirectory", "");
        }
    });
    let np_signal = *np;
    let rows = {
        let actions = actions.clone();
        move || {
            np_signal
                .with(|np| np.as_ref().map(|np| np.markdown.rows()).unwrap_or_default())
                .into_iter()
                .map(|row| md_row(&actions, row))
                .collect_view()
        }
    };
    let error = move || {
        np_signal
            .with(|np| np.as_ref().and_then(|np| np.error.clone()))
            .map(|error| {
                view! { <Callout tone=CalloutTone::Warn attrs=Attrs::from([("role", "alert")])>{error}</Callout> }
            })
    };
    view! {
        <div
            data-testid="no-md"
            style="display: flex; flex-direction: column; gap: 14px; padding-bottom: 18px;"
            on:dragover=move |event: web_sys::DragEvent| event.prevent_default()
            on:drop=on_drop
        >
            <input
                node_ref=file_input
                type="file"
                multiple
                accept=".md,.zip"
                data-testid="no-md-input"
                hidden
                on:change=on_files_change
            />
            <input
                node_ref=folder_input
                type="file"
                multiple
                data-testid="no-md-folder-input"
                hidden
                on:change=on_folder_change
            />
            <DropZone
                title=t(keys::new_obs::MD_DROP, &[])
                hint=t(keys::new_obs::MD_HINT, &[])
                attrs=Attrs::new().with("data-testid", "no-md-drop")
                on_click=click_files
            />
            <div style="display: flex; justify-content: flex-start;">
                <Button
                    variant=ButtonVariant::Secondary
                    attrs=Attrs::from([("data-testid", "no-md-folder")])
                    on_click=click_folder
                >
                    {move || t(keys::new_obs::MD_CHOOSE_FOLDER, &[])}
                </Button>
            </div>
            {rows}
            {error}
        </div>
    }
}

/// From a Scripture Burrito (J9d): the `.zip` is picked or dropped, then opened and checked;
/// a refusal says why, and work for a project offers Receive work instead.
fn burrito_step(actions: &Actions, np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let input = NodeRef::<leptos::html::Input>::new();
    let pick = {
        let actions = actions.clone();
        move |list: Option<web_sys::FileList>| {
            if let Some(file) = list.and_then(|list| list.get(0)) {
                actions.np_pick_burrito(file);
            }
        }
    };
    let on_change = {
        let pick = pick.clone();
        move |_| {
            if let Some(input) = input.get() {
                pick(input.files());
                // The same file can be chosen again after it was refused.
                input.set_value("");
            }
        }
    };
    let on_drop = move |event: web_sys::DragEvent| {
        event.prevent_default();
        pick(event.data_transfer().and_then(|transfer| transfer.files()));
    };
    let click = Callback::new(move |_: web_sys::Event| {
        if let Some(input) = input.get() {
            input.click();
        }
    });
    let np = *np;
    let busy = Signal::derive(move || np.with(|np| np.as_ref().is_some_and(|np| np.busy)));
    let status = {
        let actions = actions.clone();
        move || {
            let pick = np.with(|np| np.as_ref().map(|np| np.burrito.clone()))?;
            Some(match pick {
                BurritoPick::Reading { name, .. } => view! {
                    <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "nb-burrito-reading")])>
                        {t(keys::new_bible::BURRITO_READING, &[("file", &name)])}
                    </Text>
                }
                .into_any(),
                BurritoPick::Refused { error, receive, .. } => {
                    let actions = actions.clone();
                    let receive = receive.then(|| view! {
                        <Button
                            variant=ButtonVariant::Secondary
                            attrs=Attrs::from([("data-testid", "nb-burrito-receive")])
                            on_click=Callback::new(move |_| actions.np_receive_instead())
                        >
                            {move || t(keys::home::RECEIVE_WORK, &[])}
                        </Button>
                    });
                    view! {
                        <Callout tone=CalloutTone::Warn attrs=Attrs::from([("role", "alert"), ("data-testid", "nb-burrito-refused")])>
                            {error}
                        </Callout>
                        {receive}
                    }
                    .into_any()
                }
                BurritoPick::None | BurritoPick::Read { .. } => return None,
            })
        }
    };
    view! {
        <div
            data-testid="nb-burrito"
            style="display: flex; flex-direction: column; gap: 14px; padding-bottom: 18px;"
            on:dragover=move |event: web_sys::DragEvent| event.prevent_default()
            on:drop=on_drop
        >
            <input
                node_ref=input
                type="file"
                accept=".zip"
                data-testid="nb-burrito-input"
                hidden
                on:change=on_change
            />
            <DropZone
                title=t(keys::importer::kind::burrito::DROP, &[])
                hint=t(keys::importer::kind::burrito::HINT, &[])
                disabled=busy
                attrs=Attrs::new().with("data-testid", "nb-burrito-drop")
                on_click=click
            />
            {status}
        </div>
    }
}

/// Abbreviation, copyright and carried license files of a Scripture Burrito (#951).
fn burrito_meta_fields(
    actions: &Actions,
    np: &Signal<Option<NewProjectForm>>,
) -> impl IntoView + use<> {
    let np_signal = *np;
    let abbr = Signal::derive(move || {
        np_signal.with(|np| {
            np.as_ref()
                .and_then(NewProjectForm::burrito_meta)
                .map(|meta| meta.abbreviation.clone())
                .unwrap_or_default()
        })
    });
    let on_abbr = {
        let actions = actions.clone();
        Callback::new(move |e: web_sys::Event| {
            let value = event_target_value(&e);
            actions.patch_np(|np| {
                if let Some(meta) = np.burrito_meta_mut() {
                    meta.abbreviation = value;
                }
            });
        })
    };
    let kind_chip = |kind: CopyrightKind, label: crate::i18n::Key, testid: &'static str| {
        let (actions, np) = (actions.clone(), np_signal);
        let selected = Signal::derive(move || {
            np.with(|np| {
                np.as_ref()
                    .and_then(NewProjectForm::burrito_meta)
                    .is_some_and(|meta| meta.copyright_kind == kind)
            })
        });
        view! {
            <FilterChip
                selected=selected
                style=crate::css! { "border-radius": "var(--radius-md)" }
                attrs=Attrs::from([("data-testid", testid)])
                on_click=Callback::new(move |_| {
                    actions.patch_np(|np| {
                        if let Some(meta) = np.burrito_meta_mut() {
                            meta.copyright_kind = kind;
                        }
                    });
                })
            >
                {move || t(label, &[])}
            </FilterChip>
        }
    };
    let copyright_kind = Memo::new(move |_| {
        np_signal.with(|np| {
            np.as_ref()
                .and_then(NewProjectForm::burrito_meta)
                .map(|meta| meta.copyright_kind)
        })
    });
    let copyright_body = {
        let actions = actions.clone();
        move || {
            match copyright_kind.get()? {
            CopyrightKind::ShortStatements => {
                Some(burrito_statements(&actions, np_signal).into_any())
            }
            CopyrightKind::Licenses => Some(burrito_licenses(&actions, np_signal).into_any()),
            CopyrightKind::PublicDomain => Some(
                view! {
                    <div style="margin-top: 8px;">
                        <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "nb-copyright-pd-note")])>
                            {move || t(keys::new_bible::COPYRIGHT_PUBLIC_DOMAIN_NOTE, &[])}
                        </Text>
                    </div>
                }
                .into_any(),
            ),
        }
        }
    };
    view! {
        <TextField
            id="nb-abbreviation"
            label=Signal::derive(move || t(keys::new_bible::ABBREVIATION, &[]))
            value=abbr
            placeholder=untrack(|| t(keys::new_bible::ABBREVIATION_PLACEHOLDER, &[]))
            attrs=Attrs::from([("data-testid", "nb-abbreviation")])
            on_change=on_abbr
        />
        <div>
            <Overline tag="span" style=crate::css! { "display": "block", "margin-bottom": 6 }>
                {move || t(keys::new_bible::COPYRIGHT, &[])}
            </Overline>
            <div style="display: flex; gap: 8px; flex-wrap: wrap;">
                {kind_chip(CopyrightKind::ShortStatements, keys::new_bible::COPYRIGHT_STATEMENTS, "nb-copyright-statements")}
                {kind_chip(CopyrightKind::Licenses, keys::new_bible::COPYRIGHT_LICENSES, "nb-copyright-licenses")}
                {kind_chip(CopyrightKind::PublicDomain, keys::new_bible::COPYRIGHT_PUBLIC_DOMAIN, "nb-copyright-public-domain")}
            </div>
            {copyright_body}
        </div>
        {burrito_license_files(actions, np_signal)}
    }
}

fn burrito_statements(
    actions: &Actions,
    np_signal: Signal<Option<NewProjectForm>>,
) -> impl IntoView + use<> {
    let ids = Memo::new(move |_| {
        np_signal.with(|np| {
            np.as_ref()
                .and_then(NewProjectForm::burrito_meta)
                .map(|meta| meta.statements.iter().map(|r| r.id).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let can_remove = Memo::new(move |_| ids.with(|rows| rows.len() > 1));
    let actions = actions.clone();
    let add = actions.clone();
    view! {
        <div style="display: flex; flex-direction: column; gap: 10px; margin-top: 8px;">
            <For
                each=move || ids.get()
                key=|id| *id
                children=move |id: u32| {
                    let value = Signal::derive(move || {
                        np_signal.with(|np| {
                            np.as_ref()
                                .and_then(NewProjectForm::burrito_meta)
                                .and_then(|meta| {
                                    meta.statements
                                        .iter()
                                        .find(|r| r.id == id)
                                        .map(|r| r.statement.clone())
                                })
                                .unwrap_or_default()
                        })
                    });
                    let lang = np_signal.with_untracked(|np| {
                        np.as_ref()
                            .and_then(NewProjectForm::burrito_meta)
                            .and_then(|meta| {
                                meta.statements
                                    .iter()
                                    .find(|r| r.id == id)
                                    .and_then(|r| r.lang.clone())
                            })
                    });
                    let label = Signal::derive(move || match &lang {
                        Some(lang) => t(
                            keys::new_bible::COPYRIGHT_STATEMENT_LANG,
                            &[("lang", lang)],
                        ),
                        None => t(keys::new_bible::COPYRIGHT_STATEMENT, &[]),
                    });
                    let on_change = {
                        let actions = actions.clone();
                        Callback::new(move |e: web_sys::Event| {
                            let value = event_target_value(&e);
                            actions.patch_np(|np| {
                                if let Some(meta) = np.burrito_meta_mut() {
                                    meta.set_statement(id, value);
                                }
                            });
                        })
                    };
                    let remove = {
                        let actions = actions.clone();
                        move || {
                            let actions = actions.clone();
                            can_remove.get().then(|| {
                                view! {
                                    <IconButton
                                        variant=IconButtonVariant::Outline
                                        title=untrack(|| t(keys::new_bible::COPYRIGHT_REMOVE_STATEMENT, &[]))
                                        attrs=Attrs::new()
                                            .with("aria-label", untrack(|| t(keys::new_bible::COPYRIGHT_REMOVE_STATEMENT, &[])))
                                            .with("data-testid", format!("nb-copyright-statement-remove-{id}"))
                                        on_click=Callback::new(move |_| {
                                            actions.patch_np(|np| {
                                                if let Some(meta) = np.burrito_meta_mut() {
                                                    meta.remove_statement(id);
                                                }
                                            });
                                        })
                                    >
                                        "×"
                                    </IconButton>
                                }
                            })
                        }
                    };
                    view! {
                        <div style="display: flex; gap: 8px; align-items: flex-end;">
                            <div style="flex: 1;">
                                <TextField
                                    id=format!("nb-copyright-statement-{id}")
                                    label=label
                                    value=value
                                    placeholder=untrack(|| t(keys::new_bible::COPYRIGHT_STATEMENT_PLACEHOLDER, &[]))
                                    attrs=Attrs::new().with("data-testid", format!("nb-copyright-statement-{id}"))
                                    on_change=on_change
                                />
                            </div>
                            {remove}
                        </div>
                    }
                }
            />
            <Button
                variant=ButtonVariant::Ghost
                style=crate::css! { "align-self": "flex-start" }
                attrs=Attrs::from([("data-testid", "nb-copyright-add-statement")])
                on_click=Callback::new(move |_| {
                    add.patch_np(|np| {
                        if let Some(meta) = np.burrito_meta_mut() {
                            meta.add_statement();
                        }
                    });
                })
            >
                {move || t(keys::new_bible::COPYRIGHT_ADD_STATEMENT, &[])}
            </Button>
        </div>
    }
}

fn burrito_licenses(
    actions: &Actions,
    np_signal: Signal<Option<NewProjectForm>>,
) -> impl IntoView + use<> {
    let ids = Memo::new(move |_| {
        np_signal.with(|np| {
            np.as_ref()
                .and_then(NewProjectForm::burrito_meta)
                .map(|meta| meta.licenses.iter().map(|r| r.id).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let can_remove = Memo::new(move |_| ids.with(|rows| rows.len() > 1));
    let actions = actions.clone();
    let add = actions.clone();
    view! {
        <div style="display: flex; flex-direction: column; gap: 10px; margin-top: 8px;">
            <For
                each=move || ids.get()
                key=|id| *id
                children=move |id: u32| {
                    let kind_value = Signal::derive(move || {
                        np_signal.with(|np| {
                            np.as_ref()
                                .and_then(NewProjectForm::burrito_meta)
                                .and_then(|meta| {
                                    meta.licenses
                                        .iter()
                                        .find(|r| r.id == id)
                                        .map(|r| r.kind.as_str().to_owned())
                                })
                        })
                    });
                    let is_ingredient = Memo::new(move |_| {
                        kind_value.with(|k| k.as_deref() == Some("ingredient"))
                    });
                    let value = Signal::derive(move || {
                        np_signal.with(|np| {
                            np.as_ref()
                                .and_then(NewProjectForm::burrito_meta)
                                .and_then(|meta| {
                                    meta.licenses
                                        .iter()
                                        .find(|r| r.id == id)
                                        .map(|r| r.value.clone())
                                })
                                .unwrap_or_default()
                        })
                    });
                    let options = vec![
                        SelectOption {
                            value: LicenseKind::Url.as_str().to_owned(),
                            label: untrack(|| t(keys::new_bible::COPYRIGHT_LICENSE_URL_KIND, &[])),
                            ..Default::default()
                        },
                        SelectOption {
                            value: LicenseKind::Ingredient.as_str().to_owned(),
                            label: untrack(|| t(keys::new_bible::COPYRIGHT_LICENSE_FILE_KIND, &[])),
                            ..Default::default()
                        },
                    ];
                    let on_kind = {
                        let actions = actions.clone();
                        Callback::new(move |val: String| {
                            if let Some(kind) = LicenseKind::parse(&val) {
                                actions.patch_np(|np| {
                                    if let Some(meta) = np.burrito_meta_mut() {
                                        meta.set_license_kind(id, kind);
                                    }
                                });
                            }
                        })
                    };
                    let on_value = {
                        let actions = actions.clone();
                        Callback::new(move |e: web_sys::Event| {
                            let value = event_target_value(&e);
                            actions.patch_np(|np| {
                                if let Some(meta) = np.burrito_meta_mut() {
                                    meta.set_license_value(id, value);
                                }
                            });
                        })
                    };
                    let label = Signal::derive(move || {
                        t(
                            if is_ingredient.get() {
                                keys::new_bible::COPYRIGHT_LICENSE_FILE
                            } else {
                                keys::new_bible::COPYRIGHT_LICENSE_URL
                            },
                            &[],
                        )
                    });
                    let remove = {
                        let actions = actions.clone();
                        move || {
                            let actions = actions.clone();
                            can_remove.get().then(|| {
                                view! {
                                    <IconButton
                                        variant=IconButtonVariant::Outline
                                        title=untrack(|| t(keys::new_bible::COPYRIGHT_REMOVE_LICENSE, &[]))
                                        attrs=Attrs::new()
                                            .with("aria-label", untrack(|| t(keys::new_bible::COPYRIGHT_REMOVE_LICENSE, &[])))
                                            .with("data-testid", format!("nb-copyright-license-remove-{id}"))
                                        on_click=Callback::new(move |_| {
                                            actions.patch_np(|np| {
                                                if let Some(meta) = np.burrito_meta_mut() {
                                                    meta.remove_license(id);
                                                }
                                            });
                                        })
                                    >
                                        "×"
                                    </IconButton>
                                }
                            })
                        }
                    };
                    view! {
                        <div style="display: flex; gap: 8px; align-items: flex-end;">
                            <div style="width: 110px;">
                                <Select
                                    id=format!("nb-license-kind-{id}")
                                    label=Signal::derive(move || t(keys::new_bible::COPYRIGHT_LICENSE_KIND, &[]))
                                    value=kind_value
                                    options=options
                                    attrs=Attrs::new().with("data-testid", format!("nb-license-kind-{id}"))
                                    on_change=on_kind
                                />
                            </div>
                            <div style="flex: 1;">
                                {move || {
                                    let placeholder = t(
                                        if is_ingredient.get() {
                                            keys::new_bible::COPYRIGHT_LICENSE_FILE_PLACEHOLDER
                                        } else {
                                            keys::new_bible::COPYRIGHT_LICENSE_URL_PLACEHOLDER
                                        },
                                        &[],
                                    );
                                    view! {
                                        <TextField
                                            id=format!("nb-copyright-license-{id}")
                                            label=label
                                            value=value
                                            placeholder=placeholder
                                            attrs=Attrs::new().with("data-testid", format!("nb-copyright-license-{id}"))
                                            on_change=on_value
                                        />
                                    }
                                }}
                            </div>
                            {remove}
                        </div>
                    }
                }
            />
            <Button
                variant=ButtonVariant::Ghost
                style=crate::css! { "align-self": "flex-start" }
                attrs=Attrs::from([("data-testid", "nb-copyright-add-license")])
                on_click=Callback::new(move |_| {
                    add.patch_np(|np| {
                        if let Some(meta) = np.burrito_meta_mut() {
                            meta.add_license();
                        }
                    });
                })
            >
                {move || t(keys::new_bible::COPYRIGHT_ADD_LICENSE, &[])}
            </Button>
        </div>
    }
}

fn burrito_license_files(
    actions: &Actions,
    np_signal: Signal<Option<NewProjectForm>>,
) -> impl IntoView + use<> {
    let file_paths = Memo::new(move |_| {
        np_signal.with(|np| {
            np.as_ref()
                .and_then(NewProjectForm::burrito_meta)
                .map(|meta| {
                    meta.license_files
                        .iter()
                        .map(|f| f.path.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    let file_actions = actions.clone();
    let each_file =
        move || -> Vec<(usize, String)> { file_paths.get().into_iter().enumerate().collect() };
    view! {
        <For
            each=each_file
            key=|(_, path)| path.clone()
            children=move |entry: (usize, String)| {
                let (idx, path) = entry;
                let path_for_val = path.clone();
                let path_for_change = path.clone();
                let path_for_label = path;
                let value = Signal::derive(move || {
                    np_signal.with(|np| {
                        np.as_ref()
                            .and_then(NewProjectForm::burrito_meta)
                            .and_then(|meta| {
                                meta.license_files
                                    .iter()
                                    .find(|f| f.path == path_for_val)
                                    .map(|f| f.text.clone())
                            })
                            .unwrap_or_default()
                    })
                });
                let actions = file_actions.clone();
                let on_change = Callback::new(move |e: web_sys::Event| {
                    let value = event_target_value(&e);
                    let target_path = path_for_change.clone();
                    actions.patch_np(|np| {
                        if let Some(meta) = np.burrito_meta_mut() {
                            meta.set_license_file(&target_path, value);
                        }
                    });
                });
                view! {
                    <TextArea
                        id=format!("nb-license-file-{idx}")
                        label=Signal::derive(move || t(keys::new_bible::LICENSE_FILE, &[("path", &path_for_label)]))
                        rows=4
                        value=value
                        attrs=Attrs::new().with("data-testid", format!("nb-license-file-{idx}"))
                        on_change=on_change
                    />
                }
            }
        />
    }
}

/// The books and other files a Burrito brings, and its versification: its own, kept (H13),
/// or the one its books fit, as from USFM files.
fn from_burrito(np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let np = *np;
    move || {
        np.with(|np| {
            let np = np.as_ref()?;
            let found = np.burrito_found()?;
            let books = found
                .books
                .iter()
                .map(|book| book_name(*book))
                .collect::<Vec<_>>()
                .join(", ");
            let kept: Vec<&str> = found
                .carried
                .iter()
                .map(String::as_str)
                .filter(|path| {
                    !found
                        .meta
                        .license_files
                        .iter()
                        .any(|file| file.path == *path)
                })
                .collect();
            let files = (!kept.is_empty()).then(|| {
                let files = kept.join(", ");
                view! {
                    <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "nb-burrito-files")])>
                        {t(keys::new_bible::BURRITO_FILES, &[("files", &files)])}
                    </Text>
                }
            });
            let (note, fit) = match &found.guess {
                Some(guess) => super::import::scheme_note(guess),
                None => (t(keys::new_bible::BURRITO_VERSIFICATION, &[]), "own"),
            };
            Some(view! {
                <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "nb-burrito-books")])>
                    {t(keys::new_bible::BURRITO_BOOKS, &[("books", &books)])}
                </Text>
                {files}
                <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::new().with("data-testid", "nb-versification-note").with("data-fit", fit)>
                    {note}
                </Text>
            })
        })
    }
}

/// The books the files bring and what their verse counts made of the versification (H13),
/// under the fields of a project from USFM files.
fn from_files(np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let np = *np;
    move || {
        np.with(|np| {
            let np = np.as_ref()?;
            if np.burrito_found().is_some() {
                return None;
            }
            let guess = np.guess.as_ref()?;
            let books = np
                .file_books()
                .iter()
                .map(|book| book_name(*book))
                .collect::<Vec<_>>()
                .join(", ");
            let (note, fit) = super::import::scheme_note(guess);
            Some(view! {
                <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "nb-usfm-books")])>
                    {t(keys::new_bible::USFM_BOOKS, &[("books", &books)])}
                </Text>
                <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::new().with("data-testid", "nb-versification-note").with("data-fit", fit)>
                    {note}
                </Text>
            })
        })
    }
}

fn from_markdown(np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let np = *np;
    move || {
        np.with(|np| {
            let np = np.as_ref()?;
            if np.markdown.files.is_empty() {
                return None;
            }
            let count = np.markdown.story_count();
            let rest = 50usize.saturating_sub(count);
            let text = if rest == 0 {
                t(keys::new_obs::MD_SUMMARY_ALL, &[])
            } else {
                t(
                    keys::new_obs::MD_SUMMARY_PARTIAL,
                    &[
                        ("count", &count.to_string()),
                        ("rest", &rest.to_string()),
                    ],
                )
            };
            Some(view! {
                <Text role=TextRole::Caption tone=TextTone::Muted attrs=Attrs::from([("data-testid", "no-md-summary")])>
                    {text}
                </Text>
            })
        })
    }
}

fn gateway_picker(
    actions: &Actions,
    np: &Signal<Option<NewProjectForm>>,
    bible: bool,
    busy: Signal<bool>,
) -> impl IntoView + use<> {
    let np = *np;
    let options = Signal::derive(move || {
        let downloaded_label = t(keys::sources::DOWNLOADED, &[]);
        np.with(|np| {
            let Some(np) = np.as_ref() else {
                return Vec::new();
            };
            np.gateways
                .iter()
                .map(|item| {
                    let pkg = &item.package;
                    let label = if !pkg.name.is_empty() && pkg.name != pkg.autonym {
                        format!("{} ({})", pkg.autonym, pkg.name)
                    } else {
                        pkg.autonym.clone()
                    };
                    let downloaded = item.downloaded || is_default_english(&pkg.gateway);
                    SelectOption {
                        value: pkg.gateway.key(),
                        label,
                        code: Some(pkg.gateway.language.clone()),
                        meta: Some(pkg.gateway.owner.clone()),
                        badge: downloaded.then(|| downloaded_label.clone()),
                        ..Default::default()
                    }
                })
                .collect()
        })
    });
    let value = Signal::derive(move || np.with(|np| np.as_ref().map(|np| np.gateway.key())));
    let on_change = {
        let actions = actions.clone();
        Callback::new(move |key: String| actions.patch_np(|np| np.choose_gateway(&key)))
    };
    let status = move || {
        np.with(|np| {
            let np = np.as_ref()?;
            let lang = np
                .selected_gateway_item()
                .map(|item| item.package.autonym.clone())
                .unwrap_or_else(|| np.gateway.language.clone());
            match &np.gateway_state {
                CreateGatewayState::StartingDownload => Some(
                    view! {
                        <Callout tone=CalloutTone::Info attrs=Attrs::from([("data-testid", "nb-gateway-progress"), ("role", "status")])>
                            {t(keys::new_bible::GATEWAY_DOWNLOADING_START, &[("lang", &lang)])}
                        </Callout>
                    }
                    .into_any(),
                ),
                CreateGatewayState::Downloading { repo, .. } => {
                    let text = match repo {
                        Some(repo) => t(
                            keys::new_bible::GATEWAY_DOWNLOADING,
                            &[("lang", &lang), ("repo", repo)],
                        ),
                        None => t(keys::new_bible::GATEWAY_DOWNLOADING_START, &[("lang", &lang)]),
                    };
                    Some(
                        view! {
                            <Callout tone=CalloutTone::Info attrs=Attrs::from([("data-testid", "nb-gateway-progress"), ("role", "status")])>
                                {text}
                            </Callout>
                        }
                        .into_any(),
                    )
                }
                CreateGatewayState::Idle if np.gateway_cancelled => Some(
                    view! {
                        <Callout tone=CalloutTone::Info attrs=Attrs::from([("data-testid", "nb-gateway-cancelled"), ("role", "status")])>
                            {t(keys::new_bible::GATEWAY_CANCELLED, &[])}
                        </Callout>
                    }
                    .into_any(),
                ),
                CreateGatewayState::Idle if np.needs_gateway_download() => Some(
                    view! {
                        <Text
                            role=TextRole::Caption
                            tone=TextTone::Muted
                            attrs=Attrs::from([("data-testid", "nb-gateway-will-download")])
                        >
                            {t(keys::new_bible::GATEWAY_WILL_DOWNLOAD, &[])}
                        </Text>
                    }
                    .into_any(),
                ),
                _ => None,
            }
        })
    };
    let id = if bible { "nb-gateway" } else { "no-gateway" };
    view! {
        <div>
            <Overline tag="span" style=crate::css! { "display": "block", "margin-bottom": 6 }>
                {move || t(keys::new_bible::CHECKING_LANGUAGE, &[])}
            </Overline>
            <p style=note_style()>{move || t(if bible { keys::new_bible::GATEWAY_NOTE } else { keys::new_obs::GATEWAY_NOTE }, &[])}</p>
            <div style="display: flex; flex-direction: column; gap: 8px;">
                <Select
                    id=id
                    value=value
                    options=options
                    disabled=busy
                    search_placeholder=Signal::derive(|| t(keys::new_bible::FIND_GATEWAY, &[]))
                    no_matches_label=Signal::derive(|| t(keys::new_bible::GATEWAY_NO_MATCHES, &[]))
                    clear_label=Signal::derive(|| t(keys::common::CLEAR, &[]))
                    on_change=on_change
                    attrs=Attrs::new()
                        .with("data-testid", id)
                        .with("aria-label", untrack(|| t(keys::new_bible::CHECKING_LANGUAGE, &[])))
                />
                {status}
            </div>
        </div>
    }
}

/// The direction chips.
fn direction(actions: &Actions, np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let chip = |dir: Direction, label: crate::i18n::Key| {
        let (actions, np) = (actions.clone(), *np);
        let selected =
            Signal::derive(move || np.with(|np| np.as_ref().is_some_and(|np| np.dir == dir)));
        view! {
            <FilterChip
                selected=selected
                style=crate::css! { "flex": 1, "justify-content": "center", "border-radius": "var(--radius-md)" }
                on_click=Callback::new(move |_| actions.patch_np(|np| np.dir = dir))
            >
                {move || t(label, &[])}
            </FilterChip>
        }
    };
    view! {
        <div>
            <Overline tag="span" style=crate::css! { "display": "block", "margin-bottom": 6 }>
                {move || t(keys::new_bible::DIRECTION, &[])}
            </Overline>
            <div style="display: flex; gap: 8px;">
                {chip(Direction::Ltr, keys::wizard::LTR)}
                {chip(Direction::Rtl, keys::wizard::RTL)}
            </div>
        </div>
    }
}

/// The versification disclosure: available but out of the way (tC4 D25).
fn versification(actions: &Actions, np: &Signal<Option<NewProjectForm>>) -> impl IntoView + use<> {
    let open = {
        let np = *np;
        Memo::new(move |_| np.with(|np| np.as_ref().is_some_and(|np| np.show_advanced)))
    };
    let toggle = {
        let actions = actions.clone();
        Callback::new(move |_| actions.patch_np(|np| np.show_advanced = !np.show_advanced))
    };
    let body = {
        let (actions, np) = (actions.clone(), *np);
        move || {
            open.get().then(|| {
                let names = np.with_untracked(|np| np.as_ref().map(|np| np.versifications.clone()).unwrap_or_default());
                let options: Vec<SelectOption> = names
                    .iter()
                    .map(|v| SelectOption {
                        value: v.clone(),
                        label: if v == "eng" {
                            format!("{v} {}", untrack(|| t(keys::wizard::DEFAULT, &[])))
                        } else {
                            v.clone()
                        },
                        ..SelectOption::from(v.as_str())
                    })
                    .collect();
                let value = {
                    Signal::derive(move || np.with(|np| np.as_ref().map(|np| np.versification.clone())))
                };
                let failed = np.with_untracked(|np| np.as_ref().is_some_and(|np| np.versifications_error.is_some()));
                let actions = actions.clone();
                view! {
                    <div style="margin-top: 8px;">
                        <Select
                            value=value
                            on_change=Callback::new(move |v: String| actions.patch_np(|np| np.versification = v))
                            options=options
                            hint=Signal::derive(move || t(keys::wizard::VERSIFICATION_HINT, &[]))
                            attrs=Attrs::new().with("aria-label", untrack(|| t(keys::wizard::VERSIFICATION, &[])))
                        />
                        {failed.then(|| view! {
                            <p data-testid="versifications-error" style="font-size: var(--fs-caption); color: var(--tc-warn-text); margin: 6px 0 0;">
                                {move || t(keys::wizard::VERSIFICATIONS_ERROR, &[])}
                            </p>
                        })}
                    </div>
                }
            })
        }
    };
    view! {
        <div>
            <Button
                variant=ButtonVariant::Ghost
                style=crate::css! { "font-size": "var(--fs-caption)", "letter-spacing": "var(--track-12)" }
                on_click=toggle
            >
                {move || if open.get() { "▾" } else { "▸" }}" "{move || t(keys::wizard::VERSIFICATION, &[])}
            </Button>
            {body}
        </div>
    }
}
