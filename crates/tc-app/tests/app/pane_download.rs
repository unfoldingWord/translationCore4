//! Downloading a missing pinned source version from a pane (#1024; J3):
//! - Translate, Understand, and Check name the pinned version that is missing (`ULT v89`,
//!   or the name alone when the pin names no version).
//! - `resources/fetchPane` installs exactly the pinned commit without changing the project's
//!   pin file, refreshes every open session that pins it, and lowers `missing_pin_count`.
//! - Offline, cancel, wrong commit, and an interrupted download leave nothing half-installed.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tc_api::ApiError;
use tc_api::check::{
    CheckListRef, CheckUnit, GatewayText, GatewayView, Item, Open as CheckOpen, OriginalView,
    Testament, Tool,
};
use tc_api::editor::{PaneText, Sources};
use tc_api::endpoint::NetKind;
use tc_api::ids::Scope;
use tc_api::jobs::{Cancel, JobOutcome, JobState};
use tc_api::net::Set;
use tc_api::resources::{FetchPane, PaneTarget};
use tc_api::session::{Open, OpenUnit};
use tc_api::story::{Open as StoryOpen, SourceNotice};
use tc_api::{Endpoint, Reply};
use tc_app::StoreChoice;
use tc_app::config::ProjectsFolder;
use tc_core::BookId;
use tc_door43_fake::{CommitSeed, FakeDoor43, Fault, FaultRule, ReleaseKind, RepoSeed, SeedFile};
use tc_journal::fold::ProjectKind;
use tc_journal::keys::PinGroup;
use tc_journal::record::Record;
use tc_resources::resolve::missing_pin_count;
use tc_resources::{
    BookCoverage, GatewayLanguage, LanguageSet, ProjectPins, ResourcePin, ScripturePane, SetSlot,
};
use tc_store::fault::FaultFs;
use tc_store::{FakePlatform, NewProject};

use super::common::{Parts, TestApp, rid};
use crate::store_world::{APP, backend_over, sample_records};

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(rel: &str) -> Vec<u8> {
    std::fs::read(repo_root().join("fixtures").join(rel)).unwrap()
}

fn export(dir: &str, repo: &str) -> Vec<SeedFile> {
    let root = repo_root()
        .join("fixtures/tc4/test-fixtures/resources")
        .join(dir);
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let mut bytes = std::fs::read(&path).unwrap();
            if rel == "metadata.json" {
                let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let dcs = &mut json["identification"]["primary"]["dcs"];
                let val = dcs.as_object().unwrap().values().next().unwrap().clone();
                *dcs = serde_json::json!({ repo: val });
                bytes = serde_json::to_vec_pretty(&json).unwrap();
                files.push(SeedFile::regular("metadata.json", bytes));
            } else {
                files.push(SeedFile::regular(&format!("ingredients/{rel}"), bytes));
            }
        }
    }
    files
}

async fn ok<E: Endpoint>(app: &tc_app::App, req: &E) -> E::Ok {
    match app.request(req).await.unwrap() {
        Reply::Ok(value) => value,
        Reply::Err(error) => panic!("{} failed: {error:?}", E::PATH),
    }
}

async fn err<E: Endpoint>(app: &tc_app::App, req: &E) -> ApiError {
    match app.request(req).await.unwrap() {
        Reply::Ok(_) => panic!("{} unexpectedly succeeded", E::PATH),
        Reply::Err(error) => error,
    }
}

async fn ended(app: &tc_app::App, job: tc_api::ids::JobId) -> JobState {
    let mut watch = app.jobs().watch(job).unwrap();
    tokio::time::timeout(Duration::from_secs(60), async {
        watch
            .wait_for(tc_app::jobs::JobRegistry::is_ended)
            .await
            .unwrap()
            .clone()
    })
    .await
    .expect("job timed out")
}

async fn open_bible(app: &tc_app::App, name: &str, req: u8) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(req),
            project: tc_api::ids::ProjectRef::parse(name).unwrap(),
            unit: Some(OpenUnit::Book(BookId::Titus)),
        },
    )
    .await;
    match ended(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("open {name}: {other:?}"),
    }
}

async fn open_story(app: &tc_app::App, name: &str, req: u8) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(req),
            project: tc_api::ids::ProjectRef::parse(name).unwrap(),
            unit: Some(OpenUnit::Story(tc_api::ids::StoryNo::new(1).unwrap())),
        },
    )
    .await;
    match ended(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("open {name}: {other:?}"),
    }
}

async fn release_pin(fake: &FakeDoor43, repo: &str, tag: &str, flavor: &str) -> ResourcePin {
    let sha = fake.resolve("unfoldingWord", repo, tag).await.unwrap();
    ResourcePin::new(
        format!("git.door43.org/unfoldingWord/{repo}")
            .parse()
            .unwrap(),
        sha.parse().unwrap(),
    )
    .with_version(tag.parse().unwrap())
    .with_flavor(flavor)
}

