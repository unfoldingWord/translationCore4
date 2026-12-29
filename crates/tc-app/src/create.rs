//! Creating a project and adding books (unit C6; `tC4:src/state.jsx` `createBible`,
//! `createObs`, `addBooks`, `addUsfmBooks`).
//!
//! A new project is one `Store::create` (R2): its details, versification, settings, pins and,
//! for stories, the fifty template stories, written as one batch in a staging folder that is
//! renamed into place without replacing anything. Books are added through the registry's one
//! open of the folder (AD38), so a card clicked meanwhile shares the session; a blank book is
//! one `AddBook`, a book from a file is one `AddBookText`, whole or absent (tC4 #767).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use tc_api::create::{
    AddBlankBooks, AddUsfmBooks, Bible, BooksAdded, BurritoCreate, BurritoFound, BurritoMeta,
    Claims, Created, Details, GuessUsfm, MarkdownFile, MarkdownProblem, MarkdownVerdict, Obs,
    ReadBurrito, ReviewMarkdown, ReviewUsfm, UsfmAdded, UsfmFile, UsfmOutcome, UsfmProblem,
    UsfmRow, UsfmVerdict,
};
use tc_api::create::{BurritoBookReview, ReviewBurritoBooks};
use tc_api::ids::{ProjectRef, WallMs};
use tc_api::jobs::{OpenPhase, Phase};
use tc_api::refusal::CreateRefusal;
use tc_api::resources::GatewayRef;
use tc_api::shown::Direction;
use tc_api::{ApiError, Refusal};
use tc_core::BookId;
use tc_journal::fold::ProjectKind;
use tc_journal::keys::{MetaField, MetaPath, PinGroup, SettingKey};
use tc_journal::record::{PinGroupValue, VersificationValue};
use tc_journal::{Json, Record, RecordKey};
use tc_resources::PaneBook;
use tc_versification::{BookCode, StandardScheme, Versification};

use crate::app::App;
use crate::backend::{CommandError, CreateFailure, NewProjectSpec, StoreCommand};
use crate::burrito::Burrito;
use crate::dispatch::Handle;
use crate::feedback::iso_utc_millis;
use crate::jobs::ProgressSink;
use crate::language_search::{LanguageIndex, language_name};
use crate::session::ProjectSession;
use crate::uploads::HeldUpload;
use crate::wire;

fn json(value: Value) -> Result<Json, String> {
    tc_journal::json::parse(value.to_string().as_bytes()).map_err(|e| e.to_string())
}

fn direction_text(direction: Direction) -> &'static str {
    match direction {
        Direction::Ltr => "ltr",
        Direction::Rtl => "rtl",
    }
}

