//! Create a project, add books and save settings (unit C6) through `App::request`, on tc-store
//! over its in-memory fault-injecting file system: J1 and J20's server side, `home/languages`'
//! codes through create, the settings contract and Save from a Home card.

use std::path::Path;
use std::sync::Arc;

use tc_api::ApiError;
use tc_api::Refusal;
use tc_api::create::{
    AddBlankBooks, AddUsfmBooks, Bible, BooksAdded, Details, GuessUsfm, Obs, ReviewUsfm, UsfmFile,
    UsfmOutcome, UsfmProblem, UsfmVerdict,
};
use tc_api::home::{List, ProjectKind};
use tc_api::ids::{ProjectRef, UploadId};
use tc_api::refusal::{CreateRefusal, SettingsRefusal};
use tc_api::settings::{Save, SettingsView, ShownValues, ViewFromHome};
use tc_api::shown::{Direction, Known};
use tc_app::StoreChoice;
use tc_app::backend::{ProjectHandle, StoreCommand};
use tc_core::BookId;
use tc_journal::{Json, Record, RecordKey};

use super::common::{Parts, TestApp, post, rid};
use crate::counting_store::{CountingStore, SharedStore};
use crate::store_world::{StoreWorld, assert_valid_burrito, files, store_world};

const FONT: &str = "Scheherazade New — Arabic script";

fn kanuri() -> Details {
    Details {
        name: "Kanuri Bible".to_owned(),
        language_name: "Kanuri".to_owned(),
        code: "kr".to_owned(),
        door43_code: None,
        direction: Direction::Rtl,
        font: FONT.to_owned(),
    }
}

fn bible(request: u8, details: Details) -> Bible {
    Bible {
        request: rid(request),
        details,
        versification: "eng".to_owned(),
        files: Vec::new(),
        burrito: None,
        gateway: None,
    }
}

/// An app over a store world's tc-store, with the store counting its opens.
async fn app() -> (
    tempfile::TempDir,
    TestApp,
    StoreWorld,
    Arc<CountingStore<SharedStore>>,
) {
    let world = store_world();
    let store = Arc::new(CountingStore::new(SharedStore(world.store())));
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data/uploads")).unwrap();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(store.clone());
    })
    .await;
    (dir, t, world, store)
}

fn project_files(
    world: &StoreWorld,
    project: &ProjectRef,
) -> std::collections::BTreeMap<String, Vec<u8>> {
    files(&world.fs, &world.folder(project))
}

fn metadata(world: &StoreWorld, project: &ProjectRef) -> serde_json::Value {
    let files = project_files(world, project);
    serde_json::from_slice(files.get("metadata.json").expect("metadata.json")).unwrap()
}

fn refusal(error: ApiError) -> Refusal {
    match error {
        ApiError::Refused(refusal) => refusal,
        other => panic!("{other:?}"),
    }
}

/// Puts a file where the server's upload route would have stored it.
fn upload(dir: &Path, n: u8, name: &str, bytes: &[u8]) -> UsfmFile {
    let id = UploadId::parse(&format!("{n:032x}")).unwrap();
    std::fs::write(dir.join("app-data/uploads").join(id.as_str()), bytes).unwrap();
    UsfmFile {
        upload: id,
        name: name.to_owned(),
    }
}

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/tc4/test-fixtures")
            .join(rel),
    )
    .unwrap()
}

fn aligned_titus() -> Vec<u8> {
    fixture("en_ult/TIT.usfm")
}

