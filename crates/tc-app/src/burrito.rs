//! New Bible from a Scripture Burrito (J9d, #845; STORAGE §10.2 R1–R2, §13, §13.2, §13.5).
//!
//! The picked `.zip` is opened under R1's caps, routed by what it is (work for Receive, a tC4
//! project with a journal, another flavor), validated, and read through STORAGE §13.2's seed,
//! whose check is §13's common one: every book byte for byte, every sidecar record field for
//! field and every non-derived `metadata.json` field (P9). Nothing is written until Create,
//! which reads the file again and makes the project in one write: the Burrito's records with
//! each one a changed field makes remade from the fields, each book through `AddBookText`
//! (aligned verses split out), and the other files carried as they are. The seed's batches are
//! read for their records and never written, so they carry a tag of this module's
//! ([`BATCHES`]), not the fixture backend's, which a release binary never holds (AD35, #971).

use std::collections::BTreeMap;

use serde_json::Value;
use tc_api::create::{
    BurritoCopyright, BurritoFound, BurritoLicenseFile, BurritoMeta, CopyrightLicense,
    CopyrightStatement, Details,
};
use tc_api::refusal::CreateRefusal;
use tc_api::shown::Direction;
use tc_journal::keys::{MetaField, SettingKey};
use tc_journal::record::BookPresence;
use tc_journal::{BookId, Record, RecordKey};

use crate::backend::seed::{BatchTag, Tc4Folder, fixture_project_id, tc4_state_seed};

/// What names the batches of the seed this module reads a Burrito through. Create writes the
/// project's own batches through the store (`Store::create_imported`), so nothing on disk
/// carries this tag.
const BATCHES: BatchTag = BatchTag::new("tc4-burrito-read");
const METADATA: &str = "metadata.json";
const INGREDIENTS: &str = "ingredients/";
const DEFAULT_FONT: &str = "Noto Sans (default)";

/// A Burrito read and checked: what New Bible shows, and what Create writes.
#[derive(Debug, Clone)]
pub(crate) struct Burrito {
    pub found: BurritoFound,
    /// The Burrito's records but its books' text and its carried files: its metadata fields,
    /// versification, pins, settings, alignments and decisions.
    pub(crate) records: Vec<Record>,
    pub(crate) digest: ring::digest::Digest,
    pub texts: Vec<tc_store::BookText>,
    pub carried: Vec<(String, Vec<u8>)>,
}

fn unusable(reason: impl Into<String>) -> CreateRefusal {
    CreateRefusal::BurritoUnusable {
        reason: reason.into(),
    }
}