async fn seed_ugnt(fake: &FakeDoor43) -> ResourcePin {
    fake.add_repo(RepoSeed {
        owner: "unfoldingWord".into(),
        name: "el-x-koine_ugnt".into(),
        subject: "Greek New Testament".into(),
        language: "el-x-koine".into(),
        topics: vec!["tc-ready".into()],
        private: false,
        commits: vec![CommitSeed {
            message: "Release v0.34".into(),
            files: export("en_ult@v89", "unfoldingWord/el-x-koine_ugnt"),
            tag: Some("v0.34".into()),
            release: Some(ReleaseKind::Published),
        }],
    })
    .await
    .unwrap();
    release_pin(
        fake,
        "el-x-koine_ugnt",
        "v0.34",
        "scripture/textTranslation",
    )
    .await
}

async fn seed_obs(fake: &FakeDoor43) -> ResourcePin {
    let md = b"# 1. The Creation\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nIn the beginning God created the heavens and the earth.\n\n_A Bible story from: Genesis 1_\n";
    let metadata = serde_json::json!({
        "format": "scripture burrito",
        "meta": { "version": "1.0.0", "category": "source", "generator": { "softwareName": "test", "softwareVersion": "1" }, "defaultLocale": "en", "dateCreated": "2026-01-01T00:00:00Z" },
        "idServers": { "dcs": { "id": "https://git.door43.org" } },
        "identification": {
            "primary": {
                "dcs": {
                    "unfoldingWord/en_obs": {
                        "revision": "0000000000000000000000000000000000000000",
                        "timestamp": "2026-01-01T00:00:00Z"
                    }
                }
            },
            "name": { "en": "Open Bible Stories" },
            "abbreviation": { "en": "OBS" }
        },
        "languages": [{ "tag": "en", "name": { "en": "English" }, "scriptDirection": "ltr" }],
        "type": {
            "flavorType": {
                "name": "gloss",
                "flavor": { "name": "textStories", "projectType": "textStories" }
            }
        },
        "ingredients": {
            "ingredients/content/01.md": {
                "checksum": { "md5": tc_core::Md5::of(md).to_hex() },
                "mimeType": "text/markdown",
                "size": md.len(),
                "scope": { "01": [] }
            }
        }
    });
    fake.add_repo(RepoSeed {
        owner: "unfoldingWord".into(),
        name: "en_obs".into(),
        subject: "Open Bible Stories".into(),
        language: "en".into(),
        topics: vec!["tc-ready".into()],
        private: false,
        commits: vec![CommitSeed {
            message: "Release v9".into(),
            files: vec![
                SeedFile::regular(
                    "metadata.json",
                    serde_json::to_vec_pretty(&metadata).unwrap(),
                ),
                SeedFile::regular("ingredients/content/01.md", md.to_vec()),
            ],
            tag: Some("v9".into()),
            release: Some(ReleaseKind::Published),
        }],
    })
    .await
    .unwrap();
    release_pin(fake, "en_obs", "v9", "gloss/textStories").await
}

fn create_bible(
    backend: &tc_app::backend::store::StoreBackend,
    name: &str,
    pins: &ProjectPins,
) -> std::path::PathBuf {
    let titus = fixture("tc4/sample-burrito/ingredients/TIT.usfm");
    let mut records = sample_records(&BTreeMap::from([(BookId::Titus, titus)]), None);
    for group in PinGroup::ALL {
        let value = pins
            .group_value(group)
            .unwrap_or_else(|e| panic!("group {group:?}: {e}"));
        records.push(Record::Pins { group, value });
    }
    backend
        .store()
        .create(&NewProject {
            name: name.to_owned(),
            kind: ProjectKind::Bible,
            records,
            books: Vec::new(),
            texts: Vec::new(),
            stories: Vec::new(),
            carried: Vec::new(),
        })
        .unwrap()
}

fn create_obs(
    backend: &tc_app::backend::store::StoreBackend,
    name: &str,
    pins: &ProjectPins,
) -> std::path::PathBuf {
    let story = "# 1. The Creation\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nIn the beginning.\n\n_A Bible story_\n".to_owned();
    let mut records = Vec::new();
    for group in PinGroup::ALL {
        let value = pins
            .group_value(group)
            .unwrap_or_else(|e| panic!("group {group:?}: {e}"));
        records.push(Record::Pins { group, value });
    }
    backend
        .store()
        .create(&NewProject {
            name: name.to_owned(),
            kind: ProjectKind::Stories,
            records,
            books: Vec::new(),
            texts: Vec::new(),
            stories: vec![tc_store::StoryText {
                story: tc_api::ids::StoryNo::new(1).unwrap(),
                markdown: story,
                file_name: "01.md".to_owned(),
            }],
            carried: Vec::new(),
        })
        .unwrap()
}

