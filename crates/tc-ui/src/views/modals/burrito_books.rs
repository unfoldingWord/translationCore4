//! The reviewed Burrito and its selectable books, using Add a book's design-system rows.
use crate::app::burrito_books::State;
use crate::app::forms::{AddBookForm, problem_words};
use crate::app::web::Actions;
use crate::ds::{
    Attrs, Callout, CalloutTone, Checkbox, Corner, DropZone, Edge, Fill, Overline, Surface, Text,
    TextRole,
};
use crate::i18n::{book_name, keys, t};
use leptos::prelude::*;
use tc_api::create::{
    BurritoBookReview, BurritoDifferenceKind as Kind, BurritoReferenceProblem as Problem,
    UsfmVerdict,
};

fn comparison_value(field: &str, text: Option<String>) -> String {
    let Some(text) = text else {
        return t(keys::add_book::BURRITO_MISSING, &[]);
    };
    if field == "languages"
        && let Ok(serde_json::Value::Array(languages)) = serde_json::from_str(&text)
    {
        return languages
            .iter()
            .map(|language| {
                let names = language.get("name").and_then(serde_json::Value::as_object);
                let name = names
                    .and_then(|names| {
                        names
                            .get(crate::i18n::shown_locale().as_str())
                            .or_else(|| names.get("en"))
                            .or_else(|| names.values().next())
                    })
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let code = language
                    .get("tag")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let direction = t(
                    if language
                        .get("scriptDirection")
                        .and_then(serde_json::Value::as_str)
                        == Some("rtl")
                    {
                        keys::wizard::RTL
                    } else {
                        keys::wizard::LTR
                    },
                    &[],
                );
                format!("{name} ({code}; {direction})")
            })
            .collect::<Vec<_>>()
            .join("; ");
    }
    if let Ok(serde_json::Value::Object(values)) = serde_json::from_str(&text)
        && values.values().all(serde_json::Value::is_string)
    {
        return values
            .iter()
            .filter_map(|(language, value)| {
                value.as_str().map(|value| format!("{value} ({language})"))
            })
            .collect::<Vec<_>>()
            .join("; ");
    }
    text
}

fn field_label(field: &str) -> String {
    match field {
        "languages" => t(keys::add_book::BURRITO_LANGUAGE, &[]),
        "settings.textFont" => t(keys::new_bible::FONT, &[]),
        "settings.textDirection" => t(keys::new_bible::DIRECTION, &[]),
        "identification.name" => t(keys::new_bible::NAME, &[]),
        "identification.abbreviation" => t(keys::new_bible::ABBREVIATION, &[]),
        "copyright" => t(keys::new_bible::COPYRIGHT, &[]),
        "versification" => t(keys::add_book::BURRITO_VERSIFICATION, &[]),
        other => other.to_owned(),
    }
}

pub fn burrito_step(actions: &Actions, ab: Signal<Option<AddBookForm>>) -> impl IntoView + use<> {
    let input = NodeRef::<leptos::html::Input>::new();
    let pick = {
        let actions = actions.clone();
        move |files: Option<web_sys::FileList>| {
            if let Some(file) = files.and_then(|files| files.get(0)) {
                actions.ab_pick_burrito(file);
            }
        }
    };
    let change = {
        let pick = pick.clone();
        move |_| {
            if let Some(input) = input.get() {
                pick(input.files());
                input.set_value("");
            }
        }
    };
    let busy =
        Signal::derive(move || ab.with(|ab| ab.as_ref().is_some_and(|ab| ab.burrito.busy())));
    let review = Memo::new(move |_| {
        ab.with(|ab| {
            ab.as_ref()
                .and_then(|ab| ab.burrito.ready())
                .map(|form| form.review.clone())
        })
    });
    let body = {
        let actions = actions.clone();
        move || {
            review
                .get()
                .map(|review| review_view(actions.clone(), ab, review, busy))
        }
    };
    let status = move || {
        ab.with(|ab| ab.as_ref().and_then(|ab| match &ab.burrito {
        State::Reading { name, .. } => Some(t(keys::add_book::BURRITO_READING, &[("file", name)])),
        other => other.error().map(str::to_owned),
    })).map(|text| view! { <Callout tone=CalloutTone::Warn attrs=Attrs::from([("role", "status"), ("data-testid", "ab-burrito-status")])>{text}</Callout> })
    };
    view! {
        <div data-testid="ab-burrito" style="display: flex; flex-direction: column; gap: 14px; padding-bottom: 18px;"
            on:dragover=move |event: web_sys::DragEvent| event.prevent_default()
            on:drop=move |event: web_sys::DragEvent| { event.prevent_default(); pick(event.data_transfer().and_then(|transfer| transfer.files())); }>
            <input type="file" accept=".zip" hidden node_ref=input data-testid="ab-burrito-input" on:change=change />
            <DropZone title=t(keys::importer::kind::burrito::DROP, &[]) hint=t(keys::importer::kind::burrito::HINT, &[]) disabled=busy
                attrs=Attrs::from([("data-testid", "ab-burrito-drop")]) on_click=Callback::new(move |_| if let Some(input) = input.get() { input.click(); }) />
            {status}
            {move || ab.with(|ab| ab.as_ref().and_then(|ab| ab.burrito.ready())
                .map(|form| form.name.clone()).map(|name| view! { <Text role=TextRole::Caption>{name}</Text> }))}
            {body}
        </div>
    }
}

