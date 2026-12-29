//! Choosing a gateway language when creating a Bible or OBS project (#1120).
//!
//! Covers:
//! - `INV-CREATE-GATEWAY-PINS-MATCH-CHANGE`: created projects write the same `Pins` records
//!   as a later gateway change (`apply_gateway_change` + `source_panes_for_gateway` +
//!   `backfill_coverage`), and Check shows the gateway's literal text.
//! - `INV-CREATE-GATEWAY-ATOMIC`: creating with an uninstalled gateway refuses with
//!   `CreateRefusal::GatewayNotDownloaded` and writes no project folder.
//! - `INV-CREATE-GATEWAY-OFFLINE-GATED`: `DownloadGateway` refuses with
//!   `ApiError::NeedsInternet(NetKind::Sources)` while the internet switch is off.
//! - `INV-DOWNLOAD-GATEWAY-COMPLETES-SUITE`: cancelled or failing gateway downloads never
//!   report success or mark an incomplete gateway as downloaded.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tc_api::check::{CheckListRef, CheckUnit, Item, Open as CheckOpen, Tool};
use tc_api::create::{AddBlankBooks, Bible, Details, Obs};
use tc_api::endpoint::NetKind;
use tc_api::home::{List, ProjectKind};
use tc_api::ids::{JobId, ProjectRef, Scope};
use tc_api::jobs::{Cancel, Get, JobOutcome, JobState};
use tc_api::net::Set as NetSet;
use tc_api::refusal::{CreateRefusal, Refusal};
use tc_api::resources::{DownloadGateway, Downloaded, GatewayRef, Gateways, GatewaysView};
use tc_api::session::{Open, OpenUnit};
use tc_api::shown::Direction;
use tc_api::{ApiError, Endpoint};
use tc_app::backend::memory::MemoryBackend;
use tc_app::backend::scenario::install_resources_into;
use tc_app::{App, FilesChoice, StoreChoice};
use tc_core::BookId;
use tc_door43_fake::{CommitSeed, FakeDoor43, Fault, FaultRule, ReleaseKind, RepoSeed, SeedFile};

use super::common::{Parts, TestApp, post, rid};
use super::scenario::scenario;
use crate::store_world::{StoreWorld, files, store_world};

fn indonesian_gateway() -> GatewayRef {
    GatewayRef {
        language: "id".to_owned(),
        owner: "bahtraku".to_owned(),
    }
}

fn id_details(name: &str) -> Details {
    Details {
        name: name.to_owned(),
        language_name: "Bahasa Indonesia".to_owned(),
        code: "id".to_owned(),
        door43_code: None,
        direction: Direction::Ltr,
        font: "Noto Sans (default)".to_owned(),
    }
}

#[allow(clippy::too_many_arguments, reason = "compact test metadata builder")]
fn burrito_metadata(
    owner: &str,
    name: &str,
    language: &str,
    autonym: &str,
    direction: &str,
    flavor_type: &str,
    flavor: &str,
    ingredient_path: &str,
    content: &[u8],
) -> Vec<u8> {
    let md5 = tc_journal::Md5::of(content).to_hex();
    let mut scope = serde_json::Map::new();
    let ingredient_scope =
        if ingredient_path.ends_with("TIT.tsv") || ingredient_path.ends_with("TIT.usfm") {
            scope.insert("TIT".into(), json!([]));
            json!({ "TIT": [] })
        } else {
            json!({})
        };
    let doc = json!({
        "format": "scripture burrito",
        "meta": {
            "version": "1.0.0",
            "category": "source",
            "generator": { "softwareName": "tc-door43-fake", "softwareVersion": "1.0" },
            "defaultLocale": "en",
            "dateCreated": "2026-01-01T00:00:00Z",
            "normalization": "NFC"
        },
        "idAuthorities": { "dcs": { "id": "https://git.door43.org" } },
        "identification": {
            "primary": {
                "dcs": {
                    format!("{owner}/{name}"): {
                        "revision": "0000000000000000000000000000000000000000",
                        "timestamp": "2026-01-01T00:00:00Z"
                    }
                }
            },
            "name": { "en": name }
        },
        "languages": [{ "tag": language, "name": { "en": autonym }, "scriptDirection": direction }],
        "type": {
            "flavorType": {
                "name": flavor_type,
                "flavor": { "name": flavor },
                "currentScope": scope
            }
        },
        "ingredients": {
            ingredient_path: {
                "checksum": { "md5": md5 },
                "mimeType": "text/plain",
                "size": content.len(),
                "scope": ingredient_scope
            }
        },
        "copyright": { "licenses": [{ "ingredient": "LICENSE.md" }] }
    });
    serde_json::to_vec(&doc).unwrap()
}

