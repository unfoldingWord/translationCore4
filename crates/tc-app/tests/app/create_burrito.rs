//! J9d (#845): a new Bible project from a Scripture Burrito, through `App::request` on tc-store
//! over its in-memory file system. The Burrito is read and checked before anything is written;
//! Create makes the project, its books, sidecars, metadata and other files in one write.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use tc_api::ApiError;
use tc_api::Refusal;
use tc_api::create::{
    AddBlankBooks, AddBurritoBooks, Bible, BurritoAddOutcome, BurritoCopyright, BurritoCreate,
    BurritoFound, BurritoLicenseFile, BurritoMeta, CopyrightLicense, CopyrightStatement, Details,
    ReadBurrito, ReviewBurritoBooks, UsfmProblem, UsfmVerdict,
};
use tc_api::event::CheckpointOutcome;
use tc_api::home::List;
use tc_api::ids::{ProjectRef, UploadId};
use tc_api::refusal::CreateRefusal;
use tc_api::shown::Direction;
use tc_app::StoreChoice;
use tc_core::BookId;
use tc_journal::{Json, RecordKey};

use super::common::{Parts, TestApp, post, rid};
use crate::counting_store::{CountingStore, SharedStore};
use crate::store_world::{StoreWorld, assert_valid_burrito, files, store_world};

const SAMPLE: &str = "../../fixtures/tc4/sample-burrito";

async fn app() -> (tempfile::TempDir, TestApp, StoreWorld) {
    let world = store_world();
    let store = Arc::new(CountingStore::new(SharedStore(world.store())));
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data/uploads")).unwrap();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(store.clone());
    })
    .await;
    (dir, t, world)
}

/// The sample Burrito's files (tC4 shape: books, sidecars, `vrs.json`), by path.
fn sample() -> BTreeMap<String, Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE);
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let rel = path.strip_prefix(&root).unwrap().to_string_lossy();
                out.insert(rel.replace('\\', "/"), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn metadata_of(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files["metadata.json"]).unwrap()
}