/// The first records of a new project (tC4 `createBible` and `createObs`): the name and the
/// short name in English, the language with its direction, when and in what locale it was
/// made, the versification of a Bible, the three settings the platform does not record, the
/// Door43 code beside the project's own when the dialog offered another (Q35), and the pins of
/// the bundled suite, so a project made here and never opened has its checking language.
pub fn project_records(
    details: &Details,
    folder: &ProjectRef,
    kind: ProjectKind,
    versification: Option<StandardScheme>,
    now: WallMs,
    listed_name: Option<&str>,
) -> Result<Vec<Record>, String> {
    project_records_skipping(
        details,
        folder,
        kind,
        versification,
        now,
        listed_name,
        &BTreeSet::new(),
        crate::backend::store::creation_pins(),
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "internal helper shared by Bible and OBS project creation"
)]
fn project_records_skipping(
    details: &Details,
    folder: &ProjectRef,
    kind: ProjectKind,
    versification: Option<StandardScheme>,
    now: WallMs,
    listed_name: Option<&str>,
    skip_stories: &BTreeSet<tc_journal::StoryNo>,
    pins: Vec<(PinGroup, PinGroupValue)>,
) -> Result<Vec<Record>, String> {
    let meta = |field, value| -> Result<Record, String> {
        Ok(Record::ProjectMeta {
            field,
            value: Some(json(value)?),
        })
    };
    let extra = |path: &str| -> Result<MetaField, String> {
        MetaPath::parse(path)
            .map(MetaField::Extra)
            .map_err(|e| e.to_string())
    };
    let name = details.name.trim();
    let code = details.code.trim();
    // The name the person typed; else the shipped Door43 list's name for the code (tC4's
    // platform named a regional code from its own table); else the code.
    let language = match details.language_name.trim() {
        "" => listed_name.unwrap_or(code),
        named => named,
    };
    let mut records = vec![
        meta(MetaField::Name, json!({ "en": name }))?,
        meta(MetaField::Abbreviation, json!({ "en": folder.as_str() }))?,
        meta(
            MetaField::Languages,
            json!([{
                "name": { "en": language },
                "scriptDirection": direction_text(details.direction),
                "tag": code,
            }]),
        )?,
        meta(extra("meta.dateCreated")?, json!(iso_utc_millis(now)))?,
        meta(extra("meta.defaultLocale")?, json!("en"))?,
    ];
    if let Some(scheme) = versification {
        records.push(Record::Versification {
            value: VersificationValue {
                name: Some(scheme.name().into()),
                bytes: scheme.json().to_owned(),
            },
        });
    }
    let mut setting = |key: &str, value: Value| -> Result<(), String> {
        records.push(Record::Setting {
            key: SettingKey::parse(key).map_err(|e| e.to_string())?,
            value: Some(json(value)?),
        });
        Ok(())
    };
    setting("textDirection", json!(direction_text(details.direction)))?;
    setting("textFont", json!(details.font))?;
    if !details.language_name.trim().is_empty() {
        setting("languageName", json!(details.language_name.trim()))?;
    }
    if let Some(door43) = &details.door43_code {
        setting(
            "door43Language",
            json!({ "code": door43, "name": language }),
        )?;
    }
    for (group, value) in pins {
        records.push(Record::Pins { group, value });
    }
    if kind == ProjectKind::Stories {
        for story in tc_obs::ids::StoryNo::all() {
            let base = tc_obs::story::seed_story(tc_obs::template::template_story(story))
                .map_err(|e| e.to_string())?;
            let story = tc_journal::StoryNo::new(story.get())
                .ok_or_else(|| format!("story {} is not a story number", story.get()))?;
            if skip_stories.contains(&story) {
                continue;
            }
            records.push(Record::StoryBase { story, value: base });
        }
    }
    Ok(records)
}

/// What a request for a project's books names, apart from the books.
fn quiet() -> ProgressSink {
    ProgressSink::new(Phase::Open(OpenPhase::ReadingChanges))
}

fn create_failed(reason: impl Into<String>) -> ApiError {
    ApiError::Refused(Refusal::Create(CreateRefusal::Failed {
        reason: reason.into(),
    }))
}

/// A command the store refused or could not write, in the words of the add-a-book dialog.
fn command_failed(error: CommandError) -> ApiError {
    match wire::error::command_error(error) {
        Ok(api) => api,
        Err(unworded) => create_failed(unworded.0),
    }
}

fn is_default_english(gateway: &GatewayRef) -> bool {
    gateway.language.eq_ignore_ascii_case("en")
        && gateway.owner.eq_ignore_ascii_case("unfoldingWord")
}

impl App {
    /// Builds the `Pins` records for a new project (#1120): the bundled English suite when
    /// none (or default English) is chosen, or the same `apply_gateway_change` +
    /// `source_panes_for_gateway` + `backfill_coverage` transformation a later gateway
    /// change writes. Refuses with [`CreateRefusal::GatewayNotDownloaded`] when the chosen
    /// gateway's required suite is not completely installed.
    async fn creation_pins_for(
        &self,
        gateway: Option<&GatewayRef>,
        kind: ProjectKind,
    ) -> Result<Vec<(PinGroup, PinGroupValue)>, ApiError> {
        let Some(gateway) = gateway.filter(|gw| !is_default_english(gw)) else {
            return Ok(crate::backend::store::creation_pins());
        };
        let found = self.find_gateway(gateway).await?;
        let installed = self.installed_pins().await.map_err(create_failed)?;
        let resource_kind = crate::resources::sets_kind(kind);
        let Some(primary) =
            tc_resources::gateways::language_set_from_installed(&installed, &found, resource_kind)
        else {
            return Err(ApiError::Refused(Refusal::Create(
                CreateRefusal::GatewayNotDownloaded {
                    language: found.autonym.into_owned(),
                    owner: found.owner.into_owned(),
                },
            )));
        };
        let base = tc_resources::suite::project_pins();
        let panes = (kind == ProjectKind::Bible).then(|| {
            tc_resources::gateway_change::source_panes_for_gateway(
                &base.extra_scripture,
                &tc_resources::gateways::gateway_bibles_from_installed(&installed, &found),
            )
        });
        let applied = tc_resources::gateway_change::apply_gateway_change(&base, primary, panes);
        let (filled, _) = tc_resources::resolve::backfill_coverage(&applied, &self.inner.resources);
        Ok(crate::backend::store::pins_records(&filled))
    }

