//! Readable values at the review boundary; the original comparison remains the write guard.
use crate::i18n::{book_name, keys, t};
use serde_json::Value;
use tc_api::create::{BurritoDifference, BurritoDifferenceKind};

/// A comparison row ready for the translator, without serialization or revision hashes.
pub struct Difference {
    pub label: String,
    pub current: String,
    pub incoming: String,
}

fn missing() -> String {
    t(keys::add_book::BURRITO_MISSING, &[])
}

fn title(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if matches!(ch, '.' | '_' | '-') {
            out.push(' ');
        } else {
            if ch.is_uppercase() && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            if ch.is_uppercase() && !out.is_empty() {
                out.extend(ch.to_lowercase());
            } else {
                out.push(ch);
            }
        }
    }
    let mut chars = out.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

fn term(name: &str) -> String {
    let key = match name {
        "translationNotes" | "tn" | "TranslationNotes" => keys::check::tool::TRANSLATION_NOTES,
        "translationWords" | "tw" | "TranslationWords" => keys::check::tool::TRANSLATION_WORDS,
        "translationWordsLinks" | "twl" => keys::add_book::BURRITO_WORD_LINKS,
        "translationAcademy" | "ta" => keys::add_book::BURRITO_ACADEMY,
        "translationQuestions" | "tq" => keys::add_book::BURRITO_QUESTIONS,
        "simplifiedText" | "ust" => keys::add_book::BURRITO_SIMPLIFIED,
        "ult" => keys::add_book::BURRITO_LITERAL,
        "ot" | "uhl" => keys::add_book::BURRITO_HEBREW,
        "nt" | "ugl" => keys::add_book::BURRITO_GREEK_LEXICON,
        "ugnt" => keys::add_book::BURRITO_GREEK,
        "Alignment" => keys::add_book::BURRITO_ALIGNMENTS,
        "gatewayLanguage" => keys::add_book::BURRITO_CHECKING_LANGUAGE,
        "obs" => keys::add_book::BURRITO_STORIES,
        "obs-tn" => keys::add_book::BURRITO_STORY_NOTES,
        "obs-tq" => keys::add_book::BURRITO_STORY_QUESTIONS,
        "obs-twl" => keys::add_book::BURRITO_STORY_WORDS,
        "languageId" => keys::add_book::BURRITO_LANGUAGE,
        "owner" => keys::add_book::BURRITO_PUBLISHER,
        "books" => keys::add_book::BURRITO_BOOKS,
        "kt" => keys::add_book::BURRITO_KEY_TERMS,
        "names" => keys::add_book::BURRITO_NAMES,
        "other" => keys::add_book::BURRITO_OTHER_TERMS,
        "translate" => keys::add_book::BURRITO_TRANSLATE_CATEGORY,
        "shortStatements" | "statement" => keys::new_bible::COPYRIGHT,
        _ => return title(name),
    };
    t(key, &[])
}

/// A human label for each known comparison field, including per-book source stamps.
pub fn label(field: &str) -> String {
    let key = match field {
        "languages" => keys::add_book::BURRITO_LANGUAGE,
        "settings.textFont" => keys::new_bible::FONT,
        "settings.textDirection" => keys::new_bible::DIRECTION,
        "settings.languageName" => keys::add_book::BURRITO_LANGUAGE,
        "settings.checkCategories" => keys::add_book::BURRITO_CATEGORIES,
        "settings.ui" => keys::add_book::BURRITO_DISPLAY,
        "identification.name" => keys::new_bible::NAME,
        "identification.abbreviation" => keys::new_bible::ABBREVIATION,
        "identification.description" => keys::add_book::BURRITO_DESCRIPTION,
        "copyright" => keys::new_bible::COPYRIGHT,
        "confidential" => keys::add_book::BURRITO_CONFIDENTIAL,
        "localizedNames" => keys::add_book::BURRITO_LOCAL_NAMES,
        "meta.dateCreated" => keys::add_book::BURRITO_CREATED,
        "versification" => keys::add_book::BURRITO_VERSIFICATION,
        "ExtraScripture.extraScripture" => keys::add_book::BURRITO_ADDITIONAL_SOURCES,
        _ => {
            if let Some((book, tool)) = field.split_once(" · ") {
                let book = book
                    .parse::<tc_core::BookId>()
                    .ok()
                    .map_or_else(|| book.to_owned(), book_name);
                return format!("{book} · {}", term(tool));
            }
            if let Some((group, slot)) = field.split_once('.') {
                let group_key = match group {
                    "Primary" => Some(keys::add_book::BURRITO_PRIMARY),
                    "Fallback" => Some(keys::add_book::BURRITO_FALLBACK),
                    "Lexicon" => Some(keys::add_book::BURRITO_LEXICON),
                    "OriginalLanguage" => Some(keys::importer::slot::ORIGINAL_LANGUAGE),
                    _ => None,
                };
                if let Some(group) = group_key {
                    return format!("{} · {}", t(group, &[]), term(slot));
                }
            }
            return title(field);
        }
    };
    t(key, &[])
}