fn read_resources_json(fs: &FaultFs, folder: &Path) -> Vec<u8> {
    use tc_store::vfs::Vfs;
    fs.read(&folder.join("ingredients/checking/resources.json"))
        .unwrap()
}

fn install_fixture_notes(dir: &Path, tn: &ResourcePin) {
    let store =
        tc_resources::ResourceStore::open(dir.join("app-data").join(tc_app::RESOURCES_FOLDER))
            .unwrap();
    let zip_bytes =
        super::upgrades::zip_declaring("en_tn@v86", "unfoldingWord/en_tn", &tn.sha.to_hex());
    tc_resources::install_dcs_zip(&store, tn, &zip_bytes, 1 << 30).unwrap();
}

fn bible_pins(
    tn: &ResourcePin,
    ult: ResourcePin,
    ugnt: ResourcePin,
    extra: Option<ScripturePane>,
) -> ProjectPins {
    let en = LanguageSet::new(GatewayLanguage {
        language: "en".to_owned(),
        owner: "unfoldingWord".parse().unwrap(),
    })
    .with(SetSlot::TranslationNotes, tn.clone());
    let mut extra_scripture = vec![ScripturePane {
        id: "ult".parse().unwrap(),
        pin: ult,
    }];
    if let Some(pane) = extra {
        extra_scripture.push(pane);
    }
    ProjectPins {
        primary: Some(en.clone()),
        fallback: Some(en),
        original_language: tc_resources::Testaments {
            nt: Some(ugnt),
            ot: None,
            ..tc_resources::Testaments::default()
        },
        extra_scripture,
        ..ProjectPins::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_pane_names_missing_pinned_version() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let tn = release_pin(&fake, "en_tn", "v86", "parascriptural/x-bcvnotes")
        .await
        .with_books(BookCoverage::Books(vec![BookId::Titus]));
    let ult = release_pin(&fake, "en_ult", "v89", "scripture/textTranslation").await;
    let ugnt = seed_ugnt(&fake).await;
    let unversioned_ult =
        ResourcePin::new(ult.repo.clone(), ult.sha).with_flavor("scripture/textTranslation");
    let pins = bible_pins(
        &tn,
        ult,
        ugnt,
        Some(ScripturePane {
            id: "ust".parse().unwrap(),
            pin: unversioned_ult,
        }),
    );

    let fs = FaultFs::new();
    let hooks = Arc::<tc_store::Hooks>::default();
    let (backend, _watch) = backend_over(&fs, APP, FakePlatform::default(), hooks);
    create_bible(&backend, "proj_a", &pins);

    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    install_fixture_notes(dir.path(), &tn);

    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;

    let at = open_bible(&t.app, "proj_a", 1).await;
    let sources = ok(
        &t.app,
        &Sources {
            at: at.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let ult_pane = sources
        .panes
        .iter()
        .find(|p| p.id == "ult")
        .unwrap_or_else(|| panic!("no ult pane in {:?}", sources.panes));
    assert_eq!(ult_pane.text, PaneText::NotInstalled);
    assert_eq!(ult_pane.version.as_deref(), Some("v89"));
    let ust_pane = sources.panes.iter().find(|p| p.id == "ust").unwrap();
    assert_eq!(ust_pane.text, PaneText::NotInstalled);
    assert_eq!(ust_pane.version, None);
    let orig_pane = sources.original.as_ref().unwrap();
    assert_eq!(orig_pane.text, PaneText::NotInstalled);
    assert_eq!(orig_pane.version.as_deref(), Some("v0.34"));

    // Check's gateway card names the missing pinned version too.
    let list = CheckListRef {
        tool: Tool::TranslationNotes,
        unit: CheckUnit::Book(BookId::Titus),
    };
    let _ = ok(
        &t.app,
        &CheckOpen {
            at: at.clone(),
            list,
            since: None,
        },
    )
    .await;
    let item = ok(&t.app, &Item { at, list, index: 0 }).await;
    match item.sources {
        tc_api::check::CheckSources::Verse {
            original:
                OriginalView::NotInstalled {
                    testament: Testament::Nt,
                    version: orig_version,
                },
            gateway:
                GatewayView::Pane {
                    pane,
                    version,
                    text,
                    ..
                },
            ..
        } => {
            assert_eq!(orig_version.as_deref(), Some("v0.34"));
            assert_eq!(pane, "ult");
            assert_eq!(version.as_deref(), Some("v89"));
            assert_eq!(text, GatewayText::NotInstalled);
        }
        other => panic!("expected verse original + gateway not-installed panes, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_pane_download_installs_exact_pin_without_changing_pins() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let tn = release_pin(&fake, "en_tn", "v86", "parascriptural/x-bcvnotes")
        .await
        .with_books(BookCoverage::Books(vec![BookId::Titus]));
    let ult = release_pin(&fake, "en_ult", "v89", "scripture/textTranslation").await;
    let ugnt = seed_ugnt(&fake).await;
    let obs = seed_obs(&fake).await;
    let pins = bible_pins(&tn, ult.clone(), ugnt.clone(), None);
    let obs_pins = ProjectPins {
        primary: Some(
            LanguageSet::new(GatewayLanguage {
                language: "en".to_owned(),
                owner: "unfoldingWord".parse().unwrap(),
            })
            .with(SetSlot::Obs, obs.clone()),
        ),
        ..ProjectPins::default()
    };

    let fs = FaultFs::new();
    let hooks = Arc::<tc_store::Hooks>::default();
    let (backend, _watch) = backend_over(&fs, APP, FakePlatform::default(), hooks);
    let folder_a = create_bible(&backend, "proj_a", &pins);
    create_bible(&backend, "proj_b", &pins);
    let folder_obs = create_obs(&backend, "proj_obs", &obs_pins);
    let pins_before_a = read_resources_json(&fs, &folder_a);
    let pins_before_obs = read_resources_json(&fs, &folder_obs);

    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    install_fixture_notes(dir.path(), &tn);

    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;
    ok(
        &t.app,
        &Set {
            request: rid(3),
            on: true,
        },
    )
    .await;

    let at_a = open_bible(&t.app, "proj_a", 4).await;

    let store = tc_resources::ResourceStore::open(
        dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER),
    )
    .unwrap();
    let before_missing = missing_pin_count(&pins, &|pin| store.has_dcs(pin));
    assert_eq!(before_missing, 2, "ult and ugnt are missing");

    // Warm cache on proj_a before downloading.
    let s_a = ok(
        &t.app,
        &Sources {
            at: at_a.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert_eq!(s_a.panes[0].text, PaneText::NotInstalled);

    // Open TranslationNotes check before downloading; gateway card shows NotInstalled.
    let list = CheckListRef {
        tool: Tool::TranslationNotes,
        unit: CheckUnit::Book(BookId::Titus),
    };
    let _ = ok(
        &t.app,
        &CheckOpen {
            at: at_a.clone(),
            list,
            since: None,
        },
    )
    .await;
    let item_before = ok(
        &t.app,
        &Item {
            at: at_a.clone(),
            list,
            index: 0,
        },
    )
    .await;
    assert!(matches!(
        item_before.sources,
        tc_api::check::CheckSources::Verse {
            original: OriginalView::NotInstalled {
                testament: Testament::Nt,
                version: Some(ref orig_version),
            },
            gateway: GatewayView::Pane {
                ref pane,
                text: GatewayText::NotInstalled,
                ..
            },
            ..
        } if orig_version == "v0.34" && pane == "ult"
    ));

    // Wrong commit from Door43 installs nothing and fails cleanly.
    fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_ult/sb/",
        Fault::SbRevision("0".repeat(40)),
    ));
    let bad_job = ok(
        &t.app,
        &FetchPane {
            request: rid(10),
            at: at_a.clone(),
            target: PaneTarget::Pane {
                id: "ult".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert!(matches!(ended(&t.app, bad_job).await, JobState::Failed(_)));
    assert!(!store.has_dcs(&ult));

    // Exact pinned download for Bible pane refreshes proj_a in place and leaves pins unchanged.
    let job = ok(
        &t.app,
        &FetchPane {
            request: rid(11),
            at: at_a.clone(),
            target: PaneTarget::Pane {
                id: "ult".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&ult));
    assert_eq!(
        missing_pin_count(&pins, &|pin| store.has_dcs(pin)),
        before_missing - 1
    );
    assert_eq!(read_resources_json(&fs, &folder_a), pins_before_a);
    let s_a_after = ok(
        &t.app,
        &Sources {
            at: at_a.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert!(matches!(s_a_after.panes[0].text, PaneText::Ready(_)));
    let item_after = ok(
        &t.app,
        &Item {
            at: at_a.clone(),
            list,
            index: 0,
        },
    )
    .await;
    assert!(matches!(
        item_after.sources,
        tc_api::check::CheckSources::Verse {
            gateway: GatewayView::Pane {
                ref pane,
                text: GatewayText::Verse { .. },
                ..
            },
            ..
        } if pane == "ult"
    ));

    // Original-language pane download works too.
    let orig_job = ok(
        &t.app,
        &FetchPane {
            request: rid(12),
            at: at_a.clone(),
            target: PaneTarget::Original {
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, orig_job).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&ugnt));
    let s_orig_after = ok(
        &t.app,
        &Sources {
            at: at_a.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert!(matches!(
        s_orig_after.original.as_ref().unwrap().text,
        PaneText::Ready(_)
    ));
    let item_orig_after = ok(
        &t.app,
        &Item {
            at: at_a,
            list,
            index: 0,
        },
    )
    .await;
    assert!(matches!(
        item_orig_after.sources,
        tc_api::check::CheckSources::Verse {
            original: OriginalView::Ready {
                testament: Testament::Nt,
                verse: Some(_),
            },
            ..
        }
    ));

    // A second project pinning the same versions sees them immediately.
    let at_b = open_bible(&t.app, "proj_b", 5).await;
    let s_b_after = ok(
        &t.app,
        &Sources {
            at: at_b,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert!(matches!(s_b_after.panes[0].text, PaneText::Ready(_)));

    // OBS story pane download works and leaves pins unchanged.
    let at_obs = open_story(&t.app, "proj_obs", 6).await;
    let obs_before = ok(
        &t.app,
        &StoryOpen {
            at: at_obs.clone(),
            story: tc_api::ids::StoryNo::new(1).unwrap(),
        },
    )
    .await;
    assert!(matches!(
        obs_before.source,
        Some(SourceNotice::NotInstalled { .. })
    ));
    let obs_job = ok(
        &t.app,
        &FetchPane {
            request: rid(13),
            at: at_obs.clone(),
            target: PaneTarget::ObsStory,
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, obs_job).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&obs));
    assert_eq!(read_resources_json(&fs, &folder_obs), pins_before_obs);
    let obs_after = ok(
        &t.app,
        &StoryOpen {
            at: at_obs,
            story: tc_api::ids::StoryNo::new(1).unwrap(),
        },
    )
    .await;
    assert!(obs_after.gateway.is_some());
    assert!(obs_after.source.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_pane_download_offline_cancel_and_stop_leave_nothing_half_installed() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let tn = release_pin(&fake, "en_tn", "v86", "parascriptural/x-bcvnotes")
        .await
        .with_books(BookCoverage::Books(vec![BookId::Titus]));
    let ult = release_pin(&fake, "en_ult", "v89", "scripture/textTranslation").await;
    let ugnt = seed_ugnt(&fake).await;
    let pins = bible_pins(&tn, ult.clone(), ugnt, None);

    let fs = FaultFs::new();
    let hooks = Arc::<tc_store::Hooks>::default();
    let (backend, _watch) = backend_over(&fs, APP, FakePlatform::default(), hooks);
    create_bible(&backend, "proj_a", &pins);

    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    install_fixture_notes(dir.path(), &tn);

    let backend_arc = Arc::new(backend);
    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects.clone());
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(backend_arc.clone());
    })
    .await;
    let at = open_bible(&t.app, "proj_a", 7).await;
    fake.clear_requests();

    // Offline: refused with NeedsInternet(Sources) and zero requests sent.
    let offline = err(
        &t.app,
        &FetchPane {
            request: rid(20),
            at: at.clone(),
            target: PaneTarget::Pane {
                id: "ult".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert_eq!(offline, ApiError::NeedsInternet(NetKind::Sources));
    assert!(fake.requests().is_empty());

    // Online + cancel mid-download leaves nothing installed.
    ok(
        &t.app,
        &Set {
            request: rid(21),
            on: true,
        },
    )
    .await;
    fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_ult/sb/",
        Fault::Hold,
    ));
    let job = ok(
        &t.app,
        &FetchPane {
            request: rid(22),
            at: at.clone(),
            target: PaneTarget::Pane {
                id: "ult".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while fake.held() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("fake held the download");
    ok(
        &t.app,
        &Cancel {
            request: rid(23),
            job,
        },
    )
    .await;
    fake.release_held();
    assert_eq!(ended(&t.app, job).await, JobState::Cancelled);
    let store = tc_resources::ResourceStore::open(
        dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER),
    )
    .unwrap();
    assert!(!store.has_dcs(&ult));

    // App stopped mid-download: run the downloading App on its own Tokio runtime and shut that
    // runtime down while Door43 holds the response, so the detached download task actually stops
    // before Door43 is released and the fresh App checks the resource store.
    t.app.sessions().close_all().await;
    drop(t);

    fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_ult/sb/",
        Fault::Hold,
    ));
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (crash_tx, crash_rx) = tokio::sync::oneshot::channel::<()>();
    let dir_path = dir.path().to_path_buf();
    let projects_crash = projects.clone();
    let door43_url = fake.url().parse().unwrap();
    let backend_crash = backend_arc.clone();
    let crashed = tokio::task::spawn_blocking(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let t_crash = TestApp::start_with(&dir_path, &Parts::new(), |config, deps| {
                config.projects = ProjectsFolder::Given(projects_crash);
                config.door43 = door43_url;
                deps.store = StoreChoice::Given(backend_crash);
            })
            .await;
            let at_crash = open_bible(&t_crash.app, "proj_a", 23).await;
            ok(
                &t_crash.app,
                &Set {
                    request: rid(24),
                    on: true,
                },
            )
            .await;
            let _crash_job = ok(
                &t_crash.app,
                &FetchPane {
                    request: rid(25),
                    at: at_crash,
                    target: PaneTarget::Pane {
                        id: "ult".into(),
                        book: BookId::Titus,
                    },
                },
            )
            .await;
            let _ = started_tx.send(());
            let _ = crash_rx.await;
            t_crash.app.sessions().close_all().await;
            drop(t_crash);
        });
        rt.shutdown_timeout(Duration::from_millis(50));
    });
    started_rx.await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while fake.held() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("fake held the download before restart");
    let _ = crash_tx.send(());
    crashed.await.unwrap();
    fake.release_held();

    let t2 = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(backend_arc);
    })
    .await;
    let at2 = open_bible(&t2.app, "proj_a", 8).await;
    let s2 = ok(
        &t2.app,
        &Sources {
            at: at2.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert_eq!(s2.panes[0].text, PaneText::NotInstalled);
    assert!(!store.has_dcs(&ult));

    // Retry succeeds cleanly.
    ok(
        &t2.app,
        &Set {
            request: rid(27),
            on: true,
        },
    )
    .await;
    let retry = ok(
        &t2.app,
        &FetchPane {
            request: rid(28),
            at: at2.clone(),
            target: PaneTarget::Pane {
                id: "ult".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert_eq!(
        ended(&t2.app, retry).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&ult));
}

fn install_single_book_bible(
    dir: &Path,
    pin: &ResourcePin,
    repo: &str,
    book_code: &str,
    usfm: &[u8],
) {
    use std::io::Write;
    let ingredient = format!("ingredients/{book_code}.usfm");
    let metadata = serde_json::json!({
        "format": "scripture burrito",
        "meta": { "version": "1.0.0", "category": "source", "generator": { "softwareName": "test", "softwareVersion": "1" }, "defaultLocale": "en", "dateCreated": "2026-01-01T00:00:00Z" },
        "idServers": { "dcs": { "id": "https://git.door43.org" } },
        "identification": {
            "primary": {
                "dcs": {
                    repo: {
                        "revision": pin.sha.to_hex(),
                        "timestamp": "2026-01-01T00:00:00Z"
                    }
                }
            },
            "name": { "es-419": "GST" },
            "abbreviation": { "es-419": "GST" }
        },
        "languages": [{ "tag": "es-419", "name": { "en": "Latin American Spanish" }, "scriptDirection": "ltr" }],
        "type": {
            "flavorType": {
                "name": "scripture",
                "flavor": { "name": "textTranslation", "projectType": "standard" }
            }
        },
        "ingredients": {
            ingredient.clone(): {
                "checksum": { "md5": tc_core::Md5::of(usfm).to_hex() },
                "mimeType": "text/plain",
                "size": usfm.len(),
                "scope": { book_code: [] }
            }
        }
    });
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("metadata.json", options).unwrap();
    writer
        .write_all(&serde_json::to_vec_pretty(&metadata).unwrap())
        .unwrap();
    writer.start_file(&ingredient, options).unwrap();
    writer.write_all(usfm).unwrap();
    let zip_bytes = writer.finish().unwrap().into_inner();
    let store =
        tc_resources::ResourceStore::open(dir.join("app-data").join(tc_app::RESOURCES_FOLDER))
            .unwrap();
    tc_resources::install_dcs_zip(&store, pin, &zip_bytes, 1 << 30).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_pane_download_fetches_missing_english_fallback_for_book() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let en_ust = {
        fake.add_repo(RepoSeed {
            owner: "unfoldingWord".into(),
            name: "en_ust".into(),
            subject: "Simplified Text".into(),
            language: "en".into(),
            topics: vec!["tc-ready".into()],
            private: false,
            commits: vec![CommitSeed {
                message: "Release v89".into(),
                files: export("en_ult@v89", "unfoldingWord/en_ust"),
                tag: Some("v89".into()),
                release: Some(ReleaseKind::Published),
            }],
        })
        .await
        .unwrap();
        release_pin(&fake, "en_ust", "v89", "scripture/textTranslation").await
    };
    let es_gst = ResourcePin::new(
        "git.door43.org/es-419_gl/es-419_gst".parse().unwrap(),
        "a".repeat(40).parse().unwrap(),
    )
    .with_version("v10".parse().unwrap())
    .with_flavor("scripture/textTranslation")
    .with_books(BookCoverage::Books(vec![BookId::Jonah]));

    let pins = ProjectPins {
        primary: Some(
            LanguageSet::new(GatewayLanguage {
                language: "es-419".to_owned(),
                owner: "es-419_gl".parse().unwrap(),
            })
            .with(SetSlot::SimplifiedText, es_gst.clone()),
        ),
        fallback: Some(
            LanguageSet::new(GatewayLanguage {
                language: "en".to_owned(),
                owner: "unfoldingWord".parse().unwrap(),
            })
            .with(SetSlot::SimplifiedText, en_ust.clone()),
        ),
        extra_scripture: vec![ScripturePane {
            id: "gst".parse().unwrap(),
            pin: es_gst.clone(),
        }],
        ..ProjectPins::default()
    };

    let fs = FaultFs::new();
    let hooks = Arc::<tc_store::Hooks>::default();
    let (backend, _watch) = backend_over(&fs, APP, FakePlatform::default(), hooks);
    let folder = create_bible(&backend, "proj_fb", &pins);
    let pins_before = read_resources_json(&fs, &folder);

    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    install_single_book_bible(
        dir.path(),
        &es_gst,
        "es-419_gl/es-419_gst",
        "JON",
        b"\\id JON\n\\c 1\n\\v 1 The word of the Lord came to Jonah.\n",
    );

    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;
    ok(
        &t.app,
        &Set {
            request: rid(30),
            on: true,
        },
    )
    .await;
    let store = tc_resources::ResourceStore::open(
        dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER),
    )
    .unwrap();
    assert!(store.has_dcs(&es_gst));
    assert!(!store.has_dcs(&en_ust));

    let at = open_bible(&t.app, "proj_fb", 31).await;
    let before = ok(
        &t.app,
        &Sources {
            at: at.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let pane = before.panes.iter().find(|p| p.id == "gst").unwrap();
    assert_eq!(pane.text, PaneText::NotInstalled);
    assert_eq!(pane.version.as_deref(), Some("v89"));
    assert_eq!(pane.abbreviation.as_deref(), Some("UST"));

    let job = ok(
        &t.app,
        &FetchPane {
            request: rid(32),
            at: at.clone(),
            target: PaneTarget::Pane {
                id: "gst".into(),
                book: BookId::Titus,
            },
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&en_ust));
    assert_eq!(read_resources_json(&fs, &folder), pins_before);

    let after = ok(
        &t.app,
        &Sources {
            at,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let pane_after = after.panes.iter().find(|p| p.id == "ust").unwrap();
    assert!(matches!(pane_after.text, PaneText::Ready(_)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_pane_download_fetches_missing_english_fallback_for_cross_book_chapter() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let neh_usfm = b"\\id NEH\n\\c 1\n\\p\n\\v 1 The words of Nehemiah the son of Hacaliah.\n";
    let en_ust_meta = serde_json::json!({
        "format": "scripture burrito",
        "meta": { "version": "1.0.0", "category": "source", "generator": { "softwareName": "test", "softwareVersion": "1" }, "defaultLocale": "en", "dateCreated": "2026-01-01T00:00:00Z" },
        "idServers": { "dcs": { "id": "https://git.door43.org" } },
        "identification": {
            "primary": {
                "dcs": {
                    "unfoldingWord/en_ust": {
                        "revision": "0000000000000000000000000000000000000000",
                        "timestamp": "2026-01-01T00:00:00Z"
                    }
                }
            },
            "name": { "en": "unfoldingWord Simplified Text" },
            "abbreviation": { "en": "UST" }
        },
        "languages": [{ "tag": "en", "name": { "en": "English" }, "scriptDirection": "ltr" }],
        "type": {
            "flavorType": {
                "name": "scripture",
                "flavor": { "name": "textTranslation", "projectType": "standard" }
            }
        },
        "ingredients": {
            "ingredients/NEH.usfm": {
                "checksum": { "md5": tc_core::Md5::of(neh_usfm).to_hex() },
                "mimeType": "text/plain",
                "size": neh_usfm.len(),
                "scope": { "NEH": [] }
            }
        }
    });
    fake.add_repo(RepoSeed {
        owner: "unfoldingWord".into(),
        name: "en_ust".into(),
        subject: "Simplified Text".into(),
        language: "en".into(),
        topics: vec!["tc-ready".into()],
        private: false,
        commits: vec![CommitSeed {
            message: "Release v89".into(),
            files: vec![
                SeedFile::regular(
                    "metadata.json",
                    serde_json::to_vec_pretty(&en_ust_meta).unwrap(),
                ),
                SeedFile::regular("ingredients/NEH.usfm", neh_usfm.to_vec()),
            ],
            tag: Some("v89".into()),
            release: Some(ReleaseKind::Published),
        }],
    })
    .await
    .unwrap();
    let en_ust = release_pin(&fake, "en_ust", "v89", "scripture/textTranslation").await;
    let es_gst = ResourcePin::new(
        "git.door43.org/es-419_gl/es-419_gst".parse().unwrap(),
        "b".repeat(40).parse().unwrap(),
    )
    .with_version("v10".parse().unwrap())
    .with_flavor("scripture/textTranslation")
    .with_books(BookCoverage::Books(vec![BookId::Ezra]));

    let pins = ProjectPins {
        primary: Some(
            LanguageSet::new(GatewayLanguage {
                language: "es-419".to_owned(),
                owner: "es-419_gl".parse().unwrap(),
            })
            .with(SetSlot::SimplifiedText, es_gst.clone()),
        ),
        fallback: Some(
            LanguageSet::new(GatewayLanguage {
                language: "en".to_owned(),
                owner: "unfoldingWord".parse().unwrap(),
            })
            .with(SetSlot::SimplifiedText, en_ust.clone()),
        ),
        extra_scripture: vec![ScripturePane {
            id: "gst".parse().unwrap(),
            pin: es_gst.clone(),
        }],
        ..ProjectPins::default()
    };

    let fs = FaultFs::new();
    let hooks = Arc::<tc_store::Hooks>::default();
    let (backend, _watch) = backend_over(&fs, APP, FakePlatform::default(), hooks);
    let ezr_project_usfm =
        b"\\id EZR\n\\c 10\n\\p\n\\v 1 Ezra 10:1.\n\\c 11\n\\p\n\\v 1 Ezra 11:1.\n".to_vec();
    let mut records = sample_records(
        &BTreeMap::from([(BookId::Ezra, ezr_project_usfm)]),
        Some(tc_versification::StandardScheme::Lxx.json().as_bytes()),
    );
    for group in PinGroup::ALL {
        let value = pins
            .group_value(group)
            .unwrap_or_else(|e| panic!("group {group:?}: {e}"));
        records.push(Record::Pins { group, value });
    }
    let folder = backend
        .store()
        .create(&NewProject {
            name: "proj_xbook_fb".to_owned(),
            kind: ProjectKind::Bible,
            records,
            books: Vec::new(),
            texts: Vec::new(),
            stories: Vec::new(),
            carried: Vec::new(),
        })
        .unwrap();
    let pins_before = read_resources_json(&fs, &folder);

    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    install_single_book_bible(
        dir.path(),
        &es_gst,
        "es-419_gl/es-419_gst",
        "EZR",
        b"\\id EZR\n\\c 10\n\\p\n\\v 1 Ezra 10:1.\n",
    );

    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        config.door43 = fake.url().parse().unwrap();
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;
    ok(
        &t.app,
        &Set {
            request: rid(40),
            on: true,
        },
    )
    .await;
    let store = tc_resources::ResourceStore::open(
        dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER),
    )
    .unwrap();
    assert!(store.has_dcs(&es_gst));
    assert!(!store.has_dcs(&en_ust));

    let opened = ok(
        &t.app,
        &Open {
            request: rid(41),
            project: tc_api::ids::ProjectRef::parse("proj_xbook_fb").unwrap(),
            unit: Some(OpenUnit::Book(BookId::Ezra)),
        },
    )
    .await;
    let at = match ended(&t.app, opened).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("open proj_xbook_fb: {other:?}"),
    };

    let before = ok(
        &t.app,
        &Sources {
            at: at.clone(),
            book: BookId::Ezra,
            chapter: 11,
        },
    )
    .await;
    assert_eq!(before.source_book, BookId::Nehemiah);
    let pane = before.panes.iter().find(|p| p.id == "gst").unwrap();
    assert_eq!(pane.text, PaneText::NotInstalled);
    assert_eq!(pane.version.as_deref(), Some("v89"));
    assert_eq!(pane.abbreviation.as_deref(), Some("UST"));

    let job = ok(
        &t.app,
        &FetchPane {
            request: rid(42),
            at: at.clone(),
            target: PaneTarget::Pane {
                id: pane.id.clone(),
                book: before.source_book,
            },
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Finished)
    );
    assert!(store.has_dcs(&en_ust));
    assert_eq!(read_resources_json(&fs, &folder), pins_before);

    let after = ok(
        &t.app,
        &Sources {
            at,
            book: BookId::Ezra,
            chapter: 11,
        },
    )
    .await;
    assert_eq!(after.source_book, BookId::Nehemiah);
    let pane_after = after.panes.iter().find(|p| p.id == "ust").unwrap();
    match &pane_after.text {
        PaneText::Ready(chapter) => {
            let verse = chapter
                .verses
                .iter()
                .find(|v| v.key.as_str() == "1")
                .unwrap();
            assert!(
                verse
                    .text
                    .contains("The words of Nehemiah the son of Hacaliah."),
                "unexpected verse text: {}",
                verse.text
            );
        }
        other => panic!("expected Ready pane, got {other:?}"),
    }
}