fn review_view(
    actions: Actions,
    ab: Signal<Option<AddBookForm>>,
    review: Box<BurritoBookReview>,
    busy: Signal<bool>,
) -> impl IntoView {
    let groups = [
        (Kind::Language, keys::add_book::BURRITO_LANGUAGE), (Kind::Identity, keys::add_book::BURRITO_IDENTITY),
        (Kind::Versification, keys::add_book::BURRITO_VERSIFICATION), (Kind::Sources, keys::add_book::BURRITO_SOURCES),
        (Kind::Metadata, keys::add_book::BURRITO_METADATA), (Kind::Settings, keys::add_book::BURRITO_SETTINGS),
    ].into_iter().filter_map(|(kind, title)| {
        let differences: Vec<_> = review.differences.iter().filter(|row| row.kind == kind).cloned().collect();
        if differences.is_empty() { return None; }
        let rows = differences.into_iter().map(|row| {
            let current = comparison_value(&row.field, row.current);
            let incoming = comparison_value(&row.field, row.incoming);
            view! {
                <div style="overflow-wrap: anywhere; padding: 8px 0; border-bottom: 1px solid var(--border-hair);">
                    <Text role=TextRole::Strong>{field_label(&row.field)}</Text>
                    <div><strong>{t(keys::add_book::BURRITO_CURRENT, &[])}</strong>": "{current}</div>
                    <div><strong>{t(keys::add_book::BURRITO_INCOMING, &[])}</strong>": "{incoming}</div>
                </div>
            }
        }).collect_view();
        Some(view! { <section><Overline>{move || t(title, &[])}</Overline>{rows}</section> })
    }).collect_view();
    let references = review
        .references
        .iter()
        .map(|row| {
            let target = row.mapped_to.join(", ");
            let key = match row.problem {
                Problem::Missing => keys::add_book::BURRITO_MISSING_REF,
                Problem::NumberedElsewhere => keys::add_book::BURRITO_MAPPED_REF,
                Problem::NeedsReview => keys::add_book::BURRITO_REVIEW_REF,
            };
            let text = t(key, &[("reference", &row.reference), ("targets", &target)]);
            view! { <li>{text}</li> }
        })
        .collect_view();
    let has_references = !review.references.is_empty();
    let has_vrs_difference = review
        .differences
        .iter()
        .any(|row| row.kind == Kind::Versification);
    let matches = review.differences.is_empty();
    let sources = review
        .differences
        .iter()
        .any(|row| row.kind == Kind::Sources);
    let files = (!review.found.carried.is_empty()).then(|| {
        t(
            keys::add_book::BURRITO_OTHER_FILES,
            &[("files", &review.found.carried.join(", "))],
        )
    });
    let rows = review.rows.iter().map(|row| match row {
        UsfmVerdict::Book { book } => {
            let book = *book;
            let name = book_name(book);
            let checked = Signal::derive(move || ab.with(|ab| ab.as_ref().and_then(|ab| ab.burrito.ready()).is_some_and(|form| form.selected.contains(&book))));
            let actions = actions.clone();
            (move || {
                let actions = actions.clone();
                view! { <Checkbox label=name.clone() checked=checked disabled=busy.get()
                    attrs=Attrs::new().with("data-testid", format!("ab-burrito-book-{}", book.code()))
                    on_change=Callback::new(move |_| actions.ab_toggle_burrito_book(book)) /> }
            }).into_any()
        }
        UsfmVerdict::Refused(problem) => {
            let text = problem_words(problem, "");
            view! { <Text role=TextRole::Caption attrs=Attrs::from([("data-testid", "ab-burrito-existing")])>{text}</Text> }.into_any()
        }
    }).collect_view();
    view! {
        <Surface fill=Fill::Card border=Edge::Line radius=Corner::Md pad="14px" attrs=Attrs::from([("data-testid", "ab-burrito-review")])>
            <Text role=TextRole::Strong>{move || t(keys::add_book::BURRITO_REVIEW_TITLE, &[])}</Text>
            <Callout tone=CalloutTone::Info>{move || t(keys::add_book::BURRITO_KEEP, &[])}</Callout>
            {matches.then(|| view! { <Text role=TextRole::Caption>{move || t(keys::add_book::BURRITO_NO_DIFFERENCES, &[])}</Text> })}
            {groups}
            {has_vrs_difference.then(|| view! { <Callout tone=CalloutTone::Warn>{move || t(keys::add_book::BURRITO_VRS_KEEP, &[])}</Callout> })}
            {move || sources.then(|| view! { <Callout tone=CalloutTone::Warn>{move || t(keys::add_book::BURRITO_SOURCE_REVIEW, &[])}</Callout> })}
            {has_references.then(|| view! {
                <ul style="max-height: 200px; overflow: auto;" tabindex="0" data-testid="ab-burrito-references">{references}</ul>
            })}
            {files.map(|text| view! { <Text role=TextRole::Caption>{text}</Text> })}
            <div style="display: flex; flex-direction: column; gap: 10px; margin-top: 14px;">{rows}</div>
        </Surface>
    }
}