/// Opens, routes, validates and reads the Burrito in `bytes`, picked as `file_name`.
pub(crate) fn read(bytes: &[u8], file_name: &str) -> Result<Burrito, CreateRefusal> {
    let files = unzip(bytes)?;
    if files.contains_key("ingredients/tc/project.json") {
        return Err(CreateRefusal::BurritoForReceive);
    }
    if files
        .keys()
        .any(|path| path.starts_with("ingredients/checking/journal/"))
    {
        return Err(CreateRefusal::BurritoTc4);
    }
    let metadata = files.get(METADATA).ok_or_else(|| {
        unusable("The file has no metadata.json, so it is not a Scripture Burrito.")
    })?;
    // The flavor is named before validation: an audio Burrito is refused for what it is, not
    // for a rule of text Burritos it breaks.
    if let Ok(doc) = serde_json::from_slice::<Value>(metadata) {
        flavor(&doc)?;
    }
    let problems =
        tc_burrito::validate_project(metadata, &tc_burrito::MemProject::from(files.clone()));
    if !problems.is_empty() {
        let list: Vec<String> = problems.iter().map(ToString::to_string).collect();
        return Err(unusable(format!(
            "It is not a valid Scripture Burrito: {}.",
            list.join("; ")
        )));
    }
    let doc: Value = serde_json::from_slice(metadata)
        .map_err(|e| unusable(format!("metadata.json cannot be read: {e}")))?;
    let files = books_at_their_places(&doc, files)?;
    let name = file_name.strip_suffix(".zip").unwrap_or(file_name);
    let folder = Tc4Folder::from_files(name, files).map_err(|e| unusable(e.to_string()))?;
    let seed = tc4_state_seed(&folder, fixture_project_id(name), BATCHES)
        .map_err(|e| unusable(e.to_string()))?;

    let mut records = Vec::new();
    let mut texts = Vec::new();
    for record in seed
        .batches
        .iter()
        .flat_map(|batch| &batch.changes)
        .map(|change| &change.body().record)
    {
        match record {
            Record::BookPresence {
                book,
                value: BookPresence::Present { scope, .. },
            } => {
                let path = book_path(*book);
                let usfm = folder
                    .files()
                    .get(&path)
                    .and_then(|bytes| String::from_utf8(bytes.clone()).ok())
                    .ok_or_else(|| unusable(format!("{path} is not text")))?;
                texts.push(tc_store::BookText {
                    book: *book,
                    scope: scope.clone(),
                    usfm,
                    file_name: format!("{file_name}: {path}"),
                });
            }
            // The books come whole through `AddBookText`, and the store records the carried
            // files it finds on disk.
            Record::BookPresence { .. }
            | Record::BookHeader { .. }
            | Record::ChapterFront { .. }
            | Record::Verse { .. }
            | Record::BookLayout { .. }
            | Record::CarriedFile { .. } => {}
            other => records.push(other.clone()),
        }
    }
    let carried: Vec<(String, Vec<u8>)> = seed
        .fold
        .carried_files()
        .into_iter()
        .filter_map(|placement| {
            let bytes = seed.carried.get(&placement.oid)?.clone();
            Some((placement.path, bytes))
        })
        .collect();
    let own_versification = records
        .iter()
        .any(|record| matches!(record, Record::Versification { .. }));
    let guess = (!own_versification).then(|| {
        let shapes: Vec<_> = texts
            .iter()
            .filter_map(|text| {
                let parts = tc_usfm::codec::decompose(&text.usfm).ok()?;
                Some(crate::import::shape(text.book, &parts))
            })
            .collect();
        crate::import::scheme_guess(&shapes)
    });
    let has_pins = records
        .iter()
        .any(|record| matches!(record, Record::Pins { .. }));
    let found = BurritoFound {
        details: details(&doc, setting_text(&records, "textFont")),
        meta: meta(&doc, &carried),
        guess,
        books: texts.iter().map(|text| text.book).collect(),
        carried: carried.iter().map(|(path, _)| path.clone()).collect(),
        has_pins,
    };
    Ok(Burrito {
        digest: ring::digest::digest(&ring::digest::SHA256, bytes),
        found,
        records,
        texts,
        carried,
    })
}

impl Burrito {
    /// The new project's first records. A record a field makes is remade whole from the fields
    /// when the person changed that field, as for USFM files (ruling H23); every other record
    /// is the Burrito's as written (P9). `base` (the records the fields make,
    /// `create::project_records`) fills what the Burrito does not hold.
    pub(crate) fn records(
        &self,
        chosen: &Details,
        chosen_meta: &BurritoMeta,
        base: Vec<Record>,
    ) -> Result<Vec<Record>, CreateRefusal> {
        let mut edited = edited_records(&self.found.details, chosen);
        let abbr_key = RecordKey::ProjectMeta(MetaField::Abbreviation);
        let abbr_edited = chosen_meta.abbreviation.trim() != self.found.meta.abbreviation.trim();
        let copyright_key = RecordKey::ProjectMeta(MetaField::Copyright);
        let copyright_edited = chosen_meta.copyright != self.found.meta.copyright;
        if abbr_edited {
            edited.push(abbr_key.clone());
        }
        if copyright_edited {
            edited.push(copyright_key.clone());
        }
        let mut out: BTreeMap<RecordKey, Record> = base
            .into_iter()
            .map(|record| (record.key(), record))
            .collect();
        for record in &self.records {
            let key = record.key();
            if !edited.contains(&key) {
                out.insert(key, record.clone());
            }
        }
        if !abbr_edited && !self.records.iter().any(|r| r.key() == abbr_key) {
            out.remove(&abbr_key);
        }
        if abbr_edited {
            let trimmed = chosen_meta.abbreviation.trim();
            if trimmed.is_empty() {
                out.remove(&abbr_key);
            } else {
                let value = serde_json::json!({ "en": trimmed });
                let record = validated_meta_record(
                    MetaField::Abbreviation,
                    "identification.abbreviation",
                    &value,
                )?;
                out.insert(abbr_key, record);
            }
        }
        if copyright_edited {
            let value = copyright_value(&chosen_meta.copyright)?;
            // The validator checks the files `ingredients` lists, not the targets of
            // `copyright.licenses`, so an edited license must name a file the project carries.
            if let BurritoCopyright::Licenses(licenses) = &chosen_meta.copyright {
                for license in licenses {
                    if let CopyrightLicense::Ingredient(path) = license
                        && !self.carried.iter().any(|(held, _)| held == path.trim())
                    {
                        return Err(CreateRefusal::MetadataNotHeld {
                            reason: format!("license file {} is not in the Burrito", path.trim()),
                        });
                    }
                }
            }
            let record = validated_meta_record(MetaField::Copyright, "copyright", &value)?;
            out.insert(copyright_key, record);
        }
        Ok(out.into_values().collect())
    }