/// J1: New Bible's Create makes a project that is listed, keeps its language, direction, font
/// and Door43 code, and becomes a valid Scripture Burrito with its first book.
#[tokio::test]
async fn new_bible_is_created_whole_and_a_blank_book_makes_it_a_valid_burrito() {
    let (_dir, t, world, _store) = app().await;
    let details = Details {
        code: "acm-x-lebarabi-c".to_owned(),
        door43_code: Some("acm-x-lebarabic".to_owned()),
        ..kanuri()
    };
    let created = post(&t.app, &bible(1, details)).await.unwrap();
    assert_eq!(created.project.as_str(), "kanuri_bible");

    let home = post(&t.app, &List {}).await.unwrap();
    assert!(
        home.cards
            .iter()
            .any(|card| card.project == created.project)
    );
    // The settings dialog reads what the person chose, from the project's history, though no
    // derived file exists before the first book.
    let view = post(
        &t.app,
        &ViewFromHome {
            project: created.project.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(view.language_name, "Kanuri");
    assert_eq!(view.direction, Direction::Rtl);
    assert_eq!(view.font.as_deref(), Some(FONT));
    assert_eq!(
        view.gateway.current.as_ref().unwrap().gateway.language,
        "en"
    );

    let added = post(
        &t.app,
        &AddBlankBooks {
            request: rid(2),
            project: created.project.clone(),
            books: vec![BookId::Titus, BookId::Titus],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        added,
        BooksAdded {
            added: vec![BookId::Titus]
        }
    );

    assert_valid_burrito(&world.fs, &world.folder(&created.project));
    // Adding a book leaves the pins the project was created with as they were (tC4 #766).
    let pins =
        project_files(&world, &created.project)["ingredients/checking/resources.json"].clone();
    post(
        &t.app,
        &AddBlankBooks {
            request: rid(22),
            project: created.project.clone(),
            books: vec![BookId::Jude],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        project_files(&world, &created.project)["ingredients/checking/resources.json"],
        pins
    );
    let meta = metadata(&world, &created.project);
    assert_eq!(meta["languages"][0]["tag"], "acm-x-lebarabi-c");
    assert_eq!(meta["languages"][0]["scriptDirection"], "rtl");
    assert_eq!(meta["languages"][0]["name"]["en"], "Kanuri");
    assert_eq!(meta["identification"]["name"]["en"], "Kanuri Bible");
    let titus =
        String::from_utf8(project_files(&world, &created.project)["ingredients/TIT.usfm"].clone())
            .unwrap();
    // Titus has three chapters of 16, 15 and 15 verses; every verse is a stub.
    assert_eq!(titus.matches("\\c ").count(), 3, "{titus}");
    assert_eq!(titus.matches("___").count(), 46, "{titus}");
    // The settings file keeps the Door43 code beside the project's own (Q35).
    let settings: serde_json::Value = serde_json::from_slice(
        &project_files(&world, &created.project)["ingredients/checking/settings.json"],
    )
    .unwrap();
    assert_eq!(settings["door43Language"]["code"], "acm-x-lebarabic");
    assert_eq!(settings["textDirection"], "rtl");
    // The card lists the book after the add.
    let home = post(&t.app, &List {}).await.unwrap();
    let card = home
        .cards
        .iter()
        .find(|c| c.project == created.project)
        .unwrap();
    match &card.books {
        Known::Known(books) => assert_eq!(books.len(), 2),
        other => panic!("{other:?}"),
    }
}

/// A-27: the Create button sends one request for a press; a retry after a lost reply gets the
/// first reply and makes nothing twice.
#[tokio::test]
async fn a_create_sent_twice_with_one_request_id_makes_one_project() {
    let (_dir, t, world, _store) = app().await;
    let first = post(&t.app, &bible(7, kanuri())).await.unwrap();
    let again = post(&t.app, &bible(7, kanuri())).await.unwrap();
    assert_eq!(first, again);
    let names: Vec<_> = t
        .app
        .sessions()
        .store()
        .list()
        .unwrap()
        .projects
        .into_iter()
        .filter(|p| p.folder.as_str().starts_with("kanuri"))
        .collect();
    assert_eq!(names.len(), 1);
    assert!(
        world
            .fs
            .peek(
                &world
                    .folder(&first.project)
                    .join("ingredients/tc/project.json")
            )
            .is_some()
    );
}

/// tC4 `wizard.nameInUse`, `nameRequired`, `codeRequired`, `abbrRequired`; and #582: a language
/// no project can hold is refused before any folder exists.
#[tokio::test]
async fn create_refuses_what_the_form_and_the_burrito_refuse_and_writes_nothing() {
    let (_dir, t, world, _store) = app().await;
    let before = files(&world.fs, Path::new("/projects")).len();
    let ask = |details| bible(9, details);
    let refused = |details| {
        let t = &t;
        async move {
            // A new request id each time: this is a new press, not a retry.
            static NEXT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            refusal(
                post(
                    &t.app,
                    &Bible {
                        request: rid(id),
                        ..ask(details)
                    },
                )
                .await
                .unwrap_err(),
            )
        }
    };
    assert_eq!(
        refused(Details {
            name: " ".into(),
            ..kanuri()
        })
        .await,
        Refusal::Create(CreateRefusal::NameRequired)
    );
    assert_eq!(
        refused(Details {
            code: String::new(),
            ..kanuri()
        })
        .await,
        Refusal::Create(CreateRefusal::CodeRequired)
    );
    assert_eq!(
        refused(Details {
            name: "Библия".into(),
            code: "кр".into(),
            ..kanuri()
        })
        .await,
        Refusal::Create(CreateRefusal::AbbrRequired)
    );
    match refused(Details {
        code: "acm-x-lebarabic".into(),
        ..kanuri()
    })
    .await
    {
        Refusal::Create(CreateRefusal::CodeNotHeld { code, .. }) => {
            assert_eq!(code, "acm-x-lebarabic");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(files(&world.fs, Path::new("/projects")).len(), before);
    // A name that makes the folder of an existing project.
    assert_eq!(
        refused(Details {
            name: "Sample Burrito".into(),
            ..kanuri()
        })
        .await,
        Refusal::Create(CreateRefusal::NameInUse {
            abbr: "sample_burrito".into()
        })
    );
    assert_eq!(files(&world.fs, Path::new("/projects")).len(), before);
}

/// tC4 #386: regional and private-use tags are kept as the person chose them.
#[tokio::test]
async fn create_keeps_regional_language_tags() {
    let (_dir, t, world, _store) = app().await;
    for (n, tag) in ["es-419", "pt-BR", "x-ug"].into_iter().enumerate() {
        let details = Details {
            name: format!("Tagged {n}"),
            code: tag.to_owned(),
            ..kanuri()
        };
        let created = post(&t.app, &bible(20 + n as u8, details)).await.unwrap();
        post(
            &t.app,
            &AddBlankBooks {
                request: rid(30 + n as u8),
                project: created.project.clone(),
                books: vec![BookId::Philemon],
            },
        )
        .await
        .unwrap();
        assert_eq!(
            metadata(&world, &created.project)["languages"][0]["tag"],
            tag
        );
    }
}

/// The language's name is the one the person typed; with none typed, the shipped Door43 list's
/// name for the code, else the code (tC4's platform named a code from its own table, #386).
#[tokio::test]
async fn a_language_with_no_name_typed_is_named_by_the_shipped_list_else_its_code() {
    let (_dir, t, world, _store) = app().await;
    for (n, (code, name)) in [("es-419", None), ("x-abc", Some("x-abc"))]
        .into_iter()
        .enumerate()
    {
        let details = Details {
            name: format!("Unnamed {n}"),
            language_name: String::new(),
            code: code.to_owned(),
            ..kanuri()
        };
        let created = post(&t.app, &bible(40 + n as u8, details)).await.unwrap();
        post(
            &t.app,
            &AddBlankBooks {
                request: rid(50 + n as u8),
                project: created.project.clone(),
                books: vec![BookId::Philemon],
            },
        )
        .await
        .unwrap();
        let language = &metadata(&world, &created.project)["languages"][0];
        match name {
            Some(name) => assert_eq!(language["name"]["en"], name),
            None => {
                let listed = language["name"]["en"].as_str().unwrap();
                assert!(!listed.is_empty() && listed != code, "{listed}");
            }
        }
    }
}

/// J20: New Open Bible Stories makes a project of fifty stories that is a valid Burrito.
#[tokio::test]
async fn new_obs_makes_fifty_stories() {
    let (_dir, t, world, _store) = app().await;
    let created = post(
        &t.app,
        &Obs {
            request: rid(3),
            details: Details {
                name: "Kanuri Stories".into(),
                ..kanuri()
            },
            files: Vec::new(),
            gateway: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(created.project.as_str(), "kanuri_stories");
    let files = project_files(&world, &created.project);
    let stories = files
        .keys()
        .filter(|p| p.starts_with("ingredients/content/") && p.ends_with(".md"))
        .count();
    assert_eq!(stories, 50, "{:?}", files.keys().collect::<Vec<_>>());
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
    let home = post(&t.app, &List {}).await.unwrap();
    let card = home
        .cards
        .iter()
        .find(|c| c.project == created.project)
        .unwrap();
    assert_eq!(card.kind, ProjectKind::Stories);
}

/// J9c: New Bible from USFM files. The files' verse counts give the versification, a tie
/// saying so (H13); a damaged file or two files of one book create nothing and keep the files
/// for another try; then Create makes the project and every book in one write: a plain book's
/// text byte for byte, an aligned book's alignments split out, the installed pins, a valid
/// Scripture Burrito, and no upload left.
#[tokio::test]
async fn a_bible_from_usfm_files_is_created_with_its_books_in_one_write() {
    let (dir, t, world, _store) = app().await;
    let jonah_bytes = fixture("usfm-corpus/sample-JON-span.usfm");
    let titus = upload(dir.path(), 1, "57-TIT.usfm", &aligned_titus());
    let jonah = upload(dir.path(), 2, "JON.usfm", &jonah_bytes);
    let twin = upload(dir.path(), 3, "TIT-copy.usfm", &aligned_titus());
    let damaged = upload(
        dir.path(),
        4,
        "bad.usfm",
        b"\\id GEN\n\\c 1\n\\v 1 In\n\\c 1\n\\v 2 again\n",
    );

    let guess = |files: Vec<UsfmFile>| {
        let app = &t.app;
        async move { post(app, &GuessUsfm { files }).await }
    };
    let titus_alone = guess(vec![titus.clone()]).await.unwrap();
    assert_eq!(titus_alone.scheme, "eng");
    assert_eq!(titus_alone.fit, tc_api::import::SchemeFit::Undecided);
    assert_eq!(
        guess(vec![titus.clone(), jonah.clone()])
            .await
            .unwrap()
            .scheme,
        "eng"
    );

    let listed = || async {
        post(&t.app, &List {})
            .await
            .unwrap()
            .cards
            .into_iter()
            .map(|card| card.project)
            .collect::<Vec<_>>()
    };
    let before = listed().await;
    let with = |n: u8, files: Vec<UsfmFile>| Bible {
        files,
        ..bible(n, kanuri())
    };
    for (n, files) in [
        (10, vec![titus.clone(), twin.clone()]),
        (11, vec![titus.clone(), damaged.clone()]),
    ] {
        let refused = post(&t.app, &with(n, files)).await.unwrap_err();
        assert!(
            matches!(&refused, ApiError::BadRequest { field, .. } if field == "files"),
            "{refused:?}"
        );
    }
    assert_eq!(listed().await, before, "a refused create makes no project");

    let created = post(&t.app, &with(12, vec![titus.clone(), jonah.clone()]))
        .await
        .unwrap();
    let on_disk = project_files(&world, &created.project);
    assert_eq!(on_disk["ingredients/JON.usfm"], jonah_bytes);
    let titus_text = String::from_utf8(on_disk["ingredients/TIT.usfm"].clone()).unwrap();
    assert!(titus_text.contains("\\c 3") && !titus_text.contains("\\zaln"));
    assert!(on_disk.contains_key("ingredients/checking/alignments/TIT.json"));
    assert!(on_disk.contains_key("ingredients/checking/resources.json"));
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
    for file in [&titus, &jonah] {
        let path = dir
            .path()
            .join("app-data/uploads")
            .join(file.upload.as_str());
        assert!(!path.exists(), "the created project's uploads are deleted");
    }
}

/// Add books from USFM files (tC4 #484, #767, #553): each file a book in one batch, the
/// alignments split out, the others refused in their own rows, the uploads deleted.
#[tokio::test]
async fn usfm_files_add_whole_books_and_refuse_the_rest_in_their_rows() {
    let (dir, t, world, _store) = app().await;
    let project = post(&t.app, &bible(4, kanuri())).await.unwrap().project;
    let good = upload(dir.path(), 1, "57-TIT.usfm", &aligned_titus());
    let twin = upload(dir.path(), 2, "TIT-copy.usfm", &aligned_titus());
    let no_id = upload(dir.path(), 3, "notes.txt", b"just some notes\n");
    let not_text = upload(dir.path(), 4, "binary.usfm", &[0xff, 0xfe, 0x00]);
    let damaged = upload(
        dir.path(),
        5,
        "bad.usfm",
        b"\\id GEN\n\\c 1\n\\v 1 In\n\\c 1\n\\v 2 again\n",
    );
    assert_eq!(
        post(&t.app, &ReviewUsfm { file: good.clone() })
            .await
            .unwrap(),
        UsfmVerdict::Book {
            book: BookId::Titus
        }
    );
    assert!(matches!(
        post(
            &t.app,
            &ReviewUsfm {
                file: damaged.clone()
            }
        )
        .await
        .unwrap(),
        UsfmVerdict::Refused(UsfmProblem::Damaged { .. })
    ));
    let added = post(
        &t.app,
        &AddUsfmBooks {
            request: rid(5),
            project: project.clone(),
            files: vec![
                good.clone(),
                twin.clone(),
                no_id.clone(),
                not_text.clone(),
                damaged.clone(),
            ],
        },
    )
    .await
    .unwrap();
    let outcomes: Vec<_> = added.rows.iter().map(|r| r.outcome.clone()).collect();
    assert_eq!(
        outcomes[0],
        UsfmOutcome::Added {
            book: BookId::Titus
        }
    );
    assert_eq!(
        outcomes[1],
        UsfmOutcome::Refused(UsfmProblem::TwoFiles {
            book: BookId::Titus,
            first: "57-TIT.usfm".into()
        })
    );
    assert_eq!(outcomes[2], UsfmOutcome::Refused(UsfmProblem::NoId));
    assert_eq!(outcomes[3], UsfmOutcome::Refused(UsfmProblem::NotText));
    assert!(matches!(
        outcomes[4],
        UsfmOutcome::Refused(UsfmProblem::Damaged { .. })
    ));
    // The book is in, aligned, valid, and no upload is left.
    assert_valid_burrito(&world.fs, &world.folder(&project));
    let usfm =
        String::from_utf8(project_files(&world, &project)["ingredients/TIT.usfm"].clone()).unwrap();
    assert!(usfm.contains("\\c 3"), "the book has its chapters");
    let alignments = project_files(&world, &project)
        .keys()
        .filter(|p| p.contains("alignment"))
        .count();
    assert!(alignments > 0, "an alignment sidecar is written");
    for file in [&good, &twin, &no_id, &not_text, &damaged] {
        assert!(
            !dir.path()
                .join("app-data/uploads")
                .join(file.upload.as_str())
                .exists()
        );
    }
    // The same book again is refused as present, and nothing changes.
    let again = upload(dir.path(), 6, "again.usfm", &aligned_titus());
    let added = post(
        &t.app,
        &AddUsfmBooks {
            request: rid(6),
            project: project.clone(),
            files: vec![again],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        added.rows[0].outcome,
        UsfmOutcome::Refused(UsfmProblem::Exists {
            book: BookId::Titus
        })
    );
}

fn setting(project_handle: &dyn ProjectHandle, key: &str, text: &str) -> StoreCommand {
    let key = RecordKey::Setting(tc_journal::keys::SettingKey::parse(key).unwrap());
    StoreCommand::set_setting(
        project_handle.snapshot().mint(&key, None).unwrap(),
        Some(Json::Str(text.to_owned())),
    )
}

async fn settings_view(t: &TestApp, project: &ProjectRef) -> SettingsView {
    post(
        &t.app,
        &ViewFromHome {
            project: project.clone(),
        },
    )
    .await
    .unwrap()
}

fn save(
    request: u8,
    project: &ProjectRef,
    view: &SettingsView,
    direction: Direction,
    font: &str,
) -> Save {
    Save {
        request: rid(request),
        project: project.clone(),
        shown: ShownValues {
            direction: view.direction,
            font: view.font.clone(),
        },
        direction,
        font: font.to_owned(),
    }
}

/// The settings contract: what the dialog shows is what Save compares and what it writes. Only
/// the settings that changed are written, and Home reads the new values from the derived file.
#[tokio::test]
async fn settings_save_writes_the_changes_and_the_dialog_reads_them_back() {
    let (_dir, t, world, _store) = app().await;
    let project = world.bible.clone();
    let view = settings_view(&t, &project).await;
    assert_eq!((view.direction, view.font.clone()), (Direction::Ltr, None));
    post(&t.app, &save(1, &project, &view, Direction::Rtl, FONT))
        .await
        .unwrap();
    let view = settings_view(&t, &project).await;
    assert_eq!(
        (view.direction, view.font.as_deref()),
        (Direction::Rtl, Some(FONT))
    );
    // Only the font changes: the direction is not written again.
    let before = project_files(&world, &project)["ingredients/checking/settings.json"].clone();
    post(
        &t.app,
        &save(2, &project, &view, Direction::Rtl, "Charis SIL"),
    )
    .await
    .unwrap();
    let view = settings_view(&t, &project).await;
    assert_eq!(view.font.as_deref(), Some("Charis SIL"));
    assert_ne!(
        project_files(&world, &project)["ingredients/checking/settings.json"],
        before
    );
    // Saving what is shown changes nothing.
    let same = project_files(&world, &project)["ingredients/checking/settings.json"].clone();
    post(
        &t.app,
        &save(3, &project, &view, Direction::Rtl, "Charis SIL"),
    )
    .await
    .unwrap();
    assert_eq!(
        project_files(&world, &project)["ingredients/checking/settings.json"],
        same
    );
    // A font the project never set and the dialog's first font write nothing either.
    let other = world.other.clone();
    let view = settings_view(&t, &other).await;
    post(
        &t.app,
        &save(
            4,
            &other,
            &view,
            Direction::Ltr,
            tc_api::settings::DEFAULT_FONT,
        ),
    )
    .await
    .unwrap();
    assert!(
        !project_files(&world, &other).contains_key("ingredients/checking/settings.json")
            || !String::from_utf8_lossy(
                &project_files(&world, &other)["ingredients/checking/settings.json"]
            )
            .contains("textFont")
    );
}

/// AD14: a save mints tokens only for the values the dialog showed. When the project holds
/// others (a teammate's work arrived since), nothing is saved and the dialog is told to look
/// again.
#[tokio::test]
async fn settings_from_home_mints_only_for_shown_values() {
    let (_dir, t, world, _store) = app().await;
    let project = world.bible.clone();
    let view = settings_view(&t, &project).await;
    // A change lands after the dialog read: the direction becomes rtl, in the metadata field
    // every reader reads first (`tc_app::direction`), as a teammate's Settings would write it.
    {
        let handle = world.open(&project);
        let languages = RecordKey::ProjectMeta(tc_journal::keys::MetaField::Languages);
        let Some(Record::ProjectMeta {
            value: Some(Json::Arr(mut value)),
            ..
        }) = handle.snapshot().fold().projected(&languages)
        else {
            panic!("the sample names its language")
        };
        let Some(Json::Obj(first)) = value.first_mut() else {
            panic!("{value:?}")
        };
        first.insert("scriptDirection".to_owned(), Json::Str("rtl".to_owned()));
        let token = handle.snapshot().mint(&languages, None).unwrap();
        handle
            .submit(StoreCommand::set_meta(token, Some(Json::Arr(value))))
            .await
            .unwrap();
        handle.clone().close().await.unwrap();
    }
    let error = post(&t.app, &save(1, &project, &view, Direction::Ltr, FONT))
        .await
        .unwrap_err();
    assert_eq!(refusal(error), Refusal::Settings(SettingsRefusal::Changed));
    // Nothing of the save was written: the font is still not set, the direction still rtl.
    let view = settings_view(&t, &project).await;
    assert_eq!((view.direction, view.font.clone()), (Direction::Rtl, None));
    // With the values the project holds, the same save goes through.
    post(&t.app, &save(2, &project, &view, Direction::Ltr, FONT))
        .await
        .unwrap();
    let view = settings_view(&t, &project).await;
    assert_eq!(
        (view.direction, view.font.as_deref()),
        (Direction::Ltr, Some(FONT))
    );
}

/// AD38: a card clicked while a settings save opens the project shares the save's session: the
/// store opens the folder once, and the save lands in the session the screen has.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn card_click_during_settings_save_shares_the_session() {
    let (_dir, t, world, store) = app().await;
    let project = world.bible.clone();
    let view = settings_view(&t, &project).await;
    store.hold_open(&project);
    let saving = {
        let app = t.app.clone();
        let (project, request) = (
            project.clone(),
            save(1, &project, &view, Direction::Rtl, FONT),
        );
        tokio::spawn(async move { post(&app, &request).await.map(|()| project) })
    };
    super::common::until("the save's open reaches the store", || {
        store.opens(&project) == 1
    })
    .await;
    let mut click = {
        let sessions = t.app.sessions().clone();
        let project = project.clone();
        Box::pin(async move {
            sessions
                .open_screen(&project, super::common::open_progress())
                .await
        })
    };
    assert!(
        crate::store_world::poll_once(&mut click).await.is_none(),
        "the click joins the save's open"
    );
    store.release_open(&project);
    saving.await.unwrap().unwrap();
    let open = click.await.unwrap();
    assert_eq!(store.opens(&project), 1, "the store opened the folder once");
    let session = t.app.sessions().reader(&open.at).unwrap();
    let held = session.read().projected(&RecordKey::Setting(
        tc_journal::keys::SettingKey::parse("textDirection").unwrap(),
    ));
    assert!(
        matches!(held, Some(Record::Setting { value: Some(Json::Str(ref d)), .. }) if d == "rtl"),
        "{held:?}"
    );
    t.app.sessions().leave_screen(&open.at).unwrap();
    t.app.sessions().settled(&project).await;
}

/// tC4 #574: a blank book takes its chapters, verses and paragraphs from the project's pinned
/// literal Bible when this computer has it, and from the versification when it has not.
#[tokio::test]
async fn a_blank_book_is_seeded_from_the_pinned_literal_pane() {
    let resources = super::scenario::scenario("sample").resources().unwrap();
    // The sample's resources are installed before the app starts.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data/uploads")).unwrap();
    tc_app::backend::scenario::install_resources_into(&dir.path().join("app-data"), &resources)
        .unwrap();
    // A new project pins the bundled ULT, which the sample (tC4's v91 copies) does not hold: the
    // app seeds it from the installer's bundle, as it does on a translator's computer.
    let bundle = super::seed::bundle_build::build_once_per_run(
        &std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")),
        "create-bundle-ult",
        &super::common::repo_root().join("bundle/en"),
        &|pin| pin.repo.name().as_str() == "en_ult",
        1,
    )
    .unwrap_or_else(|e| panic!("the bundle could not be built: {e}"));
    let world = store_world();
    let store = Arc::new(CountingStore::new(SharedStore(world.store())));
    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.bundle = Some(bundle);
        deps.store = StoreChoice::Given(store.clone());
    })
    .await;
    for waited in 0.. {
        if !matches!(t.app.startup(), tc_api::event::StartupState::Preparing(_)) {
            break;
        }
        assert!(
            waited < 12_000,
            "the bundled ULT is still seeding after a minute"
        );
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let project = post(&t.app, &bible(1, kanuri())).await.unwrap().project;
    post(
        &t.app,
        &AddBlankBooks {
            request: rid(2),
            project: project.clone(),
            books: vec![BookId::Titus],
        },
    )
    .await
    .unwrap();
    let titus =
        String::from_utf8(project_files(&world, &project)["ingredients/TIT.usfm"].clone()).unwrap();
    assert_eq!(titus.matches("___").count(), 46, "{titus}");
    assert!(
        titus.matches("\\p").count() + titus.matches("\\q").count() > 3,
        "the literal Bible's paragraphs, not one for each chapter: {titus}"
    );
}

/// A computer whose folders under `unsafe_under` are copied by OneDrive and whose other folders
/// are safe.
#[derive(Debug)]
struct SyncedUnder {
    unsafe_under: Vec<std::path::PathBuf>,
    host: tc_store::FakePlatform,
}

impl tc_store::Platform for SyncedUnder {
    fn machine_id(&self) -> String {
        self.host.machine_id()
    }
    fn host(&self) -> String {
        self.host.host()
    }
    fn pid(&self) -> u32 {
        self.host.pid()
    }
    fn folder(&self, path: &Path) -> tc_store::FolderFacts {
        let synced = self.unsafe_under.iter().any(|root| path.starts_with(root));
        tc_store::FolderFacts {
            unsafe_folder: synced.then(|| tc_store::UnsafeFolder::CloudSynced {
                client: "OneDrive".to_owned(),
            }),
            network: false,
        }
    }
}

/// A backend over the world's files on a computer where `/projects` is copied by a cloud client
/// and the local folder `/local` is, or is not.
fn synced_backend(world: &StoreWorld, local_synced: bool) -> tc_app::backend::store::StoreBackend {
    let mut unsafe_under = vec![std::path::PathBuf::from("/projects")];
    if local_synced {
        unsafe_under.push(std::path::PathBuf::from("/local"));
    }
    let backend = tc_app::backend::store::StoreBackend::start(
        tc_store::StoreConfig {
            app_data: std::path::PathBuf::from("/app"),
            projects: std::path::PathBuf::from("/projects"),
            vfs: Arc::new(world.fs.clone()),
            platform: Arc::new(SyncedUnder {
                unsafe_under,
                host: tc_store::FakePlatform::default(),
            }),
            clock: Arc::new(tc_store::ManualClock::at(crate::store_world::START_MS)),
            threads: 2,
            watch_debounce: std::time::Duration::from_millis(20),
        },
        // The world's hooks, so the world's watch looks at what this store writes too.
        world.hooks.clone(),
    )
    .unwrap();
    backend.store().wait_cleanup();
    backend
        .with_local_projects(std::path::PathBuf::from("/local"))
        .unwrap()
}

async fn app_over(
    backend: Arc<tc_app::backend::store::StoreBackend>,
) -> (tempfile::TempDir, TestApp) {
    let dir = tempfile::tempdir().unwrap();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(backend);
    })
    .await;
    (dir, t)
}

/// Q-30: a project read-only because its projects folder is copied by a cloud client is copied
/// into the local projects folder, with every unsaved text and no folder to pick; Home lists the
/// copy beside the others, and it opens writable. The synced folder is not touched.
#[tokio::test]
async fn copy_to_this_computer_goes_into_the_local_projects_folder() {
    let world = store_world();
    let backend = Arc::new(synced_backend(&world, false));
    let (_dir, t) = app_over(backend.clone()).await;
    let project = world.bible.clone();
    let before = files(&world.fs, &world.folder(&project));

    let open = t
        .app
        .sessions()
        .open_screen(&project, super::common::open_progress())
        .await
        .unwrap();
    assert_eq!(
        open.mode,
        tc_api::event::SessionMode::ReadOnly(tc_api::write::ReadOnlyReason::CloudSynced)
    );
    let copy = post(
        &t.app,
        &tc_api::session::CopyProject {
            at: open.at.clone(),
            request: rid(60),
        },
    )
    .await
    .unwrap();
    assert_eq!(copy.project.as_str(), "sample_burrito - Copy");
    // The copy is in the local folder and the synced folder is as it was.
    assert!(
        world
            .fs
            .peek(Path::new(
                "/local/sample_burrito - Copy/ingredients/tc/project.json"
            ))
            .is_some()
    );
    assert!(
        world
            .fs
            .peek(Path::new(
                "/projects/sample_burrito - Copy/ingredients/tc/project.json"
            ))
            .is_none()
    );
    t.app.sessions().leave_screen(&open.at).unwrap();
    t.app.sessions().settled(&project).await;
    assert_eq!(files(&world.fs, &world.folder(&project)), before);

    // Home lists it, read from the local folder.
    let home = post(&t.app, &List {}).await.unwrap();
    let card = home
        .cards
        .iter()
        .find(|card| card.project == copy.project)
        .expect("Home lists the copy");
    assert_eq!(card.kind, ProjectKind::Bible);
    // It opens writable and keeps a save.
    let copied = t
        .app
        .sessions()
        .open_screen(&copy.project, super::common::open_progress())
        .await
        .unwrap();
    assert_eq!(copied.mode, tc_api::event::SessionMode::Writable);
    let session = t.app.sessions().reader(&copied.at).unwrap();
    crate::store_world::save(
        session.handle().as_ref(),
        &crate::store_world::tit(1, 2),
        "a copy that saves",
    )
    .await
    .unwrap();
    t.app.sessions().leave_screen(&copied.at).unwrap();
    t.app.sessions().settled(&copy.project).await;

    // A second copy takes the next name; the first is not overwritten.
    let open = t
        .app
        .sessions()
        .open_screen(&project, super::common::open_progress())
        .await
        .unwrap();
    let second = post(
        &t.app,
        &tc_api::session::CopyProject {
            at: open.at.clone(),
            request: rid(61),
        },
    )
    .await
    .unwrap();
    assert_eq!(second.project.as_str(), "sample_burrito - Copy (2)");
    t.app.sessions().leave_screen(&open.at).unwrap();
    t.app.sessions().settled(&project).await;
}

/// Where the local folder is copied by a cloud client too, there is no safe place: the copy is
/// refused with the reason, and nothing is made.
#[tokio::test]
async fn copy_to_this_computer_is_refused_where_the_local_folder_is_synced_too() {
    let world = store_world();
    let backend = Arc::new(synced_backend(&world, true));
    let (_dir, t) = app_over(backend).await;
    let project = world.bible.clone();
    let open = t
        .app
        .sessions()
        .open_screen(&project, super::common::open_progress())
        .await
        .unwrap();
    let refused = post(
        &t.app,
        &tc_api::session::CopyProject {
            at: open.at.clone(),
            request: rid(62),
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            refusal(refused),
            Refusal::Create(CreateRefusal::CopyUnsafe {
                reason: tc_api::write::ReadOnlyReason::CloudSynced
            })
        ),
        "the reason is the projects folder's"
    );
    assert!(files(&world.fs, Path::new("/local")).is_empty());
    t.app.sessions().leave_screen(&open.at).unwrap();
}

/// Add a book names the version of the drafting sources a new project is pinned to.
#[test]
fn the_suite_version_add_a_book_names_is_the_pinned_literal_bible() {
    let pins = tc_resources::suite::project_pins();
    let literal = &pins.extra_scripture[0].pin;
    assert!(
        literal.to_string().contains(tc_api::create::SUITE_VERSION),
        "{literal}"
    );
}

fn settings_file(world: &StoreWorld, project: &ProjectRef) -> serde_json::Value {
    let files = project_files(world, project);
    let bytes = files
        .get("ingredients/checking/settings.json")
        .unwrap_or_else(|| panic!("{project}: {:?}", files.keys().collect::<Vec<_>>()));
    serde_json::from_slice(bytes).unwrap()
}

/// tC4 #529, the settings contract: a new project writes the presentation settings and nothing
/// else, Bible or stories; the checking language lives in the pins, never in the settings.
#[tokio::test]
async fn a_new_project_writes_the_presentation_settings_and_no_checking_language() {
    let (_dir, t, world, _store) = app().await;
    let details = Details {
        name: "Contrato Tito".into(),
        language_name: "Español".into(),
        code: "es".into(),
        direction: Direction::Ltr,
        ..kanuri()
    };
    let bible_project = post(&t.app, &bible(1, details.clone()))
        .await
        .unwrap()
        .project;
    post(
        &t.app,
        &AddBlankBooks {
            request: rid(2),
            project: bible_project.clone(),
            books: vec![BookId::Titus],
        },
    )
    .await
    .unwrap();
    let obs = post(
        &t.app,
        &Obs {
            request: rid(3),
            details: Details {
                name: "Contrato Historias".into(),
                ..details
            },
            files: Vec::new(),
            gateway: None,
        },
    )
    .await
    .unwrap()
    .project;
    for project in [&bible_project, &obs] {
        let settings = settings_file(&world, project);
        let keys: Vec<&str> = settings
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            ["languageName", "schemaVersion", "textDirection", "textFont"],
            "{project}"
        );
        assert_eq!(settings["schemaVersion"], 1);
        assert_eq!(settings["textDirection"], "ltr");
        assert_eq!(settings["languageName"], "Español");
        assert_eq!(settings["textFont"], FONT);
    }
}

/// A project from before #529 that still carries `checkingLanguage` keeps it through a Save,
/// which writes the direction and the font only.
#[tokio::test]
async fn a_save_keeps_a_checking_language_an_early_project_carries() {
    let (_dir, t, world, _store) = app().await;
    let project = world.bible.clone();
    {
        let handle = world.open(&project);
        handle
            .submit(setting(handle.as_ref(), "checkingLanguage", "en"))
            .await
            .unwrap();
        handle.clone().close().await.unwrap();
    }
    let view = settings_view(&t, &project).await;
    post(&t.app, &save(1, &project, &view, Direction::Rtl, FONT))
        .await
        .unwrap();
    let settings = settings_file(&world, &project);
    assert_eq!(settings["checkingLanguage"], "en");
    assert_eq!(settings["textDirection"], "rtl");
    assert_eq!(settings["textFont"], FONT);
}

#[tokio::test]
async fn obs_from_markdown_files_imports_stories_and_seeds_rest() {
    let (dir, t, world, _store) = app().await;
    let md_01 = "# 1. La creación\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nAsí es como Dios creó todo.\n\n_Una historia bíblica de: Génesis 1-2_\n";
    let up_01 = upload(dir.path(), 1, "01.md", md_01.as_bytes());
    let file_01 = tc_api::create::MarkdownFile {
        upload: up_01.upload,
        name: up_01.name,
    };
    let verdict = post(
        &t.app,
        &tc_api::create::ReviewMarkdown {
            file: file_01.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        verdict,
        tc_api::create::MarkdownVerdict::Stories { stories: vec![1] }
    );

    let created = post(
        &t.app,
        &Obs {
            request: rid(10),
            details: Details {
                name: "Historias Md".into(),
                ..kanuri()
            },
            files: vec![file_01.clone()],
            gateway: None,
        },
    )
    .await
    .unwrap();
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
    let files = project_files(&world, &created.project);
    let content_01 = std::str::from_utf8(&files["ingredients/content/01.md"]).unwrap();
    assert!(content_01.contains("# 1. La creación"));
    assert!(content_01.contains("Así es como Dios creó todo."));
    assert!(content_01.contains("_Una historia bíblica de: Génesis 1-2_"));
    let content_02 = std::str::from_utf8(&files["ingredients/content/02.md"]).unwrap();
    assert!(content_02.starts_with("# 2.\n"));

    let handle = world.open(&created.project);
    let snap = handle.snapshot();
    let frame_key = tc_journal::RecordKey::Frame(
        tc_journal::StoryNo::new(1).unwrap(),
        tc_journal::FrameNo::new(1),
    );
    let head = snap.fold().heads(&frame_key)[0];
    assert_eq!(
        snap.fold().body(&head).unwrap().cause,
        tc_journal::Cause::Import(tc_journal::ImportSource::Markdown {
            file_name: "01.md".into(),
            unknown_base: false,
        })
    );
    drop(snap);
    handle.close().await.unwrap();
    assert!(
        post(&t.app, &tc_api::create::ReviewMarkdown { file: file_01 })
            .await
            .is_err(),
        "upload is consumed"
    );
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write as _;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[tokio::test]
async fn obs_from_markdown_zip_imports_stories_and_skips_front_back_readme_license() {
    let (dir, t, world, _store) = app().await;
    let md_01 = "# 1. Creation\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nIn the beginning.\n\n_Gen 1_\n";
    let md_02 = "# 2. Sin\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-02-01.jpg)\n\nAdam and Eve.\n\n_Gen 3_\n";
    let zip_bytes = make_zip(&[
        ("en_obs/README.md", b"# Not a story\n"),
        ("en_obs/LICENSE.md", b"CC BY-SA 4.0\n"),
        ("en_obs/CONTRIBUTING.md", b"# Contributing\n"),
        ("en_obs/content/_sidebar.md", b"* [01](01.md)\n"),
        ("en_obs/content/front/title.md", b"Open Bible Stories\n"),
        ("en_obs/content/back/intro.md", b"Back matter\n"),
        ("en_obs/content/01.md", md_01.as_bytes()),
        ("en_obs/content/02.md", md_02.as_bytes()),
    ]);
    let up_zip = upload(dir.path(), 2, "en_obs.zip", &zip_bytes);
    let zip_file = tc_api::create::MarkdownFile {
        upload: up_zip.upload,
        name: up_zip.name,
    };
    let verdict = post(
        &t.app,
        &tc_api::create::ReviewMarkdown {
            file: zip_file.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        verdict,
        tc_api::create::MarkdownVerdict::Stories {
            stories: vec![1, 2]
        }
    );

    let created = post(
        &t.app,
        &Obs {
            request: rid(11),
            details: Details {
                name: "Obs Zip".into(),
                ..kanuri()
            },
            files: vec![zip_file],
            gateway: None,
        },
    )
    .await
    .unwrap();
    assert_valid_burrito(&world.fs, &world.folder(&created.project));
    let files = project_files(&world, &created.project);
    assert!(
        std::str::from_utf8(&files["ingredients/content/01.md"])
            .unwrap()
            .contains("In the beginning.")
    );
    assert!(
        std::str::from_utf8(&files["ingredients/content/02.md"])
            .unwrap()
            .contains("Adam and Eve.")
    );
}

#[tokio::test]
async fn obs_from_markdown_refuses_damaged_and_duplicate_files_and_writes_nothing() {
    let (dir, t, _world, _store) = app().await;
    let listed = || async {
        post(&t.app, &List {})
            .await
            .unwrap()
            .cards
            .into_iter()
            .map(|c| c.project)
            .collect::<Vec<_>>()
    };
    let before = listed().await;

    let bad_md = "# 1. T\n![img](url)\n\nfirst\n\nsecond\n";
    let up_bad = upload(dir.path(), 1, "bad.md", bad_md.as_bytes());
    let bad_file = tc_api::create::MarkdownFile {
        upload: up_bad.upload,
        name: up_bad.name,
    };
    let verdict = post(
        &t.app,
        &tc_api::create::ReviewMarkdown {
            file: bad_file.clone(),
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(
            &verdict,
            tc_api::create::MarkdownVerdict::Refused(tc_api::create::MarkdownProblem::Damaged { reason })
            if reason.contains("line 6")
        ),
        "{verdict:?}"
    );

    let empty_zip = make_zip(&[("README.md", b"# readme\n")]);
    let up_empty = upload(dir.path(), 2, "empty.zip", &empty_zip);
    let empty_verdict = post(
        &t.app,
        &tc_api::create::ReviewMarkdown {
            file: tc_api::create::MarkdownFile {
                upload: up_empty.upload,
                name: up_empty.name,
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(
        empty_verdict,
        tc_api::create::MarkdownVerdict::Refused(tc_api::create::MarkdownProblem::NoStories)
    );

    let md_01 = "# 1. T\n![img](url)\n\nhi\n";
    let up_a = upload(dir.path(), 3, "a.md", md_01.as_bytes());
    let up_b = upload(dir.path(), 4, "b.md", md_01.as_bytes());
    for (n, files) in [
        (12, vec![bad_file]),
        (
            13,
            vec![
                tc_api::create::MarkdownFile {
                    upload: up_a.upload,
                    name: up_a.name,
                },
                tc_api::create::MarkdownFile {
                    upload: up_b.upload,
                    name: up_b.name,
                },
            ],
        ),
    ] {
        let err = post(
            &t.app,
            &Obs {
                request: rid(n),
                details: Details {
                    name: "Should Not Exist".into(),
                    ..kanuri()
                },
                files,
                gateway: None,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest { ref field, .. } if field == "files"),
            "{err:?}"
        );
    }
    assert_eq!(listed().await, before);
}