    /// Whether anything in the projects folder has `folder`'s name, without letter case.
    pub(crate) async fn name_taken(&self, folder: &ProjectRef) -> Result<bool, ApiError> {
        let folder = folder.clone();
        self.with_store(move |store| {
            let listing = store.list()?;
            let same = |name: &str| name.eq_ignore_ascii_case(folder.as_str());
            Ok::<_, crate::backend::StoreError>(
                listing.projects.iter().any(|p| same(p.folder.as_str()))
                    || listing.unusable.iter().any(|u| same(&u.name))
                    || listing.others.iter().any(|name| same(name)),
            )
        })
        .await?
        .map_err(|e| create_failed(e.to_string()))
    }

    /// Creates the project `details` describe (tC4 `createBible` and `createObs`, after the
    /// form's checks): the folder its name makes must be free, then one `Store::create`. A
    /// project from a Scripture Burrito (J9d) is one `Store::create_imported` of the Burrito's
    /// records, books and files, with the fields the person changed.
    #[allow(
        clippy::too_many_arguments,
        reason = "internal helper collecting validated creation inputs"
    )]
    async fn create_project(
        &self,
        details: Details,
        kind: ProjectKind,
        versification: Option<StandardScheme>,
        mut texts: Vec<tc_store::BookText>,
        stories: Vec<tc_store::StoryText>,
        burrito: Option<(Burrito, String, BurritoMeta)>,
        gateway: Option<GatewayRef>,
    ) -> Result<Created, ApiError> {
        let folder = details
            .folder()
            .map_err(|refusal| ApiError::Refused(Refusal::Create(refusal)))?;
        let name_in_use = || {
            ApiError::Refused(Refusal::Create(CreateRefusal::NameInUse {
                abbr: folder.to_string(),
            }))
        };
        if self.name_taken(&folder).await? {
            return Err(name_in_use());
        }
        let burrito_has_pins = burrito
            .as_ref()
            .is_some_and(|(burrito, _, _)| burrito.found.has_pins);
        let pins = if burrito_has_pins {
            crate::backend::store::creation_pins()
        } else {
            self.creation_pins_for(gateway.as_ref(), kind).await?
        };
        let code = details.code.trim();
        let listed_name = LanguageIndex::shared().ok().and_then(|index| {
            index
                .rows()
                .find(|row| row.lc.eq_ignore_ascii_case(code))
                .map(|row| language_name(row).to_owned())
        });
        let skip_stories: BTreeSet<tc_journal::StoryNo> = stories.iter().map(|s| s.story).collect();
        let mut records = project_records_skipping(
            &details,
            &folder,
            kind,
            versification,
            self.inner.clock.now(),
            listed_name.as_deref(),
            &skip_stories,
            pins,
        )
        .map_err(create_failed)?;
        let mut carried = Vec::new();
        let mut cause = None;
        if let Some((burrito, file_name, meta)) = burrito {
            records = burrito
                .records(&details, &meta, records)
                .map_err(|refusal| ApiError::Refused(Refusal::Create(refusal)))?;
            carried = burrito.carried_with_edits(&meta)?;
            texts.extend(burrito.texts);
            cause = Some(tc_journal::Cause::Import(
                tc_journal::ImportSource::Burrito {
                    file_name: file_name.as_str().into(),
                },
            ));
        }
        let languages_value = records.iter().find_map(|record| match record {
            Record::ProjectMeta {
                field: MetaField::Languages,
                value: Some(json),
            } => serde_json::from_slice::<Value>(&json.to_canonical()).ok(),
            _ => None,
        });
        let spec = NewProjectSpec {
            folder: folder.clone(),
            kind,
            records,
            texts,
            stories,
            carried,
        };
        let created = self
            .with_store(move |store| match cause {
                Some(cause) => store.create_imported(spec, cause),
                None => store.create(spec),
            })
            .await?;
        match created {
            Ok(()) => {}
            Err(CreateFailure::NameExists) => return Err(name_in_use()),
            Err(CreateFailure::NotHeld(reason)) => {
                let burrito_kind = match kind {
                    ProjectKind::Bible => tc_burrito::ProjectKind::BibleText,
                    ProjectKind::Stories => tc_burrito::ProjectKind::OpenBibleStories,
                };
                let bad_code = languages_value.is_some_and(|value| {
                    tc_burrito::check_field(burrito_kind, "languages", &value).is_err()
                });
                return Err(ApiError::Refused(Refusal::Create(if bad_code {
                    CreateRefusal::CodeNotHeld {
                        code: details.code.trim().to_owned(),
                        reason,
                    }
                } else {
                    CreateRefusal::MetadataNotHeld { reason }
                })));
            }
            Err(CreateFailure::Failed(reason)) => return Err(create_failed(reason)),
            Err(CreateFailure::Unavailable) => {
                return Err(ApiError::Unavailable(tc_api::error::Feature::Writes));
            }
        }
        // Creation counts as use (tC4 `markUsed`): the new card comes first on Home.
        self.inner
            .prefs
            .record_last_used(folder.clone(), self.inner.clock.now());
        self.inner
            .bus
            .publish(tc_api::event::Event::ProjectsChanged);
        Ok(Created { project: folder })
    }

    /// The book's file text for a blank book: the project's literal Bible pane, else the
    /// chapters and verses of its versification (tC4 `seedInitialUsfm`).
    fn blank_source(&self, session: &ProjectSession, book: BookId) -> Result<String, ApiError> {
        let read = session.read();
        let pins = crate::understand::project_pins(&read)
            .map_err(create_failed)?
            .unwrap_or_default();
        match tc_resources::literal_pane_book(&self.inner.resources, &pins, book) {
            PaneBook::Text(usfm) => Ok(usfm),
            PaneBook::Unreadable(reason) => Err(create_failed(format!(
                "the source text of {} cannot be read: {reason}",
                book.english_name()
            ))),
            PaneBook::Absent => {
                let versification = match read.projected(&RecordKey::Versification) {
                    Some(Record::Versification { value }) => {
                        Versification::from_json(&value.bytes).ok()
                    }
                    _ => None,
                };
                let versification = versification
                    .unwrap_or_else(|| StandardScheme::DEFAULT.scheme().versification().clone());
                Ok(tc_usfm::seed::skeleton(
                    book,
                    BookCode::new(book.code())
                        .ok()
                        .and_then(|code| versification.verse_counts(code))
                        .unwrap_or_default(),
                ))
            }
        }
    }

    /// The project's session for adding books: the screen's, or a side one that closes when
    /// the request ends.
    async fn books_session(
        &self,
        project: &ProjectRef,
    ) -> Result<crate::session::SideLease, ApiError> {
        self.inner
            .sessions
            .open_side(project, quiet())
            .await
            .map_err(wire::error::open_failure)
    }

    /// The side session ends and the card reads its project again.
    async fn books_added(&self, lease: crate::session::SideLease, project: &ProjectRef) {
        drop(lease);
        self.inner.sessions.settled(project).await;
        self.inner.bus.publish(tc_api::event::Event::HomeCard {
            project: project.clone(),
        });
    }

    /// What an uploaded file is, and its text when it is a book. The file is read and parsed on
    /// the blocking pool: a book of several megabytes is not a job for the async threads.
    async fn upload_verdict(
        &self,
        file: &HeldUpload,
    ) -> Result<(UsfmVerdict, Option<String>), ApiError> {
        let path = file.path().to_owned();
        let read = tokio::task::spawn_blocking(move || std::fs::read(path).map(classify_usfm))
            .await
            .map_err(|e| create_failed(e.to_string()))?;
        read.map_err(|_| ApiError::BadRequest {
            field: "upload".to_owned(),
            reason: "no such upload".to_owned(),
        })
    }

    /// The books of a new project's USFM files (J9c), judged again here as the dialog judged
    /// them: every file a book, no two files one book. The dialog sends no other, so a file
    /// that fails is a bad request. The uploads stay held until the caller is done with them.
    async fn new_books(
        &self,
        files: &[UsfmFile],
    ) -> Result<(Vec<HeldUpload>, Vec<tc_store::BookText>), ApiError> {
        let held = self.hold_uploads(files.iter().map(|file| &file.upload))?;
        let mut claims = Claims::default();
        let mut texts = Vec::new();
        for (file, upload) in files.iter().zip(&held) {
            let (verdict, text) = self.upload_verdict(upload).await?;
            let book = match verdict {
                UsfmVerdict::Book { book } => claims.claim(&file.name, book, false),
                UsfmVerdict::Refused(problem) => Err(problem),
            }
            .map_err(|problem| ApiError::BadRequest {
                field: "files".to_owned(),
                reason: format!("{}: {problem:?}", file.name),
            })?;
            texts.push(tc_store::BookText {
                book,
                scope: tc_journal::record::Scope::Whole,
                usfm: text.unwrap_or_default(),
                file_name: file.name.clone(),
            });
        }
        Ok((held, texts))
    }

    /// The Burrito of an upload, opened, checked and read on the blocking pool (J9d). The
    /// upload stays held until the caller is done with it.
    async fn read_burrito(
        &self,
        upload: &tc_api::ids::UploadId,
    ) -> Result<(HeldUpload, Burrito), ApiError> {
        let held = self.hold_upload(upload)?;
        let (path, name) = (held.path().to_owned(), held.name().to_owned());
        let read = tokio::task::spawn_blocking(move || {
            std::fs::read(path).map(|bytes| crate::burrito::read(&bytes, &name))
        })
        .await
        .map_err(|e| create_failed(e.to_string()))?
        .map_err(|_| ApiError::BadRequest {
            field: "upload".to_owned(),
            reason: "no such upload".to_owned(),
        })?;
        let burrito = read.map_err(|refusal| ApiError::Refused(Refusal::Create(refusal)))?;
        Ok((held, burrito))
    }

    /// The OBS stories of a new project's Markdown/zip files (#967), checked again on the
    /// server before anything is written: every file valid, no two files claiming one story.
    async fn new_stories(
        &self,
        files: &[MarkdownFile],
    ) -> Result<(Vec<HeldUpload>, Vec<tc_store::StoryText>), ApiError> {
        let held = self.hold_uploads(files.iter().map(|file| &file.upload))?;
        let mut seen: BTreeMap<u8, String> = BTreeMap::new();
        let mut stories = Vec::new();
        for (file, upload) in files.iter().zip(&held) {
            let path = upload.path().to_owned();
            let name = file.name.clone();
            let parsed = tokio::task::spawn_blocking(move || {
                std::fs::read(path).map(|bytes| classify_obs_markdown(&name, &bytes))
            })
            .await
            .map_err(|e| create_failed(e.to_string()))?
            .map_err(|_| ApiError::BadRequest {
                field: "upload".to_owned(),
                reason: "no such upload".to_owned(),
            })?
            .map_err(|problem| ApiError::BadRequest {
                field: "files".to_owned(),
                reason: format!("{}: {problem:?}", file.name),
            })?;
            for story in parsed {
                let no = story.story.get();
                if let Some(first) = seen.get(&no) {
                    return Err(ApiError::BadRequest {
                        field: "files".to_owned(),
                        reason: format!("{}: story {no} is already in {first}", story.file_name),
                    });
                }
                seen.insert(no, story.file_name.clone());
                stories.push(story);
            }
        }
        Ok((held, stories))
    }
}