    pub(crate) fn carried_with_edits(
        &self,
        chosen_meta: &BurritoMeta,
    ) -> Result<Vec<(String, Vec<u8>)>, tc_api::ApiError> {
        let orig_by_path: BTreeMap<&str, &str> = self
            .found
            .meta
            .license_files
            .iter()
            .map(|file| (file.path.as_str(), file.text.as_str()))
            .collect();
        let mut edited_by_path: BTreeMap<&str, &str> = BTreeMap::new();
        for file in &chosen_meta.license_files {
            if !orig_by_path.contains_key(file.path.as_str()) {
                return Err(tc_api::ApiError::BadRequest {
                    field: "burrito.meta.licenseFiles".to_owned(),
                    reason: format!("unknown license file: {}", file.path),
                });
            }
            if edited_by_path
                .insert(file.path.as_str(), file.text.as_str())
                .is_some()
            {
                return Err(tc_api::ApiError::BadRequest {
                    field: "burrito.meta.licenseFiles".to_owned(),
                    reason: format!("duplicate license file: {}", file.path),
                });
            }
        }
        Ok(self
            .carried
            .iter()
            .map(|(path, bytes)| {
                let updated = orig_by_path
                    .get(path.as_str())
                    .zip(edited_by_path.get(path.as_str()))
                    .filter(|(orig, edited)| edited != orig)
                    .map(|(_, edited)| edited.as_bytes().to_vec());
                (path.clone(), updated.unwrap_or_else(|| bytes.clone()))
            })
            .collect())
    }
}

/// The records a changed field remakes: each field's own, and the languages record for the
/// language name, code and direction.
fn edited_records(shown: &Details, chosen: &Details) -> Vec<RecordKey> {
    let changed = |a: &str, b: &str| a.trim() != b.trim();
    let name = changed(&chosen.name, &shown.name);
    let language = changed(&chosen.language_name, &shown.language_name);
    let code = changed(&chosen.code, &shown.code);
    // Picking a language from the suggestions sets a Door43 code; only that setting follows it.
    let door43 = code || chosen.door43_code != shown.door43_code;
    let direction = chosen.direction != shown.direction;
    let font = chosen.font != shown.font;
    let meta = |field| Some(RecordKey::ProjectMeta(field));
    let setting = |key: &str| SettingKey::parse(key).ok().map(RecordKey::Setting);
    [
        (name, meta(MetaField::Name)),
        (language || code || direction, meta(MetaField::Languages)),
        (direction, setting("textDirection")),
        (font, setting("textFont")),
        (language, setting("languageName")),
        (door43, setting("door43Language")),
    ]
    .into_iter()
    .filter_map(|(edited, key)| key.filter(|_| edited))
    .collect()
}

/// Reads enclosed, non-symlink file entries from a zip under R1's limits.
pub(crate) fn read_zip_entries(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let damaged = || "This file is damaged. Ask for a new copy.".to_owned();
    let entries = tc_burrito::read_zip(std::io::Cursor::new(bytes), tc_burrito::ZIP_LIMITS)
        .map_err(|e| match e {
            tc_burrito::ZipReadError::NotAZip(_) | tc_burrito::ZipReadError::RepeatedName => {
                damaged()
            }
            too_large => format!("The file cannot be opened: {too_large}."),
        })?;
    let mut files = BTreeMap::new();
    for entry in entries {
        let symlink = entry.unix_mode.is_some_and(|m| m & 0o170_000 == 0o120_000);
        if !entry.enclosed || symlink {
            return Err(format!(
                "The file holds {:?}, which is not a file inside the zip.",
                entry.name
            ));
        }
        let bytes = entry.bytes.map_err(|_| damaged())?;
        files.insert(entry.name, bytes);
    }
    Ok(files)
}