fn revision(text: &str) -> bool {
    text.len() >= 32 && text.bytes().all(|ch| ch.is_ascii_hexdigit())
}

fn resource_path(path: &str) -> String {
    let path = path.trim_start_matches("dcs::").trim_end_matches('/');
    let mut parts = path.rsplit('/');
    let repo = parts.next().unwrap_or_default();
    let owner = parts.next().unwrap_or_default();
    let (language, resource) = repo.split_once('_').unwrap_or(("", repo));
    [term(resource), language.to_owned(), owner.to_owned()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn text_value(text: &str) -> String {
    match text {
        "ltr" => t(keys::wizard::LTR, &[]),
        "rtl" => t(keys::wizard::RTL, &[]),
        "BIBLE" => t(keys::add_book::BURRITO_ALL_BOOKS, &[]),
        _ if revision(text) => t(keys::add_book::BURRITO_UNNAMED_REVISION, &[]),
        _ if text.contains('/') && text.contains('@') => {
            let (path, version) = text.rsplit_once('@').unwrap_or((text, ""));
            let version = if revision(version) {
                t(keys::add_book::BURRITO_UNNAMED_REVISION, &[])
            } else {
                version.to_owned()
            };
            format!("{} · {version}", resource_path(path))
        }
        _ => text.parse::<tc_core::BookId>().ok().map_or_else(
            || match text {
                "kt" | "names" | "other" | "translate" => term(text),
                _ => text.to_owned(),
            },
            book_name,
        ),
    }
}

fn value(value: &Value) -> String {
    match value {
        Value::Null => missing(),
        Value::Bool(value) => t(
            if *value {
                keys::add_book::BURRITO_YES
            } else {
                keys::add_book::BURRITO_NO
            },
            &[],
        ),
        Value::String(text) => text_value(text),
        Value::Number(number) => number.to_string(),
        Value::Array(values) => values
            .iter()
            .map(self::value)
            .collect::<Vec<_>>()
            .join("; "),
        Value::Object(fields) => {
            if let Some(path) = fields.get("repoPath").and_then(Value::as_str) {
                let mut parts = vec![resource_path(path)];
                parts.push(fields.get("version").and_then(Value::as_str).map_or_else(
                    || t(keys::add_book::BURRITO_UNNAMED_REVISION, &[]),
                    text_value,
                ));
                if let Some(books) = fields.get("books") {
                    parts.push(format!("{}: {}", term("books"), self::value(books)));
                }
                return parts.join(" · ");
            }
            fields
                .iter()
                .map(|(key, value)| {
                    // Burrito copyright containers hold statements, not extra field headings.
                    if matches!(key.as_str(), "shortStatements" | "statement") {
                        self::value(value)
                    } else {
                        format!("{}: {}", term(key), self::value(value))
                    }
                })
                .collect::<Vec<_>>()
                .join("; ")
        }
    }
}

fn language(value: &Value) -> String {
    let Some(languages) = value.as_array() else {
        return self::value(value);
    };
    languages
        .iter()
        .map(|language| {
            let names = language
                .get("name")
                .and_then(Value::as_object)
                .and_then(|names| {
                    names
                        .get(crate::i18n::shown_locale().as_str())
                        .or_else(|| names.get("en"))
                        .or_else(|| names.values().next())
                })
                .map(self::value)
                .unwrap_or_default();
            let code = language
                .get("tag")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let direction = language
                .get("scriptDirection")
                .and_then(Value::as_str)
                .unwrap_or("ltr");
            format!("{names} ({code}; {})", text_value(direction))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn localized(value: &Value) -> String {
    value.as_object().map_or_else(
        || self::value(value),
        |names| {
            names
                .values()
                .map(self::value)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join("; ")
        },
    )
}

fn display(value: &Value) -> String {
    // `note` in legacy UI payloads is a developer annotation, not a saved preference.
    let panes = value
        .get("paneSettings")
        .and_then(Value::as_array)
        .map(|panes| {
            panes
                .iter()
                .map(|pane| {
                    let book = pane
                        .get("bibleId")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let name = if book == "targetBible" {
                        t(keys::add_book::BURRITO_TARGET_TEXT, &[])
                    } else {
                        term(book)
                    };
                    let lang = pane
                        .get("languageId")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let mut shown = format!("{name} ({lang})");
                    if let Some(fields) = pane.as_object() {
                        for (key, setting) in fields {
                            if !matches!(key.as_str(), "bibleId" | "languageId") {
                                shown.push_str(&format!(
                                    " · {}: {}",
                                    term(key),
                                    self::value(setting)
                                ));
                            }
                        }
                    }
                    shown
                })
                .collect::<Vec<_>>()
                .join("; ")
        });
    let mut parts = Vec::new();
    if let Some(panes) = panes {
        parts.push(format!(
            "{}: {panes}",
            t(keys::add_book::BURRITO_PANES, &[])
        ));
    }
    if let Some(tools) = value.get("toolsSettings") {
        let tools = if tools.as_object().is_some_and(serde_json::Map::is_empty) {
            t(keys::add_book::BURRITO_DEFAULT, &[])
        } else {
            self::value(tools)
        };
        parts.push(format!(
            "{}: {tools}",
            t(keys::add_book::BURRITO_TOOL_PREFERENCES, &[])
        ));
    }
    if let Some(fields) = value.as_object() {
        for (key, setting) in fields {
            if !matches!(key.as_str(), "note" | "paneSettings" | "toolsSettings") {
                parts.push(format!("{}: {}", term(key), self::value(setting)));
            }
        }
    }
    if parts.is_empty() {
        t(keys::add_book::BURRITO_DEFAULT, &[])
    } else {
        parts.join("; ")
    }
}

/// Format the compared value once at the UI boundary. Never expose serialized objects.
pub fn comparison_value(field: &str, text: Option<&str>) -> String {
    let Some(text) = text else {
        return missing();
    };
    let parsed =
        serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_owned()));
    let result = match field {
        "languages" => language(&parsed),
        "identification.name"
        | "identification.abbreviation"
        | "identification.description"
        | "localizedNames" => localized(&parsed),
        "settings.ui" => display(&parsed),
        "meta.dateCreated" => text.replace('T', " ").replace('Z', " UTC"),
        _ => value(&parsed),
    };
    if result.is_empty() { missing() } else { result }
}

/// Keep a source change visible even when only its unnamed internal revision differs.
pub fn difference(row: &BurritoDifference) -> Difference {
    let current = comparison_value(&row.field, row.current.as_deref());
    let mut incoming = comparison_value(&row.field, row.incoming.as_deref());
    if row.kind == BurritoDifferenceKind::Sources
        && current == incoming
        && row.current != row.incoming
    {
        incoming.push_str(" · ");
        incoming.push_str(&t(keys::add_book::BURRITO_DIFFERENT_REVISION, &[]));
    }
    Difference {
        label: label(&row.field),
        current,
        incoming,
    }
}