#[allow(clippy::too_many_arguments, reason = "compact test repo builder")]
async fn add_repo(
    fake: &FakeDoor43,
    owner: &str,
    name: &str,
    lang: &str,
    autonym: &str,
    subject: &str,
    flavor_type: &str,
    flavor: &str,
    ingredient_path: &str,
    content: &[u8],
) {
    let meta = burrito_metadata(
        owner,
        name,
        lang,
        autonym,
        "ltr",
        flavor_type,
        flavor,
        ingredient_path,
        content,
    );
    fake.add_repo(RepoSeed {
        owner: owner.to_owned(),
        name: name.to_owned(),
        subject: subject.to_owned(),
        language: lang.to_owned(),
        topics: vec!["tc-ready".to_owned()],
        private: false,
        commits: vec![CommitSeed {
            message: "Release v1.0".to_owned(),
            files: vec![
                SeedFile::regular("metadata.json", meta),
                SeedFile::regular(ingredient_path, content.to_vec()),
            ],
            tag: Some("v1.0".to_owned()),
            release: Some(ReleaseKind::Published),
        }],
    })
    .await
    .unwrap();
}

const INDONESIAN_TITUS: &str =
    "\\id TIT\n\\c 1\n\\p\n\\v 1 Paulus, hamba Allah dan rasul Yesus Kristus.\n";
const INDONESIAN_OBS_01: &str = "# 1. Penciptaan\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nPada mulanya Allah menciptakan langit dan bumi.\n\n_Sebuah cerita Alkitab dari: Kejadian 1-2_\n";

async fn seed_indonesian_bible(fake: &FakeDoor43) {
    let tn = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tabc1\t\trc://*/ta/man/translate/figs-metaphor\tPaulus\t1\tCatatan Titus\n";
    let twl = b"Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n1:1\txyz1\tkeyterm\t\t1\trc://*/tw/dict/bible/kt/god\n";
    let md = b"# Allah\nDefinisi\n";
    add_repo(
        fake,
        "bahtraku",
        "id_tn",
        "id",
        "Bahasa Indonesia",
        "TSV Translation Notes",
        "parascriptural",
        "x-bcvnotes",
        "ingredients/TIT.tsv",
        tn,
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_twl",
        "id",
        "Bahasa Indonesia",
        "TSV Translation Words Links",
        "parascriptural",
        "x-bcvarticles",
        "ingredients/TIT.tsv",
        twl,
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_tw",
        "id",
        "Bahasa Indonesia",
        "Translation Words",
        "peripheral",
        "x-peripheralArticles",
        "ingredients/bible/kt/god.md",
        md,
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_ta",
        "id",
        "Bahasa Indonesia",
        "Translation Academy",
        "peripheral",
        "x-peripheralArticles",
        "ingredients/translate/intro/01.md",
        md,
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_ult",
        "id",
        "Bahasa Indonesia",
        "Aligned Bible",
        "scripture",
        "textTranslation",
        "ingredients/TIT.usfm",
        INDONESIAN_TITUS.as_bytes(),
    )
    .await;
}

async fn seed_indonesian_obs(fake: &FakeDoor43) {
    let obs_tn = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tobs1\t\t\t\t0\tCatatan OBS\n";
    let obs_twl = b"Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n1:1\tobs2\tkeyterm\t\t1\trc://*/tw/dict/bible/kt/god\n";
    add_repo(
        fake,
        "bahtraku",
        "id_obs",
        "id",
        "Bahasa Indonesia",
        "Open Bible Stories",
        "gloss",
        "textStories",
        "ingredients/content/01.md",
        INDONESIAN_OBS_01.as_bytes(),
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_obs-tn",
        "id",
        "Bahasa Indonesia",
        "TSV OBS Translation Notes",
        "peripheral",
        "x-obsnotes",
        "ingredients/OBS.tsv",
        obs_tn,
    )
    .await;
    add_repo(
        fake,
        "bahtraku",
        "id_obs-twl",
        "id",
        "Bahasa Indonesia",
        "TSV OBS Translation Words Links",
        "parascriptural",
        "x-bcvarticles",
        "ingredients/OBS.tsv",
        obs_twl,
    )
    .await;
}