/// The file entries of the zip under R1's rules, by path. A zip of the Burrito's folder (what a
/// file manager makes) holds it under one top-level folder, which is taken off.
fn unzip(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, CreateRefusal> {
    let files = read_zip_entries(bytes).map_err(unusable)?;
    if files.contains_key(METADATA) {
        return Ok(files);
    }
    let top = files.keys().find_map(|name| {
        let folder = name.strip_suffix("/metadata.json")?;
        (!folder.contains('/')).then(|| format!("{folder}/"))
    });
    Ok(match top {
        Some(top) => files
            .into_iter()
            .filter_map(|(name, bytes)| Some((name.strip_prefix(&top)?.to_owned(), bytes)))
            .collect(),
        None => files,
    })
}

/// A Bible translation, or the refusal naming the flavor (`name/flavor`).
fn flavor(doc: &Value) -> Result<(), CreateRefusal> {
    let flavor_type = &doc["type"]["flavorType"];
    let (name, flavor) = (
        flavor_type["name"].as_str().unwrap_or(""),
        flavor_type["flavor"]["name"].as_str().unwrap_or(""),
    );
    if (name, flavor) == ("scripture", "textTranslation") || (name.is_empty() && flavor.is_empty())
    {
        // A document with no flavor is the validator's to refuse, in its words.
        return Ok(());
    }
    Err(CreateRefusal::BurritoFlavor {
        flavor: format!("{name}/{flavor}"),
    })
}

/// Where a project keeps a book's text.
fn book_path(book: BookId) -> String {
    format!("{INGREDIENTS}{}.usfm", book.code())
}

/// Each USFM ingredient of one book moved to the place the project keeps that book: another
/// tool may name it `ingredients/01-GEN.SFM`. Its bytes do not change. An ingredient outside
/// `ingredients/` is refused, since the project could not keep it.
fn books_at_their_places(
    doc: &Value,
    mut files: BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>, CreateRefusal> {
    let Some(Value::Object(ingredients)) = doc.get("ingredients") else {
        return Ok(files);
    };
    for (path, entry) in ingredients {
        if !path.starts_with(INGREDIENTS) {
            return Err(unusable(format!(
                "{path} is outside the ingredients folder, so the project could not keep it."
            )));
        }
        let lower = path.to_ascii_lowercase();
        let usfm = entry["mimeType"] == "text/x-usfm"
            || lower.ends_with(".usfm")
            || lower.ends_with(".sfm");
        let book = entry["scope"]
            .as_object()
            .filter(|scope| scope.len() == 1)
            .and_then(|scope| scope.keys().next())
            .and_then(|code| code.parse::<BookId>().ok());
        let (true, Some(book)) = (usfm, book) else {
            continue;
        };
        let place = book_path(book);
        if *path == place || files.contains_key(&place) {
            continue;
        }
        if let Some(bytes) = files.remove(path) {
            files.insert(place, bytes);
        }
    }
    Ok(files)
}

fn localized(locale: &str, value: &Value) -> String {
    value
        .get(locale)
        .or_else(|| value.get("en"))
        .or_else(|| value.as_object()?.values().next())
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The fields as `metadata.json` fills them: the name and the first language in the
/// Burrito's own locale (else English, else the first), the language's tag and direction.
fn details(doc: &Value, font: Option<String>) -> Details {
    let locale = doc["meta"]["defaultLocale"].as_str().unwrap_or("en");
    let language = &doc["languages"][0];
    Details {
        name: localized(locale, &doc["identification"]["name"]),
        language_name: localized(locale, &language["name"]),
        code: language["tag"].as_str().unwrap_or_default().to_owned(),
        door43_code: None,
        direction: if language["scriptDirection"] == "rtl" {
            Direction::Rtl
        } else {
            Direction::Ltr
        },
        font: font.unwrap_or_else(|| DEFAULT_FONT.to_owned()),
    }
}

/// The abbreviation, copyright and carried UTF-8 license files read from the Burrito.
fn meta(doc: &Value, carried: &[(String, Vec<u8>)]) -> BurritoMeta {
    let locale = doc["meta"]["defaultLocale"].as_str().unwrap_or("en");
    let abbreviation = localized(locale, &doc["identification"]["abbreviation"]);
    let copyright = read_copyright(&doc["copyright"]);
    let license_files = carried
        .iter()
        .filter(|(path, _)| is_license_file(doc, &copyright, path))
        .filter_map(|(path, bytes)| {
            std::str::from_utf8(bytes)
                .ok()
                .map(|text| BurritoLicenseFile {
                    path: path.clone(),
                    text: text.to_owned(),
                })
        })
        .collect();
    BurritoMeta {
        abbreviation,
        copyright,
        license_files,
    }
}

fn read_copyright(value: &Value) -> BurritoCopyright {
    if value["publicDomain"] == Value::Bool(true) {
        return BurritoCopyright::PublicDomain;
    }
    if let Some(items) = value["shortStatements"].as_array() {
        let statements = items
            .iter()
            .filter_map(|item| {
                let statement = item.get("statement")?.as_str()?.to_owned();
                let lang = item.get("lang").and_then(Value::as_str).map(str::to_owned);
                let mimetype = item
                    .get("mimetype")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                Some(CopyrightStatement {
                    statement,
                    lang,
                    mimetype,
                })
            })
            .collect();
        return BurritoCopyright::ShortStatements(statements);
    }
    if let Some(items) = value["licenses"].as_array() {
        let licenses = items
            .iter()
            .filter_map(|item| {
                if let Some(url) = item.get("url").and_then(Value::as_str) {
                    Some(CopyrightLicense::Url(url.to_owned()))
                } else {
                    item.get("ingredient")
                        .and_then(Value::as_str)
                        .map(|path| CopyrightLicense::Ingredient(path.to_owned()))
                }
            })
            .collect();
        return BurritoCopyright::Licenses(licenses);
    }
    BurritoCopyright::PublicDomain
}

fn is_license_file(doc: &Value, copyright: &BurritoCopyright, path: &str) -> bool {
    let referenced = matches!(
        copyright,
        BurritoCopyright::Licenses(items)
            if items.iter().any(|item| matches!(item, CopyrightLicense::Ingredient(p) if p == path))
    );
    let role_is_copyright = doc["ingredients"][path]["role"].as_str() == Some("copyrightStatement");
    let named_license = path.rsplit('/').next().is_some_and(|name| {
        let lower = name.to_ascii_lowercase();
        lower == "license" || lower.starts_with("license.")
    });
    referenced || role_is_copyright || named_license
}

fn validated_meta_record(
    field: MetaField,
    path: &str,
    value: &Value,
) -> Result<Record, CreateRefusal> {
    tc_burrito::check_field(tc_burrito::ProjectKind::BibleText, path, value)
        .map_err(|reason| CreateRefusal::MetadataNotHeld { reason })?;
    let json =
        tc_journal::Json::try_from(value).map_err(|error| CreateRefusal::MetadataNotHeld {
            reason: error.to_string(),
        })?;
    Ok(Record::ProjectMeta {
        field,
        value: Some(json),
    })
}

fn copyright_value(copyright: &BurritoCopyright) -> Result<Value, CreateRefusal> {
    match copyright {
        BurritoCopyright::PublicDomain => Ok(serde_json::json!({ "publicDomain": true })),
        BurritoCopyright::ShortStatements(statements) => {
            if statements.is_empty() {
                return Err(CreateRefusal::MetadataNotHeld {
                    reason: "at least one copyright statement is required".to_owned(),
                });
            }
            let mut list = Vec::with_capacity(statements.len());
            for item in statements {
                let text = item.statement.trim();
                if text.is_empty() {
                    return Err(CreateRefusal::MetadataNotHeld {
                        reason: "copyright statement must not be empty".to_owned(),
                    });
                }
                let mut obj = serde_json::Map::new();
                obj.insert("statement".into(), Value::String(text.to_owned()));
                if let Some(lang) = &item.lang {
                    obj.insert("lang".into(), Value::String(lang.clone()));
                }
                if let Some(mimetype) = &item.mimetype {
                    obj.insert("mimetype".into(), Value::String(mimetype.clone()));
                }
                list.push(Value::Object(obj));
            }
            Ok(serde_json::json!({ "shortStatements": list }))
        }
        BurritoCopyright::Licenses(licenses) => {
            if licenses.is_empty() {
                return Err(CreateRefusal::MetadataNotHeld {
                    reason: "at least one license is required".to_owned(),
                });
            }
            let mut list = Vec::with_capacity(licenses.len());
            for license in licenses {
                let mut obj = serde_json::Map::new();
                match license {
                    CopyrightLicense::Url(url) => {
                        obj.insert("url".into(), Value::String(url.trim().to_owned()));
                    }
                    CopyrightLicense::Ingredient(path) => {
                        let trimmed = path.trim();
                        tc_burrito::IngredientPath::parse(trimmed).map_err(|error| {
                            CreateRefusal::MetadataNotHeld {
                                reason: error.to_string(),
                            }
                        })?;
                        obj.insert("ingredient".into(), Value::String(trimmed.to_owned()));
                    }
                }
                list.push(Value::Object(obj));
            }
            Ok(serde_json::json!({ "licenses": list }))
        }
    }
}

/// A setting the Burrito's `settings.json` holds as text.
fn setting_text(records: &[Record], name: &str) -> Option<String> {
    let key = SettingKey::parse(name).ok()?;
    records.iter().find_map(|record| match record {
        Record::Setting {
            key: found,
            value: Some(value),
        } if *found == key => serde_json::from_slice::<Value>(&value.to_canonical())
            .ok()?
            .as_str()
            .map(str::to_owned),
        _ => None,
    })
}