/// Decodes one `.md` file or `.zip` of `NN.md` story files for New Open Bible Stories (#967).
pub fn classify_obs_markdown(
    name: &str,
    bytes: &[u8],
) -> Result<Vec<tc_store::StoryText>, MarkdownProblem> {
    if std::path::Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        let entries = crate::burrito::read_zip_entries(bytes)
            .map_err(|reason| MarkdownProblem::Damaged { reason })?;
        let mut seen: BTreeMap<u8, String> = BTreeMap::new();
        let mut stories = Vec::new();
        for (entry_path, entry_bytes) in entries {
            if !tc_api::create::is_obs_story_markdown_path(&entry_path) {
                continue;
            }
            let text = String::from_utf8(entry_bytes).map_err(|_| MarkdownProblem::Damaged {
                reason: format!("{entry_path}: file is not UTF-8 text"),
            })?;
            let decoded =
                tc_obs::story::decode_story(&text).map_err(|err| MarkdownProblem::Damaged {
                    reason: format!("{entry_path}: {}", err.with_line(&text)),
                })?;
            let no = decoded.records.story.get();
            if let Some(first) = seen.get(&no) {
                return Err(MarkdownProblem::TwoFiles {
                    story: no,
                    first: first.clone(),
                });
            }
            seen.insert(no, entry_path.clone());
            let story = tc_journal::StoryNo::new(no).ok_or_else(|| MarkdownProblem::Damaged {
                reason: format!("{entry_path}: invalid story number {no}"),
            })?;
            stories.push(tc_store::StoryText {
                story,
                markdown: text,
                file_name: format!("{name}: {entry_path}"),
            });
        }
        if stories.is_empty() {
            return Err(MarkdownProblem::NoStories);
        }
        stories.sort_by_key(|s| s.story.get());
        Ok(stories)
    } else {
        let text = std::str::from_utf8(bytes).map_err(|_| MarkdownProblem::NotText)?;
        let decoded =
            tc_obs::story::decode_story(text).map_err(|err| MarkdownProblem::Damaged {
                reason: err.with_line(text),
            })?;
        let no = decoded.records.story.get();
        let story = tc_journal::StoryNo::new(no).ok_or_else(|| MarkdownProblem::Damaged {
            reason: format!("invalid story number {no}"),
        })?;
        Ok(vec![tc_store::StoryText {
            story,
            markdown: text.to_owned(),
            file_name: name.to_owned(),
        }])
    }
}