async fn start_store_app(dir: &Path, fake: &FakeDoor43) -> (TestApp, StoreWorld) {
    let state = scenario("sample");
    let app_data = dir.join("app-data");
    install_resources_into(&app_data, &state.resources().unwrap()).unwrap();
    let world = store_world();
    let store = world.store();
    let url = fake.url().to_owned();
    let t = TestApp::start_with(dir, &Parts::new(), |config, deps| {
        deps.store = StoreChoice::Given(store);
        deps.files = FilesChoice::OnDisk;
        config.door43 = url.parse().unwrap();
    })
    .await;
    (t, world)
}

async fn start_mem_app(dir: &Path, fake: &FakeDoor43) -> TestApp {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let app_data = dir.join("app-data");
    install_resources_into(&app_data, &state.resources().unwrap()).unwrap();
    let url = fake.url().to_owned();
    TestApp::start_with(dir, &Parts::new(), |config, deps| {
        deps.store = StoreChoice::Given(Arc::new(backend));
        deps.files = FilesChoice::OnDisk;
        config.door43 = url.parse().unwrap();
    })
    .await
}

async fn ok<E: Endpoint>(app: &App, req: &E) -> E::Ok {
    post(app, req)
        .await
        .unwrap_or_else(|e| panic!("{} failed: {e:?}", E::PATH))
}

async fn set_internet(app: &App, on: bool, id: u8) {
    ok(
        app,
        &NetSet {
            request: rid(id),
            on,
        },
    )
    .await;
}

async fn wait_job(app: &App, job: JobId) -> JobState {
    for _ in 0..400 {
        let view = ok(app, &Get { job }).await.expect("job exists");
        match view.state {
            JobState::Queued | JobState::Running(_) | JobState::Cancelling => {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            done => return done,
        }
    }
    panic!("job {job:?} did not finish");
}

async fn open_project(app: &App, project: &ProjectRef) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(99),
            project: project.clone(),
            unit: Some(OpenUnit::Book(BookId::Titus)),
        },
    )
    .await;
    match wait_job(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("unexpected open end: {other:?}"),
    }
}