/// Adds `path` to the Burrito and to its ingredient list, or takes it out of both.
fn set_file(files: &mut BTreeMap<String, Vec<u8>>, path: &str, bytes: Option<&[u8]>) {
    let mut meta = metadata_of(files);
    match bytes {
        Some(bytes) => {
            files.insert(path.to_owned(), bytes.to_vec());
            let facts = tc_burrito::FileFacts::of(bytes);
            meta["ingredients"][path] = json!({
                "checksum": { "md5": facts.md5.to_string() },
                "mimeType": "text/markdown",
                "size": facts.size,
            });
        }
        None => {
            files.remove(path);
            meta["ingredients"].as_object_mut().unwrap().remove(path);
        }
    }
    files.insert(
        "metadata.json".to_owned(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
}

/// Replaces the bytes of an ingredient the Burrito lists, and its checksum and size.
fn rewrite(files: &mut BTreeMap<String, Vec<u8>>, path: &str, bytes: &[u8]) {
    let mut meta = metadata_of(files);
    let facts = tc_burrito::FileFacts::of(bytes);
    meta["ingredients"][path]["checksum"] = json!({ "md5": facts.md5.to_string() });
    meta["ingredients"][path]["size"] = json!(facts.size);
    files.insert(path.to_owned(), bytes.to_vec());
    files.insert(
        "metadata.json".to_owned(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
}

fn zip(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        writer
            .start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Puts a file where the server's upload route would have stored it.
fn upload(dir: &Path, n: u8, bytes: &[u8]) -> UploadId {
    let id = UploadId::parse(&format!("{n:032x}")).unwrap();
    std::fs::write(dir.join("app-data/uploads").join(id.as_str()), bytes).unwrap();
    id
}

fn uploaded(dir: &Path, id: &UploadId) -> bool {
    dir.join("app-data/uploads").join(id.as_str()).exists()
}

fn create(n: u8, details: Details, burrito: UploadId, meta: BurritoMeta) -> Bible {
    Bible {
        request: rid(n),
        details,
        versification: "eng".to_owned(),
        files: Vec::new(),
        burrito: Some(BurritoCreate {
            upload: burrito,
            meta,
        }),
        gateway: None,
    }
}

async fn listed(t: &TestApp) -> Vec<ProjectRef> {
    post(&t.app, &List {})
        .await
        .unwrap()
        .cards
        .into_iter()
        .map(|card| card.project)
        .collect()
}

async fn read(t: &TestApp, upload: &UploadId) -> Result<BurritoFound, ApiError> {
    post(
        &t.app,
        &ReadBurrito {
            upload: upload.clone(),
        },
    )
    .await
}

/// INV-BURRITO-BOOK-REVIEW: the inventory uses current project presence without taking in
/// any book, and the uploaded Burrito stays available for another review or New Bible.
#[tokio::test]
async fn burrito_book_review_classifies_without_importing_or_consuming_the_upload() {
    let (dir, t, world) = app().await;
    let id = upload(dir.path(), 1, &zip(&sample()));
    let found = read(&t, &id).await.unwrap();
    let mut details = found.details.clone();
    details.name = "Receiving project".to_owned();
    let created = post(
        &t.app,
        &Bible {
            request: rid(1),
            details,
            versification: "eng".to_owned(),
            files: Vec::new(),
            burrito: None,
            gateway: None,
        },
    )
    .await
    .unwrap();
    let req = ReviewBurritoBooks {
        project: created.project.clone(),
        upload: id.clone(),
    };
    let review = post(&t.app, &req).await.unwrap();
    assert_eq!(review.found, found);
    assert_eq!(
        review.rows,
        vec![
            UsfmVerdict::Book {
                book: BookId::Jonah
            },
            UsfmVerdict::Book {
                book: BookId::Titus
            },
        ],
        "INV-BURRITO-BOOK-REVIEW: books not held are new"
    );

    post(
        &t.app,
        &AddBlankBooks {
            request: rid(2),
            project: created.project.clone(),
            books: vec![BookId::Titus],
        },
    )
    .await
    .unwrap();
    // Keep the screen's session open: the review must share it, and must not save or close it.
    let opened = t
        .app
        .sessions()
        .open_screen(&created.project, super::common::open_progress())
        .await
        .unwrap();
    let session = t.app.sessions().reader(&opened.at).unwrap();
    let seq = session.read().seq();
    let before = files(&world.fs, &world.folder(&created.project));
    let expected_reads = session.read().book_import_context().len() as u64 + 2;
    let counts = t.app.counters();
    let review = post(&t.app, &req).await.unwrap();
    assert_eq!(
        review.rows,
        vec![
            UsfmVerdict::Book {
                book: BookId::Jonah
            },
            UsfmVerdict::Refused(UsfmProblem::Exists {
                book: BookId::Titus
            }),
        ],
        "INV-BURRITO-BOOK-REVIEW: a later review reads current presence"
    );
    assert_eq!(
        t.app.counters().since(&counts).records_read,
        expected_reads,
        "INV-BURRITO-BOOK-REVIEW: context and one presence read per incoming book"
    );
    assert_eq!(
        session.read().seq(),
        seq,
        "INV-BURRITO-BOOK-REVIEW: no commands"
    );
    assert_eq!(
        files(&world.fs, &world.folder(&created.project)),
        before,
        "INV-BURRITO-BOOK-REVIEW: the project's files do not change"
    );
    assert!(
        uploaded(dir.path(), &id),
        "INV-BURRITO-BOOK-REVIEW: upload kept"
    );
    assert_eq!(read(&t, &id).await.unwrap(), found);
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
}

fn refused(error: ApiError) -> CreateRefusal {
    match error {
        ApiError::Refused(Refusal::Create(refusal)) => refusal,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn burrito_add_keeps_the_projects_context_and_imports_whole_book_sidecars() {
    let (dir, t, world) = app().await;
    let source = sample();
    let id = upload(dir.path(), 20, &zip(&source));
    let found = read(&t, &id).await.unwrap();
    let mut details = found.details.clone();
    details.name = "Existing project".to_owned();
    details.code = "kr".to_owned();
    details.language_name = "Kanuri".to_owned();
    details.direction = Direction::Rtl;
    let project = post(
        &t.app,
        &Bible {
            request: rid(20),
            details,
            versification: "eng".into(),
            files: vec![],
            burrito: None,
            gateway: None,
        },
    )
    .await
    .unwrap()
    .project;
    post(
        &t.app,
        &AddBlankBooks {
            request: rid(21),
            project: project.clone(),
            books: vec![BookId::Jonah],
        },
    )
    .await
    .unwrap();
    let before = files(&world.fs, &world.folder(&project));
    let review = post(
        &t.app,
        &ReviewBurritoBooks {
            project: project.clone(),
            upload: id.clone(),
        },
    )
    .await
    .unwrap();
    assert!(
        !review.differences.is_empty(),
        "INV-BURRITO-REVIEW: differences precede Add"
    );
    for kind in [
        tc_api::create::BurritoDifferenceKind::Language,
        tc_api::create::BurritoDifferenceKind::Identity,
        tc_api::create::BurritoDifferenceKind::Sources,
        tc_api::create::BurritoDifferenceKind::Metadata,
    ] {
        assert!(
            review.differences.iter().any(|row| row.kind == kind),
            "INV-BURRITO-REVIEW: {kind:?} difference is listed"
        );
    }
    let done = post(
        &t.app,
        &AddBurritoBooks {
            request: rid(22),
            project: project.clone(),
            upload: id.clone(),
            review: review.review,
            books: vec![BookId::Titus, BookId::Jonah],
        },
    )
    .await
    .unwrap();
    let BurritoAddOutcome::Added(done) = done else {
        panic!("INV-BURRITO-REVIEW: unchanged review can add")
    };
    assert!(matches!(
        done.rows[0].outcome,
        tc_api::create::UsfmOutcome::Added {
            book: BookId::Titus
        }
    ));
    assert!(matches!(
        done.rows[1].outcome,
        tc_api::create::UsfmOutcome::Refused(UsfmProblem::Exists {
            book: BookId::Jonah
        })
    ));
    let after = files(&world.fs, &world.folder(&project));
    for path in [
        "ingredients/JON.usfm",
        "ingredients/vrs.json",
        "ingredients/checking/resources.json",
        "ingredients/checking/settings.json",
    ] {
        assert_eq!(
            after.get(path),
            before.get(path),
            "INV-BURRITO-ADD: keep {path}"
        );
    }
    for field in KEPT {
        assert_eq!(
            at(&metadata_of(&after), field),
            at(&metadata_of(&before), field),
            "INV-BURRITO-ADD: keep {field}"
        );
    }
    assert_eq!(
        after["ingredients/TIT.usfm"],
        source["ingredients/TIT.usfm"]
    );
    assert_valid_burrito(&world.fs, &world.folder(&project));
    assert!(
        uploaded(dir.path(), &id),
        "the dialog keeps the upload for partial retries"
    );

    let id = upload(dir.path(), 23, &zip(&source));
    let expected = post(&t.app, &create(23, found.details, id, found.meta))
        .await
        .unwrap();
    let expected = world.open(&expected.project);
    let actual = world.open(&project);
    let expected_fold = expected.snapshot();
    let actual_fold = actual.snapshot();
    let keys: Vec<_> = expected_fold
        .fold()
        .book_keys(BookId::Titus)
        .into_iter()
        .filter(|key| matches!(key, RecordKey::Alignment(..) | RecordKey::Check(_)))
        .collect();
    assert!(!keys.is_empty());
    for key in keys {
        assert_eq!(
            actual_fold.fold().projected(&key),
            expected_fold.fold().projected(&key),
            "INV-BURRITO-ADD: keep sidecar {key:?}"
        );
    }
    expected.close().await.unwrap();
    actual.close().await.unwrap();
}

#[tokio::test]
async fn burrito_add_requires_a_new_review_when_the_project_changes() {
    let (dir, t, world) = app().await;
    let id = upload(dir.path(), 30, &zip(&sample()));
    let req = ReviewBurritoBooks {
        project: world.bible.clone(),
        upload: id.clone(),
    };
    let review = post(&t.app, &req).await.unwrap();
    t.app.sessions().settled(&world.bible).await;
    let handle = world.open(&world.bible);
    let key = RecordKey::Setting(tc_journal::keys::SettingKey::parse("textFont").unwrap());
    let shown = handle.snapshot().mint(&key, None).unwrap();
    handle
        .submit(tc_app::backend::StoreCommand::set_setting(
            shown,
            Some(Json::Str("Changed font".into())),
        ))
        .await
        .unwrap();
    handle.close().await.unwrap();
    let before = files(&world.fs, &world.folder(&world.bible));
    let done = post(
        &t.app,
        &AddBurritoBooks {
            request: rid(30),
            project: world.bible.clone(),
            upload: id.clone(),
            review: review.review,
            books: vec![BookId::Titus],
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(done, BurritoAddOutcome::ReviewChanged { .. }),
        "INV-BURRITO-REVIEW: changed context needs another review"
    );
    t.app.sessions().settled(&world.bible).await;
    assert_eq!(files(&world.fs, &world.folder(&world.bible)), before);
    assert!(uploaded(dir.path(), &id));
}

#[tokio::test]
async fn burrito_review_names_missing_renumbered_references_and_actual_sidecar_sources() {
    use tc_api::create::{BurritoDifferenceKind as Kind, BurritoReferenceProblem as Problem};
    let (dir, t, world) = app().await;
    let mut source = sample();
    let mut vrs: Value = serde_json::from_slice(&source["ingredients/vrs.json"]).unwrap();
    vrs["maxVerses"]["TIT"]
        .as_array_mut()
        .unwrap()
        .push(json!("1"));
    vrs["mappedVerses"]["TIT 1:1"] = json!("TIT 1:2");
    rewrite(
        &mut source,
        "ingredients/vrs.json",
        &serde_json::to_vec(&vrs).unwrap(),
    );
    let mut text = String::from_utf8(source["ingredients/TIT.usfm"].clone()).unwrap();
    text.push_str("\n\\c 4\n\\p\n\\v 1 An additional chapter.\n");
    rewrite(&mut source, "ingredients/TIT.usfm", text.as_bytes());
    let path = "ingredients/checking/translationNotes/TIT.json";
    let mut checks: Value = serde_json::from_slice(&source[path]).unwrap();
    for decision in checks["decisions"].as_array_mut().unwrap() {
        decision["invalidated"] = json!(true);
        decision["pinnedResource"] =
            json!({"repoPath": "git.door43.org/es-419_gl/es-419_tn", "sha": "f".repeat(40)});
    }
    rewrite(&mut source, path, &serde_json::to_vec(&checks).unwrap());
    let id = upload(dir.path(), 40, &zip(&source));
    let review = post(
        &t.app,
        &ReviewBurritoBooks {
            project: world.bible,
            upload: id,
        },
    )
    .await
    .unwrap();
    assert!(
        review
            .references
            .iter()
            .any(|row| row.problem == Problem::Missing && row.reference == "TIT 4:1"),
        "INV-BURRITO-REVIEW: missing chapter is named"
    );
    assert!(
        review
            .references
            .iter()
            .any(|row| row.problem == Problem::NumberedElsewhere
                && row.reference == "TIT 1:1"
                && row.mapped_to == ["TIT 1:2"]),
        "INV-BURRITO-REVIEW: numbering changes are named"
    );
    assert!(
        review
            .differences
            .iter()
            .any(|row| row.kind == Kind::Sources
                && row
                    .incoming
                    .as_ref()
                    .is_some_and(|source| source.contains(&"f".repeat(40)))),
        "INV-BURRITO-REVIEW: decisions' actual source stamp is shown even when general pins match"
    );
}

#[tokio::test]
async fn burrito_review_names_missing_references_when_the_schemes_match() {
    use tc_api::create::{BurritoDifferenceKind as Kind, BurritoReferenceProblem as Problem};
    let (dir, t, world) = app().await;
    let mut source = sample();
    let mut text = String::from_utf8(source["ingredients/TIT.usfm"].clone()).unwrap();
    text.push_str("\n\\c 4\n\\p\n\\v 1 An additional chapter.\n");
    rewrite(&mut source, "ingredients/TIT.usfm", text.as_bytes());
    let id = upload(dir.path(), 41, &zip(&source));
    let review = post(
        &t.app,
        &ReviewBurritoBooks {
            project: world.bible,
            upload: id,
        },
    )
    .await
    .unwrap();
    assert!(
        !review
            .differences
            .iter()
            .any(|row| row.kind == Kind::Versification),
        "the Burrito keeps the project's own vrs.json"
    );
    assert!(
        review
            .references
            .iter()
            .any(|row| row.problem == Problem::Missing && row.reference == "TIT 4:1"),
        "INV-BURRITO-REVIEW: a verse the project's scheme lacks is named under an equal scheme"
    );
    assert!(
        review
            .references
            .iter()
            .all(|row| row.problem == Problem::Missing),
        "an equal scheme numbers nothing elsewhere"
    );
}

#[tokio::test]
async fn burrito_review_does_not_invent_a_source_difference_when_neither_side_has_a_stamp() {
    let (dir, t, world) = app().await;
    let handle = world
        .backend
        .store()
        .open(
            &world.folder(&world.bible),
            &tc_store::OpenOptions::default(),
        )
        .unwrap();
    let key = RecordKey::Pins(tc_journal::keys::PinGroup::OriginalLanguage);
    let shown = handle.snapshot().token(&key, None).unwrap();
    handle
        .submit(tc_journal::command::Command::SetPins {
            shown,
            value: tc_journal::record::PinGroupValue(BTreeMap::new()),
        })
        .wait()
        .unwrap();
    handle.close().unwrap();
    for (n, version) in [(51, ""), (52, "v0.34")] {
        let mut source = sample();
        let path = "ingredients/checking/alignments/TIT.json";
        let mut alignments: Value = serde_json::from_slice(&source[path]).unwrap();
        for chapter in alignments["chapters"].as_object_mut().unwrap().values_mut() {
            for verse in chapter.as_object_mut().unwrap().values_mut() {
                let verse = verse.as_object_mut().unwrap();
                verse.remove("source");
                verse.insert("sourceVersion".into(), json!(version));
            }
        }
        rewrite(&mut source, path, &serde_json::to_vec(&alignments).unwrap());
        let id = upload(dir.path(), n, &zip(&source));
        let review = post(
            &t.app,
            &ReviewBurritoBooks {
                project: world.bible.clone(),
                upload: id,
            },
        )
        .await
        .unwrap();
        let alignment = review
            .differences
            .iter()
            .find(|row| row.field == "TIT · Alignment");
        if version.is_empty() {
            assert!(
                alignment.is_none(),
                "INV-BURRITO-REVIEW: two unknown sources do not establish a difference: {alignment:?}"
            );
        } else {
            let alignment = alignment.expect("a recorded incoming version still needs review");
            assert_eq!(alignment.current, None);
            assert_eq!(alignment.incoming.as_deref(), Some(version));
        }
    }
}

#[tokio::test]
async fn burrito_adds_two_missing_books_in_the_same_request() {
    let (dir, t, world) = app().await;
    let source = sample();
    let id = upload(dir.path(), 53, &zip(&source));
    let found = read(&t, &id).await.unwrap();
    let mut details = found.details;
    details.name = "Two books".into();
    let created = post(
        &t.app,
        &Bible {
            request: rid(53),
            details,
            versification: "eng".into(),
            files: Vec::new(),
            burrito: None,
            gateway: None,
        },
    )
    .await
    .unwrap();
    let review = post(
        &t.app,
        &ReviewBurritoBooks {
            project: created.project.clone(),
            upload: id.clone(),
        },
    )
    .await
    .unwrap();
    let done = post(
        &t.app,
        &AddBurritoBooks {
            project: created.project.clone(),
            request: rid(54),
            upload: id,
            review: review.review,
            books: vec![BookId::Jonah, BookId::Titus],
        },
    )
    .await
    .unwrap();
    let BurritoAddOutcome::Added(done) = done else {
        panic!("unchanged project needs no new review");
    };
    assert_eq!(done.rows.len(), 2);
    for (row, book) in done.rows.iter().zip([BookId::Jonah, BookId::Titus]) {
        assert!(
            matches!(row.outcome, tc_api::create::UsfmOutcome::Added { book: added } if added == book),
            "both books use the same request id: {row:?}"
        );
    }
    t.app.sessions().settled(&created.project).await;
    let added = files(&world.fs, &world.folder(&created.project));
    for path in ["ingredients/JON.usfm", "ingredients/TIT.usfm"] {
        assert_eq!(added.get(path), source.get(path), "keep all text of {path}");
    }
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
}

#[tokio::test]
async fn burrito_book_review_keeps_removed_books_unavailable_and_handles_no_vrs() {
    let (dir, t, world) = app().await;
    let mut source = sample();
    set_file(&mut source, "ingredients/vrs.json", None);
    let id = upload(dir.path(), 1, &zip(&source));
    let req = ReviewBurritoBooks {
        project: world.bible.clone(),
        upload: id.clone(),
    };
    let expected = vec![
        UsfmVerdict::Refused(UsfmProblem::Exists {
            book: BookId::Jonah,
        }),
        UsfmVerdict::Refused(UsfmProblem::Exists {
            book: BookId::Titus,
        }),
    ];
    let review = post(&t.app, &req).await.unwrap();
    assert_eq!(
        review.rows, expected,
        "INV-BURRITO-BOOK-REVIEW: all books exist"
    );
    assert!(
        review.found.guess.is_some(),
        "INV-BURRITO-BOOK-REVIEW: no vrs uses the reader's guess"
    );
    t.app.sessions().settled(&world.bible).await;
    let project = world.open(&world.bible);
    let handle = project.store_handle().unwrap();
    handle
        .submit(tc_journal::command::Command::RemoveBook {
            book: BookId::Titus,
            presence_shown: handle
                .mint(&RecordKey::BookPresence(BookId::Titus), None)
                .unwrap(),
        })
        .await
        .unwrap();
    drop(handle);
    project.close().await.unwrap();
    let opened = t
        .app
        .sessions()
        .open_screen(&world.bible, super::common::open_progress())
        .await
        .unwrap();
    let session = t.app.sessions().reader(&opened.at).unwrap();
    let seq = session.read().seq();
    let review = post(&t.app, &req).await.unwrap();
    assert_eq!(
        review.rows, expected,
        "INV-BURRITO-BOOK-REVIEW: removed text must not be replaced"
    );
    assert_eq!(
        session.read().seq(),
        seq,
        "INV-BURRITO-BOOK-REVIEW: no commands"
    );
    assert!(uploaded(dir.path(), &id));
}

/// The non-derived fields of `metadata.json` that P9 compares, by dotted path.
const KEPT: &[&str] = &[
    "identification.name",
    "identification.description",
    "identification.abbreviation",
    "languages",
    "copyright",
    "confidential",
    "localizedNames",
    "meta.dateCreated",
    "meta.defaultLocale",
];

fn at<'a>(doc: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(doc, |value, part| &value[part])
}

/// J9d: the Burrito is read before anything is written, and fills the fields; its own
/// versification offers no choice. Create makes the project with every book byte for byte,
/// the alignments and decisions, `vrs.json` byte for byte, every non-derived metadata field as
/// written (P9) and the other files carried, in one write: a valid Scripture Burrito.
#[tokio::test]
async fn a_bible_from_a_burrito_keeps_its_books_sidecars_metadata_and_files() {
    let (dir, t, world) = app().await;
    let mut source = sample();
    let license = b"# License\n\nCC BY-SA 4.0\n";
    set_file(&mut source, "ingredients/LICENSE.md", Some(license));
    let id = upload(dir.path(), 1, &zip(&source));
    let before = listed(&t).await;

    let found = read(&t, &id).await.unwrap();
    assert_eq!(
        found.details,
        Details {
            name: "Equipo Ejemplo — Tito y Jonás".to_owned(),
            language_name: "Spanish (Latin America)".to_owned(),
            code: "es-419".to_owned(),
            door43_code: None,
            direction: Direction::Ltr,
            font: "Noto Sans (default)".to_owned(),
        }
    );
    assert_eq!(
        found.meta,
        BurritoMeta {
            abbreviation: "ejemplo_tj".to_owned(),
            copyright: BurritoCopyright::ShortStatements(vec![CopyrightStatement {
                statement: "CC BY-SA 4.0, Equipo Ejemplo".to_owned(),
                lang: None,
                mimetype: None,
            }]),
            license_files: vec![BurritoLicenseFile {
                path: "ingredients/LICENSE.md".to_owned(),
                text: String::from_utf8(license.to_vec()).unwrap(),
            }],
        }
    );
    assert_eq!(found.guess, None, "the Burrito's own versification is kept");
    assert_eq!(found.books, [BookId::Jonah, BookId::Titus]);
    assert_eq!(found.carried, ["ingredients/LICENSE.md"]);
    assert_eq!(listed(&t).await, before, "reading writes nothing");
    assert!(uploaded(dir.path(), &id), "the file stays for Create");

    let created = post(
        &t.app,
        &create(1, found.details.clone(), id.clone(), found.meta.clone()),
    )
    .await
    .unwrap();
    let folder = world.folder(&created.project);
    let on_disk = files(&world.fs, &folder);
    for path in [
        "ingredients/TIT.usfm",
        "ingredients/JON.usfm",
        "ingredients/vrs.json",
        "ingredients/LICENSE.md",
    ] {
        assert_eq!(on_disk[path], source[path], "{path} byte for byte");
    }
    for path in [
        "ingredients/checking/alignments/TIT.json",
        "ingredients/checking/translationWords/TIT.json",
        "ingredients/checking/translationNotes/TIT.json",
    ] {
        assert!(on_disk.contains_key(path), "{path} is kept");
    }
    let made = metadata_of(&on_disk);
    let given = metadata_of(&source);
    for path in KEPT {
        assert_eq!(at(&made, path), at(&given, path), "{path} as written (P9)");
    }
    assert_valid_burrito(&world.fs, &folder);
    assert!(
        !uploaded(dir.path(), &id),
        "the Burrito's upload is deleted"
    );
}

/// J9d: a changed field remakes its record from the fields, as for USFM files; every other
/// field stays as the Burrito wrote it.
#[tokio::test]
async fn a_changed_field_is_written_and_the_rest_as_the_burrito_has_it() {
    let (dir, t, world) = app().await;
    let source = sample();
    let id = upload(dir.path(), 1, &zip(&source));
    let found = read(&t, &id).await.unwrap();
    let chosen = Details {
        name: "Equipo Tito".to_owned(),
        direction: Direction::Rtl,
        ..found.details.clone()
    };
    let created = post(&t.app, &create(1, chosen, id, found.meta))
        .await
        .unwrap();
    assert_eq!(created.project.as_str(), "equipo_tito");
    let made = metadata_of(&files(&world.fs, &world.folder(&created.project)));
    let given = metadata_of(&source);
    assert_eq!(
        made["identification"]["name"],
        json!({ "en": "Equipo Tito" })
    );
    assert_eq!(made["languages"][0]["scriptDirection"], "rtl");
    for path in [
        "identification.description",
        "copyright",
        "meta.dateCreated",
    ] {
        assert_eq!(at(&made, path), at(&given, path), "{path} as written");
    }
}

/// J9d, P9, H23: a Create that changes no field keeps what the fields cannot show: the name in
/// another locale, a second language, the Door43 language. A changed language field remakes the
/// whole languages record from the fields; a changed code also drops the Burrito's Door43
/// language, as the form does not show it. A Door43 code alone changes only that setting.
#[tokio::test]
async fn what_the_fields_cannot_show_is_kept_until_its_field_changes() {
    let mut source = sample();
    let mut meta = metadata_of(&source);
    meta["languages"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "tag": "qu", "name": { "en": "Quechua" }, "scriptDirection": "ltr" }));
    source.insert(
        "metadata.json".to_owned(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
    let settings_path = "ingredients/checking/settings.json";
    let door43 = json!({ "code": "es-419", "name": "Español" });
    let mut settings: Value = serde_json::from_slice(&source[settings_path]).unwrap();
    settings["door43Language"] = door43.clone();
    rewrite(
        &mut source,
        settings_path,
        &serde_json::to_vec_pretty(&settings).unwrap(),
    );
    let given = metadata_of(&source);
    let field_built = |tag: &str, direction: &str, name: &str| json!([{ "name": { "en": name }, "scriptDirection": direction, "tag": tag }]);
    let picked = json!({ "code": "es-419", "name": "Spanish (Latin America)" });
    /// What is edited, the edit, then the languages and the Door43 language the project gets.
    type Case = (&'static str, fn(&mut Details), Value, Value);
    let cases: [Case; 5] = [
        (
            "nothing",
            |_| {},
            given["languages"].clone(),
            door43.clone(),
        ),
        (
            "the code",
            |d| d.code = "es".to_owned(),
            field_built("es", "ltr", "Spanish (Latin America)"),
            Value::Null,
        ),
        (
            "the direction",
            |d| d.direction = Direction::Rtl,
            field_built("es-419", "rtl", "Spanish (Latin America)"),
            door43.clone(),
        ),
        (
            "the language name",
            |d| d.language_name = "Español".to_owned(),
            field_built("es-419", "ltr", "Español"),
            door43.clone(),
        ),
        (
            "the Door43 code alone",
            |d| d.door43_code = Some("es-419".to_owned()),
            given["languages"].clone(),
            picked,
        ),
    ];
    for (n, (edit, change, languages, door43_language)) in (1u8..).zip(cases) {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), n, &zip(&source));
        let found = read(&t, &id).await.unwrap();
        let mut chosen = found.details;
        change(&mut chosen);
        let created = post(&t.app, &create(n, chosen, id, found.meta))
            .await
            .unwrap();
        let on_disk = files(&world.fs, &world.folder(&created.project));
        let made = metadata_of(&on_disk);
        let settings: Value = serde_json::from_slice(&on_disk[settings_path]).unwrap();
        assert_eq!(
            made["identification"]["name"], given["identification"]["name"],
            "{edit}: the name in every locale"
        );
        assert_eq!(made["languages"], languages, "{edit}: the languages");
        assert_eq!(
            settings["door43Language"], door43_language,
            "{edit}: the Door43 language"
        );
    }
}

/// J9d, tC4 #813 and #823: a Burrito with no `vrs.json` offers the versification its books
/// fit, imports with it, and the project can be saved and checkpointed afterwards.
#[tokio::test]
async fn a_burrito_with_no_versification_imports_and_saves_and_checkpoints() {
    let (dir, t, world) = app().await;
    let mut source = sample();
    set_file(&mut source, "ingredients/vrs.json", None);
    let id = upload(dir.path(), 1, &zip(&source));
    let found = read(&t, &id).await.unwrap();
    let guess = found
        .guess
        .clone()
        .expect("a guess when the Burrito has none");
    assert_eq!(guess.scheme, "eng");
    let created = post(&t.app, &create(1, found.details, id, found.meta))
        .await
        .unwrap();
    let handle = world.open(&created.project);
    let key = RecordKey::Setting(tc_journal::keys::SettingKey::parse("textFont").unwrap());
    handle
        .submit(tc_app::backend::StoreCommand::set_setting(
            handle.snapshot().mint(&key, None).unwrap(),
            Some(Json::Str("Charis SIL".to_owned())),
        ))
        .await
        .unwrap();
    let outcome = handle
        .checkpoint(tc_app::backend::CheckpointReason::Other("test".into()))
        .await;
    assert!(
        matches!(outcome, CheckpointOutcome::Committed),
        "{outcome:?}"
    );
    handle.clone().close().await.unwrap();
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
}

/// What a refused case must be refused as.
type Expected = fn(&CreateRefusal) -> bool;

/// J9d: what is not a Bible Burrito to start a project from is refused in words, before
/// anything is written: work for Receive, a tC4 project with a journal, another flavor, a
/// damaged file, a Burrito that is not valid, and a metadata value a Burrito cannot hold
/// (STORAGE §3.4 "build_metadata is total"). Create with such a file makes nothing either.
#[tokio::test]
async fn what_is_not_a_bible_burrito_is_refused_in_words_and_nothing_is_written() {
    let (dir, t, world) = app().await;
    let before = listed(&t).await;
    let mut exchange = sample();
    exchange.insert("ingredients/tc/project.json".to_owned(), b"{}".to_vec());
    let mut tc4 = sample();
    tc4.insert(
        "ingredients/checking/journal/0001.json".to_owned(),
        b"{}".to_vec(),
    );
    let mut obs = sample();
    let mut meta = metadata_of(&obs);
    meta["type"]["flavorType"] = json!({ "name": "gloss", "flavor": { "name": "textStories" } });
    obs.insert("metadata.json".to_owned(), meta.to_string().into_bytes());
    let mut not_valid = sample();
    not_valid.insert("ingredients/TIT.usfm".to_owned(), b"\\id TIT\n".to_vec());
    let mut trailing = sample();
    let mut meta = metadata_of(&trailing);
    meta["identification"]["name"]["en"] = json!("Equipo Ejemplo ");
    trailing.insert("metadata.json".to_owned(), meta.to_string().into_bytes());

    let cases: Vec<(Vec<u8>, Expected)> = vec![
        (zip(&exchange), |r| {
            matches!(r, CreateRefusal::BurritoForReceive)
        }),
        (zip(&tc4), |r| matches!(r, CreateRefusal::BurritoTc4)),
        (
            zip(&obs),
            |r| matches!(r, CreateRefusal::BurritoFlavor { flavor } if flavor == "gloss/textStories"),
        ),
        (
            b"PK\x03\x04 not a zip".to_vec(),
            |r| matches!(r, CreateRefusal::BurritoUnusable { reason } if reason.contains("damaged")),
        ),
        (
            zip(&not_valid),
            |r| matches!(r, CreateRefusal::BurritoUnusable { reason } if reason.contains("md5")),
        ),
        (
            zip(&trailing),
            |r| matches!(r, CreateRefusal::BurritoUnusable { reason } if reason.contains("/identification/name/en")),
        ),
    ];
    for (n, (bytes, expected)) in (1u8..).zip(cases) {
        let id = upload(dir.path(), n, &bytes);
        let refusal = refused(read(&t, &id).await.unwrap_err());
        assert!(expected(&refusal), "case {n}: {refusal:?}");
        let before_review = files(&world.fs, &world.folder(&world.bible));
        let error = post(
            &t.app,
            &ReviewBurritoBooks {
                project: world.bible.clone(),
                upload: id.clone(),
            },
        )
        .await
        .unwrap_err();
        assert_eq!(
            refused(error),
            refusal,
            "INV-BURRITO-BOOK-REVIEW: review uses the same reader and refusals"
        );
        assert_eq!(
            files(&world.fs, &world.folder(&world.bible)),
            before_review,
            "INV-BURRITO-BOOK-REVIEW: a refused file changes nothing"
        );
        let details = Details {
            name: format!("Refused {n}"),
            language_name: "Español".to_owned(),
            code: "es-419".to_owned(),
            door43_code: None,
            direction: Direction::Ltr,
            font: "Noto Sans (default)".to_owned(),
        };
        let error = post(
            &t.app,
            &create(n, details, id.clone(), BurritoMeta::default()),
        )
        .await
        .unwrap_err();
        assert!(expected(&refused(error)), "case {n}: Create refuses too");
        assert!(
            uploaded(dir.path(), &id),
            "case {n}: the file is given back"
        );
    }
    assert_eq!(listed(&t).await, before, "nothing was made");
    assert!(
        world
            .fs
            .files_under(&world.folder(&ProjectRef::parse("refused_1").unwrap()))
            .is_empty()
    );
}

/// #951 (P9, STORAGE §3.4): abbreviation, copyright (multiple statements, licenses, or public
/// domain) and carried license files are filled from the Burrito, stay verbatim until changed,
/// and write edited values as a valid Scripture Burrito.
#[tokio::test]
async fn abbreviation_copyright_and_license_file_stay_verbatim_until_edited() {
    // Case 1: multi-locale abbreviation, multi-statement copyright with lang/mimetype, and CRLF
    // license file — untouched keeps every detail verbatim; edited writes the changes.
    let mut multi = sample();
    let mut meta = metadata_of(&multi);
    meta["identification"]["abbreviation"] = json!({ "en": "ej", "es-419": "ej_es" });
    meta["copyright"] = json!({
        "shortStatements": [
            { "statement": "© 2026 Equipo", "lang": "es-419", "mimetype": "text/plain" },
            { "statement": "CC BY-SA 4.0" }
        ]
    });
    multi.insert(
        "metadata.json".to_owned(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
    let crlf_license = b"# License\r\n\r\nCC BY-SA 4.0\r\n";
    set_file(&mut multi, "ingredients/LICENSE.md", Some(crlf_license));

    // Untouched
    {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 1, &zip(&multi));
        let found = read(&t, &id).await.unwrap();
        assert_eq!(found.meta.abbreviation, "ej");
        assert_eq!(
            found.meta.copyright,
            BurritoCopyright::ShortStatements(vec![
                CopyrightStatement {
                    statement: "© 2026 Equipo".to_owned(),
                    lang: Some("es-419".to_owned()),
                    mimetype: Some("text/plain".to_owned()),
                },
                CopyrightStatement {
                    statement: "CC BY-SA 4.0".to_owned(),
                    lang: None,
                    mimetype: None,
                },
            ])
        );
        assert_eq!(
            found.meta.license_files,
            vec![BurritoLicenseFile {
                path: "ingredients/LICENSE.md".to_owned(),
                text: "# License\r\n\r\nCC BY-SA 4.0\r\n".to_owned(),
            }]
        );
        let created = post(&t.app, &create(1, found.details, id, found.meta))
            .await
            .unwrap();
        let folder = world.folder(&created.project);
        let on_disk = files(&world.fs, &folder);
        let made = metadata_of(&on_disk);
        assert_eq!(
            made["identification"]["abbreviation"],
            json!({ "en": "ej", "es-419": "ej_es" })
        );
        assert_eq!(made["copyright"], meta["copyright"]);
        assert_eq!(
            on_disk["ingredients/LICENSE.md"], crlf_license,
            "unchanged license file keeps CRLF bytes verbatim"
        );
        assert_valid_burrito(&world.fs, &folder);
    }

    // Edited: abbreviation, 2nd statement + 3rd added, license file edited; folder slug unchanged
    {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 2, &zip(&multi));
        let found = read(&t, &id).await.unwrap();
        let mut details = found.details;
        details.name = "Edited Project".to_owned();
        let mut edited_meta = found.meta;
        edited_meta.abbreviation = "NEW".to_owned();
        if let BurritoCopyright::ShortStatements(ref mut stmts) = edited_meta.copyright {
            stmts[1].statement = "CC BY 4.0".to_owned();
            stmts.push(CopyrightStatement {
                statement: "All rights reserved".to_owned(),
                lang: None,
                mimetype: None,
            });
        }
        edited_meta.license_files[0].text = "# Updated License\n".to_owned();

        let created = post(&t.app, &create(2, details, id, edited_meta))
            .await
            .unwrap();
        assert_eq!(created.project.as_str(), "edited_project");
        let folder = world.folder(&created.project);
        let on_disk = files(&world.fs, &folder);
        let made = metadata_of(&on_disk);
        assert_eq!(
            made["identification"]["abbreviation"],
            json!({ "en": "NEW" })
        );
        assert_eq!(
            made["copyright"],
            json!({
                "shortStatements": [
                    { "statement": "© 2026 Equipo", "lang": "es-419", "mimetype": "text/plain" },
                    { "statement": "CC BY 4.0" },
                    { "statement": "All rights reserved" }
                ]
            })
        );
        assert_eq!(
            on_disk["ingredients/LICENSE.md"], b"# Updated License\n",
            "edited license file replaces bytes"
        );
        assert_valid_burrito(&world.fs, &folder);
    }

    // Case 2: Burrito with NO abbreviation keeps it omitted when untouched; clearing an existing
    // abbreviation omits it too; switching copyright to PublicDomain writes publicDomain: true.
    {
        let mut no_abbr = sample();
        let mut meta = metadata_of(&no_abbr);
        meta["identification"]
            .as_object_mut()
            .unwrap()
            .remove("abbreviation");
        no_abbr.insert(
            "metadata.json".to_owned(),
            serde_json::to_vec_pretty(&meta).unwrap(),
        );
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 3, &zip(&no_abbr));
        let found = read(&t, &id).await.unwrap();
        assert_eq!(found.meta.abbreviation, "");
        let created = post(&t.app, &create(3, found.details, id, found.meta))
            .await
            .unwrap();
        let folder = world.folder(&created.project);
        let made = metadata_of(&files(&world.fs, &folder));
        assert!(
            made["identification"].get("abbreviation").is_none(),
            "absent abbreviation stays omitted (P9): {made}"
        );
        assert_valid_burrito(&world.fs, &folder);
    }
    {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 4, &zip(&multi));
        let found = read(&t, &id).await.unwrap();
        let mut edited_meta = found.meta;
        edited_meta.abbreviation = "   ".to_owned();
        edited_meta.copyright = BurritoCopyright::PublicDomain;
        let created = post(&t.app, &create(4, found.details, id, edited_meta))
            .await
            .unwrap();
        let folder = world.folder(&created.project);
        let made = metadata_of(&files(&world.fs, &folder));
        assert!(
            made["identification"].get("abbreviation").is_none(),
            "cleared abbreviation is omitted: {made}"
        );
        assert_eq!(made["copyright"], json!({ "publicDomain": true }));
        assert_valid_burrito(&world.fs, &folder);
    }

    // Case 3: copyright.licenses (URL + ingredient), untouched vs edited.
    let mut with_licenses = sample();
    let mut meta = metadata_of(&with_licenses);
    meta["copyright"] = json!({
        "licenses": [
            { "url": "https://creativecommons.org/licenses/by-sa/4.0/" },
            { "ingredient": "ingredients/LICENSE.md" }
        ]
    });
    with_licenses.insert(
        "metadata.json".to_owned(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
    set_file(
        &mut with_licenses,
        "ingredients/LICENSE.md",
        Some(b"Local license\n"),
    );
    {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 5, &zip(&with_licenses));
        let found = read(&t, &id).await.unwrap();
        assert_eq!(
            found.meta.copyright,
            BurritoCopyright::Licenses(vec![
                CopyrightLicense::Url("https://creativecommons.org/licenses/by-sa/4.0/".to_owned()),
                CopyrightLicense::Ingredient("ingredients/LICENSE.md".to_owned()),
            ])
        );
        let created = post(&t.app, &create(5, found.details, id, found.meta))
            .await
            .unwrap();
        let folder = world.folder(&created.project);
        let made = metadata_of(&files(&world.fs, &folder));
        assert_eq!(made["copyright"], meta["copyright"]);
        assert_valid_burrito(&world.fs, &folder);
    }
    {
        let (dir, t, world) = app().await;
        let id = upload(dir.path(), 6, &zip(&with_licenses));
        let found = read(&t, &id).await.unwrap();
        let mut edited_meta = found.meta;
        edited_meta.copyright = BurritoCopyright::Licenses(vec![
            CopyrightLicense::Url("https://creativecommons.org/licenses/by/4.0/".to_owned()),
            CopyrightLicense::Ingredient("ingredients/LICENSE.md".to_owned()),
        ]);
        let created = post(&t.app, &create(6, found.details, id, edited_meta))
            .await
            .unwrap();
        let folder = world.folder(&created.project);
        let made = metadata_of(&files(&world.fs, &folder));
        assert_eq!(
            made["copyright"],
            json!({ "licenses": [
                { "url": "https://creativecommons.org/licenses/by/4.0/" },
                { "ingredient": "ingredients/LICENSE.md" }
            ] })
        );
        assert_valid_burrito(&world.fs, &folder);
    }
}

/// #951 (STORAGE §3.4 "build_metadata is total"): invalid abbreviation, copyright or license edits
/// are refused with `MetadataNotHeld` (not `CodeNotHeld`), write nothing, and give the upload back.
/// An invalid language code still returns `CodeNotHeld`.
#[tokio::test]
async fn invalid_burrito_abbreviation_or_copyright_is_refused_and_nothing_is_written() {
    let (dir, t, world) = app().await;
    let mut source = sample();
    set_file(&mut source, "ingredients/LICENSE.md", Some(b"License\n"));
    let before = listed(&t).await;
    let bytes = zip(&source);

    type MutateMeta = Box<dyn FnOnce(&mut BurritoMeta)>;
    let mut bad_cases: Vec<(&str, MutateMeta)> = vec![
        (
            "statement over 500 chars",
            Box::new(|m| {
                m.copyright = BurritoCopyright::ShortStatements(vec![CopyrightStatement {
                    statement: "a".repeat(501),
                    lang: None,
                    mimetype: None,
                }]);
            }),
        ),
        (
            "empty statements",
            Box::new(|m| m.copyright = BurritoCopyright::ShortStatements(Vec::new())),
        ),
        (
            "blank statement",
            Box::new(|m| {
                m.copyright = BurritoCopyright::ShortStatements(vec![CopyrightStatement {
                    statement: "   ".to_owned(),
                    lang: None,
                    mimetype: None,
                }]);
            }),
        ),
        (
            "bad license URL",
            Box::new(|m| {
                m.copyright =
                    BurritoCopyright::Licenses(vec![CopyrightLicense::Url("not a url".to_owned())]);
            }),
        ),
        (
            "bad license ingredient path",
            Box::new(|m| {
                m.copyright = BurritoCopyright::Licenses(vec![CopyrightLicense::Ingredient(
                    "../outside.md".to_owned(),
                )]);
            }),
        ),
        (
            "license ingredient the Burrito does not carry",
            Box::new(|m| {
                m.copyright = BurritoCopyright::Licenses(vec![CopyrightLicense::Ingredient(
                    "ingredients/missing.md".to_owned(),
                )]);
            }),
        ),
        (
            "newline in abbreviation",
            Box::new(|m| m.abbreviation = "ab\nc".to_owned()),
        ),
    ];

    for (n, (label, mutate)) in (1u8..).zip(bad_cases.drain(..)) {
        let id = upload(dir.path(), n, &bytes);
        let found = read(&t, &id).await.unwrap();
        let mut details = found.details;
        details.name = format!("Bad Meta {n}");
        let mut meta = found.meta;
        mutate(&mut meta);
        let err = post(&t.app, &create(n, details, id.clone(), meta))
            .await
            .unwrap_err();
        assert!(
            matches!(refused(err), CreateRefusal::MetadataNotHeld { .. }),
            "{label}: expected MetadataNotHeld"
        );
        assert!(uploaded(dir.path(), &id), "{label}: upload kept");
    }

    // Unknown license file path -> BadRequest
    {
        let id = upload(dir.path(), 20, &bytes);
        let found = read(&t, &id).await.unwrap();
        let mut meta = found.meta;
        meta.license_files.push(BurritoLicenseFile {
            path: "ingredients/OTHER.md".to_owned(),
            text: "x".to_owned(),
        });
        let err = post(&t.app, &create(20, found.details, id.clone(), meta))
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                ApiError::BadRequest { ref field, .. } if field == "burrito.meta.licenseFiles"
            ),
            "unknown license file: {err:?}"
        );
        assert!(uploaded(dir.path(), &id));
    }

    // Invalid language code still returns CodeNotHeld
    {
        let id = upload(dir.path(), 21, &bytes);
        let found = read(&t, &id).await.unwrap();
        let mut details = found.details;
        details.name = "Bad Code".to_owned();
        details.code = "invalid-longsubtag".to_owned();
        let err = post(&t.app, &create(21, details, id.clone(), found.meta))
            .await
            .unwrap_err();
        assert!(
            matches!(refused(err), CreateRefusal::CodeNotHeld { .. }),
            "expected CodeNotHeld"
        );
        assert!(uploaded(dir.path(), &id));
    }

    assert_eq!(listed(&t).await, before, "nothing was written");
    assert!(
        world
            .fs
            .files_under(&world.folder(&ProjectRef::parse("bad_meta_1").unwrap()))
            .is_empty()
    );
}