/// What an uploaded file is (tC4 `classifyUsfmFiles`' damage checks). The text comes back with
/// the book, so the caller reads the file once.
pub fn classify_usfm(bytes: Vec<u8>) -> (UsfmVerdict, Option<String>) {
    let refused = |problem| (UsfmVerdict::Refused(problem), None);
    let Ok(text) = String::from_utf8(bytes) else {
        return refused(UsfmProblem::NotText);
    };
    let parts = match tc_usfm::codec::decompose(&text) {
        Ok(parts) => parts,
        Err(error) => {
            return refused(UsfmProblem::Damaged {
                reason: error.to_string(),
            });
        }
    };
    let Some(book) = tc_usfm::seed::id_book(&parts.header) else {
        return refused(UsfmProblem::NoId);
    };
    if parts.chapters.is_empty() {
        return refused(UsfmProblem::Damaged {
            reason: "the file has no chapters or verses".to_owned(),
        });
    }
    (UsfmVerdict::Book { book }, Some(text))
}

impl Handle<Bible> for App {
    async fn handle(&self, req: Bible) -> Result<Created, ApiError> {
        let scheme =
            StandardScheme::from_name(&req.versification).ok_or_else(|| ApiError::BadRequest {
                field: "versification".to_owned(),
                reason: "not a standard versification".to_owned(),
            })?;
        // The books are read first: a file that fails leaves nothing, and a create that fails
        // gives the files back for the next press.
        let (mut held, texts) = self.new_books(&req.files).await?;
        let burrito = match &req.burrito {
            Some(BurritoCreate { upload, meta }) => {
                let (upload, burrito) = self.read_burrito(upload).await?;
                let name = upload.name().to_owned();
                held.push(upload);
                Some((burrito, name, meta.clone()))
            }
            None => None,
        };
        // A Burrito's own versification is one of its records; the chosen one is not written.
        let scheme = match &burrito {
            Some((burrito, _, _)) if burrito.found.guess.is_none() => None,
            _ => Some(scheme),
        };
        let created = self
            .create_project(
                req.details,
                ProjectKind::Bible,
                scheme,
                texts,
                Vec::new(),
                burrito,
                req.gateway,
            )
            .await?;
        crate::uploads::used_up(held);
        Ok(created)
    }
}