fn read_pins(world: &StoreWorld, project: &ProjectRef) -> serde_json::Value {
    let map = files(&world.fs, &world.folder(project));
    serde_json::from_slice(
        map.get("ingredients/checking/resources.json")
            .expect("resources.json exists"),
    )
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_bible_with_indonesian_gateway_downloads_and_writes_gateway_pins() {
    let fake = FakeDoor43::start().await.unwrap();
    seed_indonesian_bible(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (t, world) = start_store_app(dir.path(), &fake).await;
    set_internet(&t.app, true, 1).await;

    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(2),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    assert_eq!(
        wait_job(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );

    let created = ok(
        &t.app,
        &Bible {
            request: rid(3),
            details: id_details("Alkitab Indonesia"),
            versification: "eng".to_owned(),
            files: Vec::new(),
            burrito: None,
            gateway: Some(indonesian_gateway()),
        },
    )
    .await;
    ok(
        &t.app,
        &AddBlankBooks {
            request: rid(4),
            project: created.project.clone(),
            books: vec![BookId::Titus],
        },
    )
    .await;

    let pins = read_pins(&world, &created.project);
    assert_eq!(
        pins["languageSets"]["primary"]["gatewayLanguage"],
        json!({ "languageId": "id", "owner": "bahtraku" }),
        "INV-CREATE-GATEWAY-PINS-MATCH-CHANGE"
    );
    assert_eq!(
        pins["languageSets"]["fallback"]["gatewayLanguage"],
        json!({ "languageId": "en", "owner": "unfoldingWord" }),
        "INV-CREATE-GATEWAY-PINS-MATCH-CHANGE"
    );
    let extra = pins["extraScripture"].as_array().unwrap();
    assert!(
        extra
            .iter()
            .any(|p| p["repoPath"] == "git.door43.org/bahtraku/id_ult"),
        "expected id_ult in extraScripture, got {extra:?}"
    );

    let at = open_project(&t.app, &created.project).await;
    let list = CheckListRef {
        tool: Tool::TranslationNotes,
        unit: CheckUnit::Book(BookId::Titus),
    };
    let opened = ok(
        &t.app,
        &CheckOpen {
            at: at.clone(),
            list,
            since: None,
        },
    )
    .await;
    assert!(
        matches!(opened.rows, tc_api::check::RailRows::Full(ref rows) if !rows.is_empty()),
        "expected Titus notes from id_tn: {opened:?}"
    );
    let item = ok(&t.app, &Item { at, list, index: 0 }).await;
    let gw_text = format!("{:?}", item.sources);
    assert!(
        gw_text.contains("Paulus, hamba Allah"),
        "expected Indonesian literal text in Check item, got {gw_text}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_obs_with_indonesian_gateway_downloads_and_writes_obs_pins() {
    let fake = FakeDoor43::start().await.unwrap();
    seed_indonesian_bible(&fake).await;
    seed_indonesian_obs(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (t, world) = start_store_app(dir.path(), &fake).await;
    set_internet(&t.app, true, 1).await;

    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(2),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Stories,
        },
    )
    .await;
    assert_eq!(
        wait_job(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );

    let created = ok(
        &t.app,
        &Obs {
            request: rid(3),
            details: id_details("Cerita Alkitab"),
            files: Vec::new(),
            gateway: Some(indonesian_gateway()),
        },
    )
    .await;

    let pins = read_pins(&world, &created.project);
    let primary = &pins["languageSets"]["primary"];
    assert_eq!(
        primary["gatewayLanguage"],
        json!({ "languageId": "id", "owner": "bahtraku" })
    );
    for slot in [
        "obs",
        "obs-tn",
        "obs-twl",
        "translationWords",
        "translationAcademy",
    ] {
        assert!(
            primary[slot]["repoPath"]
                .as_str()
                .is_some_and(|p| p.starts_with("git.door43.org/bahtraku/")),
            "expected bahtraku pin for OBS slot {slot}: {primary}"
        );
    }
    assert_eq!(
        pins["languageSets"]["fallback"]["gatewayLanguage"],
        json!({ "languageId": "en", "owner": "unfoldingWord" })
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_refuses_uninstalled_gateway_and_leaves_no_project() {
    let fake = FakeDoor43::start().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (t, world) = start_store_app(dir.path(), &fake).await;

    let err = post(
        &t.app,
        &Bible {
            request: rid(10),
            details: id_details("Should Not Exist"),
            versification: "eng".to_owned(),
            files: Vec::new(),
            burrito: None,
            gateway: Some(indonesian_gateway()),
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            err,
            ApiError::Refused(Refusal::Create(CreateRefusal::GatewayNotDownloaded { .. }))
        ),
        "INV-CREATE-GATEWAY-ATOMIC: expected GatewayNotDownloaded, got {err:?}"
    );
    let listed = ok(&t.app, &List {}).await;
    let nonexistent = ProjectRef::parse("should_not_exist").unwrap();
    assert!(
        listed.cards.iter().all(|c| c.project != nonexistent),
        "no project should be created: {:?}",
        listed.cards
    );
    assert!(
        files(&world.fs, &world.folder(&nonexistent)).is_empty(),
        "INV-CREATE-GATEWAY-ATOMIC: no folder written"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn download_gateway_offline_refuses_needs_internet() {
    let fake = FakeDoor43::start().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let t = start_mem_app(dir.path(), &fake).await;

    let err = post(
        &t.app,
        &DownloadGateway {
            request: rid(11),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::NeedsInternet(NetKind::Sources),
        "INV-CREATE-GATEWAY-OFFLINE-GATED"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_or_failed_download_gateway_completes_nothing() {
    let fake = FakeDoor43::start().await.unwrap();
    seed_indonesian_bible(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_mem_app(dir.path(), &fake).await;
    set_internet(&t.app, true, 1).await;

    // 1. Cancelled while held at Door43.
    fake.inject(FaultRule {
        method: Some("GET".to_owned()),
        path_prefix: "/bahtraku/".to_owned(),
        query_holds: None,
        times: Some(1),
        skip: 0,
        fault: Fault::Hold,
    });
    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(20),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    for _ in 0..100 {
        if fake.held() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        fake.held() > 0,
        "expected held request for /bahtraku/; requests={:?}; job={:?}",
        fake.requests()
            .iter()
            .map(|r| format!("{} {}", r.method, r.path))
            .collect::<Vec<_>>(),
        ok(&t.app, &Get { job }).await
    );
    ok(
        &t.app,
        &Cancel {
            request: rid(21),
            job,
        },
    )
    .await;
    let end = wait_job(&t.app, job).await;
    fake.release_held();
    assert_eq!(
        end,
        JobState::Cancelled,
        "INV-DOWNLOAD-GATEWAY-COMPLETES-SUITE"
    );
    let view: GatewaysView = ok(
        &t.app,
        &Gateways {
            kind: Some(ProjectKind::Bible),
        },
    )
    .await;
    let id_item = view
        .gateways
        .iter()
        .find(|g| g.package.gateway == indonesian_gateway())
        .unwrap();
    assert!(
        !id_item.downloaded,
        "cancelled download must not mark downloaded"
    );

    // 2. Failed repository download.
    fake.inject(FaultRule {
        method: Some("GET".to_owned()),
        path_prefix: "/bahtraku/".to_owned(),
        query_holds: None,
        times: None,
        skip: 0,
        fault: Fault::Status {
            status: 500,
            message: "boom".to_owned(),
        },
    });
    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(22),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    let end = wait_job(&t.app, job).await;
    assert!(
        matches!(end, JobState::Failed(_)),
        "INV-DOWNLOAD-GATEWAY-COMPLETES-SUITE: expected Failed, got {end:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gateways_endpoint_reports_downloaded_per_project_kind() {
    let fake = FakeDoor43::start().await.unwrap();
    seed_indonesian_bible(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_mem_app(dir.path(), &fake).await;
    set_internet(&t.app, true, 1).await;

    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(30),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    assert_eq!(
        wait_job(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );

    let bible_view: GatewaysView = ok(
        &t.app,
        &Gateways {
            kind: Some(ProjectKind::Bible),
        },
    )
    .await;
    let obs_view: GatewaysView = ok(
        &t.app,
        &Gateways {
            kind: Some(ProjectKind::Stories),
        },
    )
    .await;
    let find = |view: &GatewaysView| {
        view.gateways
            .iter()
            .find(|g| g.package.gateway == indonesian_gateway())
            .unwrap()
            .downloaded
    };
    assert!(find(&bible_view), "Bible package is downloaded");
    assert!(!find(&obs_view), "OBS package is not downloaded");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_literal_bible_keeps_gateway_not_downloaded_until_retry_succeeds() {
    let fake = FakeDoor43::start().await.unwrap();
    seed_indonesian_bible(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (t, world) = start_store_app(dir.path(), &fake).await;
    set_internet(&t.app, true, 1).await;

    // Fail the literal Bible fetch once; required helps must not land ahead of it and mark the
    // gateway downloaded before `id_ult` succeeds.
    fake.inject(FaultRule {
        method: Some("GET".to_owned()),
        path_prefix: "/bahtraku/id_ult/".to_owned(),
        query_holds: None,
        times: Some(1),
        skip: 0,
        fault: Fault::Status {
            status: 500,
            message: "boom".to_owned(),
        },
    });
    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(40),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    assert!(
        matches!(wait_job(&t.app, job).await, JobState::Failed(_)),
        "failed id_ult must fail DownloadGateway"
    );
    let view: GatewaysView = ok(
        &t.app,
        &Gateways {
            kind: Some(ProjectKind::Bible),
        },
    )
    .await;
    let id_item = view
        .gateways
        .iter()
        .find(|g| g.package.gateway == indonesian_gateway())
        .unwrap();
    assert!(
        !id_item.downloaded,
        "gateway must not report downloaded when id_ult failed"
    );

    // Retry succeeds and writes id_ult in extraScripture.
    let job = ok(
        &t.app,
        &DownloadGateway {
            request: rid(41),
            gateway: indonesian_gateway(),
            kind: ProjectKind::Bible,
        },
    )
    .await;
    assert_eq!(
        wait_job(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );
    let created = ok(
        &t.app,
        &Bible {
            request: rid(42),
            details: id_details("Alkitab Retry"),
            versification: "eng".to_owned(),
            files: Vec::new(),
            burrito: None,
            gateway: Some(indonesian_gateway()),
        },
    )
    .await;
    ok(
        &t.app,
        &AddBlankBooks {
            request: rid(43),
            project: created.project.clone(),
            books: vec![BookId::Titus],
        },
    )
    .await;
    let pins = read_pins(&world, &created.project);
    let extra = pins["extraScripture"].as_array().unwrap();
    assert!(
        extra
            .iter()
            .any(|p| p["repoPath"] == "git.door43.org/bahtraku/id_ult"),
        "expected id_ult in extraScripture after retry, got {extra:?}"
    );
}