impl Handle<ReadBurrito> for App {
    async fn handle(&self, req: ReadBurrito) -> Result<BurritoFound, ApiError> {
        let (_held, burrito) = self.read_burrito(&req.upload).await?;
        Ok(burrito.found)
    }
}

impl App {
    async fn compare_burrito(
        &self,
        burrito: std::sync::Arc<Burrito>,
        session: &ProjectSession,
    ) -> Result<(BurritoBookReview, Vec<Record>), ApiError> {
        let snapshot = session.read();
        let project = session.id().clone();
        tokio::task::spawn_blocking(move || {
            crate::burrito_review::review(&burrito, &snapshot, &project)
        })
        .await
        .map_err(|error| create_failed(error.to_string()))?
    }
}

impl Handle<ReviewBurritoBooks> for App {
    async fn handle(&self, req: ReviewBurritoBooks) -> Result<BurritoBookReview, ApiError> {
        let (_held, burrito) = self.read_burrito(&req.upload).await?;
        let lease = self.books_session(&req.project).await?;
        self.compare_burrito(std::sync::Arc::new(burrito), lease.session())
            .await
            .map(|(review, _)| review)
    }
}

impl Handle<tc_api::create::AddBurritoBooks> for App {
    async fn handle(
        &self,
        req: tc_api::create::AddBurritoBooks,
    ) -> Result<tc_api::create::BurritoAddOutcome, ApiError> {
        use tc_api::create::BurritoAddOutcome;
        use tc_journal::command::{BookSidecar, BurritoBookImport};
        let (_held, burrito) = self.read_burrito(&req.upload).await?;
        let burrito = std::sync::Arc::new(burrito);
        let lease = self.books_session(&req.project).await?;
        let session = lease.session().clone();
        let (review, context) = self.compare_burrito(burrito.clone(), &session).await?;
        if review.review != req.review {
            return Ok(BurritoAddOutcome::ReviewChanged {
                review: Box::new(review),
                rows: Vec::new(),
            });
        }
        let mut claims = Claims::default();
        let mut rows = Vec::new();
        for book in req.books {
            let Some(text) = burrito.texts.iter().find(|text| text.book == book) else {
                rows.push(UsfmRow {
                    name: book.code().into(),
                    outcome: UsfmOutcome::NotAdded {
                        reason: "This book is not in the Scripture Burrito.".into(),
                    },
                });
                continue;
            };
            let held = !session
                .read()
                .heads(&RecordKey::BookPresence(book))
                .is_empty();
            let outcome = match claims.claim(book.code(), book, held) {
                Err(problem) => UsfmOutcome::Refused(problem),
                Ok(book) => {
                    let sidecars = burrito
                        .records
                        .iter()
                        .filter_map(|record| match record {
                            Record::Alignment {
                                book: held,
                                chapter,
                                verse,
                                value,
                            } if *held == book => Some(BookSidecar::Alignment {
                                chapter: *chapter,
                                verse: *verse,
                                value: value.clone(),
                            }),
                            Record::Check { key, value } if key.book() == Some(book) => {
                                Some(BookSidecar::Check {
                                    key: key.clone(),
                                    value: value.clone(),
                                })
                            }
                            _ => None,
                        })
                        .collect();
                    let command = StoreCommand::add_burrito_book(
                        text.clone(),
                        BurritoBookImport {
                            reviewed: context.clone(),
                            sidecars,
                        },
                    )
                    .requested_by(req.request);
                    match session.handle().submit(command).await {
                        Ok(_) => UsfmOutcome::Added { book },
                        Err(CommandError::PlanStale) => {
                            let (review, _) =
                                self.compare_burrito(burrito.clone(), &session).await?;
                            self.books_added(lease, &req.project).await;
                            return Ok(BurritoAddOutcome::ReviewChanged {
                                review: Box::new(review),
                                rows,
                            });
                        }
                        Err(error) => UsfmOutcome::NotAdded {
                            reason: error.to_string(),
                        },
                    }
                }
            };
            rows.push(UsfmRow {
                name: book.code().into(),
                outcome,
            });
        }
        self.books_added(lease, &req.project).await;
        // One upload serves several books and retries. The dialog drops it on close.
        Ok(BurritoAddOutcome::Added(UsfmAdded { rows }))
    }
}

impl Handle<GuessUsfm> for App {
    async fn handle(&self, req: GuessUsfm) -> Result<tc_api::import::SchemeGuess, ApiError> {
        let (_held, texts) = self.new_books(&req.files).await?;
        tokio::task::spawn_blocking(move || {
            let shapes: Vec<_> = texts
                .iter()
                .filter_map(|text| {
                    let parts = tc_usfm::codec::decompose(&text.usfm).ok()?;
                    Some(crate::import::shape(text.book, &parts))
                })
                .collect();
            crate::import::scheme_guess(&shapes)
        })
        .await
        .map_err(|e| create_failed(e.to_string()))
    }
}

impl Handle<Obs> for App {
    async fn handle(&self, req: Obs) -> Result<Created, ApiError> {
        let (held, stories) = self.new_stories(&req.files).await?;
        let created = self
            .create_project(
                req.details,
                ProjectKind::Stories,
                None,
                Vec::new(),
                stories,
                None,
                req.gateway,
            )
            .await?;
        crate::uploads::used_up(held);
        Ok(created)
    }
}

impl Handle<AddBlankBooks> for App {
    /// Each book the project does not hold is one `AddBook`, in the order asked. One that
    /// fails stops the request; the books before it stay added.
    async fn handle(&self, req: AddBlankBooks) -> Result<BooksAdded, ApiError> {
        let lease = self.books_session(&req.project).await?;
        let session = lease.session().clone();
        let mut added = Vec::new();
        let mut outcome = Ok(());
        for book in req.books {
            if added.contains(&book)
                || !session
                    .read()
                    .heads(&RecordKey::BookPresence(book))
                    .is_empty()
            {
                continue;
            }
            let step = async {
                let source = self.blank_source(&session, book)?;
                session
                    .handle()
                    .submit(StoreCommand::add_book(book, source).requested_by(req.request))
                    .await
                    .map_err(command_failed)
            };
            match step.await {
                Ok(_) => added.push(book),
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            }
        }
        self.books_added(lease, &req.project).await;
        outcome.map(|()| BooksAdded { added })
    }
}

/// The UI's dialog has no more use for an upload: it is deleted now, unless a job took it.
impl Handle<tc_api::upload::DropUpload> for App {
    async fn handle(&self, req: tc_api::upload::DropUpload) -> Result<(), ApiError> {
        let Some(uploads) = self.inner.uploads.get().cloned() else {
            return Ok(());
        };
        // One unlink of a file that may be 4 GiB: off the async threads.
        let _ = tokio::task::spawn_blocking(move || uploads.drop_stored(&req.upload)).await;
        Ok(())
    }
}

impl Handle<ReviewUsfm> for App {
    async fn handle(&self, req: ReviewUsfm) -> Result<UsfmVerdict, ApiError> {
        let file = self.hold_upload(&req.file.upload)?;
        Ok(self.upload_verdict(&file).await?.0)
    }
}

impl Handle<ReviewMarkdown> for App {
    async fn handle(&self, req: ReviewMarkdown) -> Result<MarkdownVerdict, ApiError> {
        let file = self.hold_upload(&req.file.upload)?;
        let name = req.file.name;
        let path = file.path().to_owned();
        let read = tokio::task::spawn_blocking(move || {
            std::fs::read(path).map(|bytes| match classify_obs_markdown(&name, &bytes) {
                Ok(stories) => MarkdownVerdict::Stories {
                    stories: stories.into_iter().map(|s| s.story.get()).collect(),
                },
                Err(problem) => MarkdownVerdict::Refused(problem),
            })
        })
        .await
        .map_err(|e| create_failed(e.to_string()))?;
        read.map_err(|_| ApiError::BadRequest {
            field: "upload".to_owned(),
            reason: "no such upload".to_owned(),
        })
    }
}

impl Handle<AddUsfmBooks> for App {
    /// Each file is its own row. A file that cannot be added is refused in its row and the
    /// rest still add; a file the store did not write leaves no trace of its book (#767).
    async fn handle(&self, req: AddUsfmBooks) -> Result<UsfmAdded, ApiError> {
        let held = self.hold_uploads(req.files.iter().map(|file| &file.upload))?;
        let lease = self.books_session(&req.project).await?;
        let session = lease.session().clone();
        let mut claims = Claims::default();
        let mut rows = Vec::new();
        for (file, held) in req.files.iter().zip(held) {
            let (verdict, text) = match self.upload_verdict(&held).await {
                Ok(read) => read,
                Err(error) => {
                    self.books_added(lease, &req.project).await;
                    return Err(error);
                }
            };
            let outcome = match verdict {
                UsfmVerdict::Refused(problem) => UsfmOutcome::Refused(problem),
                UsfmVerdict::Book { book } => {
                    let held = !session
                        .read()
                        .heads(&RecordKey::BookPresence(book))
                        .is_empty();
                    match claims.claim(&file.name, book, held) {
                        Err(problem) => UsfmOutcome::Refused(problem),
                        Ok(book) => {
                            let text = text.unwrap_or_default();
                            let command =
                                StoreCommand::add_book_text(book, text, file.name.clone())
                                    .requested_by(req.request);
                            match session.handle().submit(command).await {
                                Ok(_) => UsfmOutcome::Added { book },
                                Err(error) => UsfmOutcome::NotAdded {
                                    reason: error.to_string(),
                                },
                            }
                        }
                    }
                }
            };
            held.used_up();
            rows.push(UsfmRow {
                name: file.name.clone(),
                outcome,
            });
        }
        self.books_added(lease, &req.project).await;
        Ok(UsfmAdded { rows })
    }
}
