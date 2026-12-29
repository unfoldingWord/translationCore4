//! Dynamic gateway languages (issue #1119):
//! - Floor of 18 built-in + build-time `gateways.json` + last refresh in `catalog.json` + local
//!   installs, working offline with zero Door43 requests.
//! - Discovers owners publishing released `stage=prod` tN, tW, and tA (ignoring owners missing
//!   any of the three), with autonym and script direction from the catalog.
//! - Downloaded languages dropped by Door43 stay in the list; non-downloaded dropouts leave.
//! - Each row marks whether it is downloaded.
//! - Downloads send no catalog search; failed/cancelled refreshes keep the prior list;
//!   concurrent identical refreshes join into one request.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tc_api::ApiError;
use tc_api::endpoint::NetKind;
use tc_api::ids::{JobId, Scope};
use tc_api::jobs::{JobOutcome, JobState};
use tc_api::net::Set;
use tc_api::resources::{
    Catalog, Download, Downloaded, FromInstalls, GatewayRef, Gateways, GatewaysView, PlanGateway,
    RefreshGateways, Sources, SourcesView,
};
use tc_api::session::{Open, OpenUnit};
use tc_api::settings::{SettingsView, ViewFromHome};
use tc_api::shown::Direction;
use tc_api::{Endpoint, Reply};
use tc_app::backend::memory::MemoryBackend;
use tc_app::backend::scenario::install_resources_into;
use tc_app::{App, FilesChoice, StoreChoice};
use tc_core::BookId;
use tc_door43_fake::{CommitSeed, FakeDoor43, Fault, FaultRule, ReleaseKind, RepoSeed, SeedFile};

use super::common::{Parts, TestApp, folder, rid, until};
use super::scenario::scenario;

const SAMPLE: &str = "sample_burrito";
const CATALOG_SEARCH: &str = "/api/v1/catalog/search";

async fn ok<E: Endpoint>(app: &App, req: &E) -> E::Ok {
    match app.request(req).await.unwrap() {
        Reply::Ok(ok) => ok,
        Reply::Err(e) => panic!("{}: {e:?}", E::PATH),
    }
}

async fn err<E: Endpoint>(app: &App, req: &E) -> ApiError
where
    E::Ok: std::fmt::Debug,
{
    match app.request(req).await.unwrap() {
        Reply::Ok(ok) => panic!("{}: {ok:?}", E::PATH),
        Reply::Err(e) => e,
    }
}

async fn ended(app: &App, job: JobId) -> JobState {
    let mut watch = app.jobs().watch(job).unwrap();
    tokio::time::timeout(Duration::from_secs(60), async {
        watch
            .wait_for(tc_app::jobs::JobRegistry::is_ended)
            .await
            .unwrap()
            .clone()
    })
    .await
    .expect("hung: the job ends")
}

async fn set_internet(app: &App, on: bool, id: u8) {
    ok(
        app,
        &Set {
            request: rid(id),
            on,
        },
    )
    .await;
}

async fn open_sample(app: &App) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(40),
            project: folder(SAMPLE),
            unit: Some(OpenUnit::Book(BookId::Titus)),
        },
    )
    .await;
    match ended(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("{other:?}"),
    }
}

fn catalog_requests(fake: &FakeDoor43) -> Vec<tc_door43_fake::RecordedRequest> {
    fake.requests()
        .into_iter()
        .filter(|r| r.path == CATALOG_SEARCH)
        .collect()
}

#[allow(clippy::too_many_arguments, reason = "compact test metadata builder")]
fn helps_metadata(
    owner: &str,
    name: &str,
    language: &str,
    autonym: &str,
    direction: &str,
    flavor_type: &str,
    flavor: &str,
    ingredient_path: &str,
    bytes: &[u8],
) -> Vec<u8> {
    let mut ingredients = serde_json::Map::new();
    let mut scope = serde_json::Map::new();
    if ingredient_path.ends_with("TIT.tsv") {
        scope.insert("TIT".to_owned(), serde_json::json!([]));
    }
    let mut entry = serde_json::Map::new();
    entry.insert(
        "checksum".to_owned(),
        serde_json::json!({ "md5": tc_journal::Md5::of(bytes).to_hex() }),
    );
    entry.insert(
        "mimeType".to_owned(),
        serde_json::json!("text/tab-separated-values"),
    );
    entry.insert("size".to_owned(), serde_json::json!(bytes.len()));
    if !scope.is_empty() {
        entry.insert("scope".to_owned(), serde_json::Value::Object(scope));
    }
    ingredients.insert(ingredient_path.to_owned(), serde_json::Value::Object(entry));
    serde_json::to_vec(&serde_json::json!({
        "format": "scripture burrito",
        "meta": {
            "version": "1.0.0",
            "category": "source",
            "generator": { "softwareName": "test", "softwareVersion": "1" },
            "defaultLocale": language,
            "dateCreated": "2026-01-01T00:00:00Z",
            "normalization": "NFC",
            "comments": []
        },
        "idAuthorities": {
            "dcs": { "id": "https://git.door43.org", "name": { "en": "DCS" } }
        },
        "identification": {
            "name": { "en": name },
            "abbreviation": { "en": name },
            "primary": { "dcs": { format!("{owner}/{name}"): { "revision": "v1", "timestamp": "2026-01-01T00:00:00Z" } } }
        },
        "languages": [{ "tag": language, "name": { language: autonym }, "scriptDirection": direction }],
        "type": {
            "flavorType": {
                "name": flavor_type,
                "flavor": { "name": flavor }
            }
        },
        "confidential": false,
        "agencies": [],
        "targetAreas": [],
        "localizedNames": {},
        "ingredients": ingredients,
        "copyright": { "shortStatements": [] }
    }))
    .unwrap()
}

#[allow(clippy::too_many_arguments, reason = "compact test repo builder")]
async fn add_helps_repo(
    fake: &FakeDoor43,
    owner: &str,
    name: &str,
    language: &str,
    autonym: &str,
    direction: &str,
    subject: &str,
    flavor_type: &str,
    flavor: &str,
    ingredient_path: &str,
    content: &[u8],
    tag: &str,
    kind: ReleaseKind,
) {
    let meta = helps_metadata(
        owner,
        name,
        language,
        autonym,
        direction,
        flavor_type,
        flavor,
        ingredient_path,
        content,
    );
    fake.add_repo(RepoSeed {
        owner: owner.to_owned(),
        name: name.to_owned(),
        subject: subject.to_owned(),
        language: language.to_owned(),
        topics: vec!["tc-ready".to_owned()],
        private: false,
        commits: vec![CommitSeed {
            message: format!("Release {tag}"),
            files: vec![
                SeedFile::regular("metadata.json", meta),
                SeedFile::regular(ingredient_path, content.to_vec()),
            ],
            tag: Some(tag.to_owned()),
            release: Some(kind),
        }],
    })
    .await
    .unwrap();
}

async fn add_complete_gateway(
    fake: &FakeDoor43,
    owner: &str,
    lang: &str,
    autonym: &str,
    direction: &str,
    tag: &str,
) {
    let tsv = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tabc1\t\t\t\t0\tTest note\n";
    let twl = b"Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n1:1\txyz1\tkeyterm\t\t1\trc://*/tw/dict/bible/kt/god\n";
    let md = b"# Term\nDefinition\n";
    add_helps_repo(
        fake,
        owner,
        &format!("{lang}_tn"),
        lang,
        autonym,
        direction,
        "TSV Translation Notes",
        "parascriptural",
        "x-bcvnotes",
        "ingredients/TIT.tsv",
        tsv,
        tag,
        ReleaseKind::Published,
    )
    .await;
    add_helps_repo(
        fake,
        owner,
        &format!("{lang}_tw"),
        lang,
        autonym,
        direction,
        "Translation Words",
        "peripheral",
        "x-peripheralArticles",
        "ingredients/bible/kt/god.md",
        md,
        tag,
        ReleaseKind::Published,
    )
    .await;
    add_helps_repo(
        fake,
        owner,
        &format!("{lang}_ta"),
        lang,
        autonym,
        direction,
        "Translation Academy",
        "peripheral",
        "x-peripheralArticles",
        "ingredients/translate/intro/01.md",
        md,
        tag,
        ReleaseKind::Published,
    )
    .await;
    add_helps_repo(
        fake,
        owner,
        &format!("{lang}_twl"),
        lang,
        autonym,
        direction,
        "TSV Translation Words Links",
        "parascriptural",
        "x-bcvarticles",
        "ingredients/TIT.tsv",
        twl,
        tag,
        ReleaseKind::Published,
    )
    .await;
}

async fn start_app(
    dir: &Path,
    fake: Option<&FakeDoor43>,
    bundle: Option<std::path::PathBuf>,
    on_disk: bool,
) -> TestApp {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let app_data = dir.join("app-data");
    if !app_data.join("resources").exists() {
        install_resources_into(&app_data, &state.resources().unwrap()).unwrap();
    }
    let url = fake.map(|f| f.url().to_owned());
    TestApp::start_with(dir, &Parts::new(), |config, deps| {
        deps.store = StoreChoice::Given(Arc::new(backend));
        if on_disk {
            deps.files = FilesChoice::OnDisk;
        }
        if let Some(url) = url {
            config.door43 = url.parse().unwrap();
        }
        config.bundle = bundle;
    })
    .await
}

fn find_gw<'a>(
    view: &'a GatewaysView,
    language: &str,
    owner: &str,
) -> Option<&'a tc_api::resources::GatewayListItem> {
    view.gateways
        .iter()
        .find(|g| g.package.gateway.language == language && g.package.gateway.owner == owner)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discovers_new_rtl_gateway_ignores_incomplete_and_uses_it_end_to_end() {
    let fake = FakeDoor43::start().await.unwrap();
    add_complete_gateway(&fake, "NewRtlOrg", "sd-test", "سنڌي ٽيسٽ", "rtl", "v2.0").await;
    // Owner missing tA must not appear.
    let tsv = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tabc1\t\t\t\t0\tNote\n";
    let md = b"# Term\n";
    add_helps_repo(
        &fake,
        "IncompleteOrg",
        "zz_tn",
        "zz",
        "Incomplete",
        "ltr",
        "TSV Translation Notes",
        "parascriptural",
        "x-bcvnotes",
        "ingredients/TIT.tsv",
        tsv,
        "v1",
        ReleaseKind::Published,
    )
    .await;
    add_helps_repo(
        &fake,
        "IncompleteOrg",
        "zz_tw",
        "zz",
        "Incomplete",
        "ltr",
        "Translation Words",
        "peripheral",
        "x-peripheralArticles",
        "ingredients/bible/kt/god.md",
        md,
        "v1",
        ReleaseKind::Published,
    )
    .await;

    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), Some(&fake), None, true).await;
    let at = open_sample(&t.app).await;

    // Offline before any refresh: only the 18 built-in floor entries, 0 catalog requests.
    let initial: GatewaysView = ok(&t.app, &Gateways { kind: None }).await;
    assert_eq!(initial.gateways.len(), 18);
    assert!(find_gw(&initial, "sd-test", "NewRtlOrg").is_none());
    assert!(find_gw(&initial, "en", "unfoldingWord").unwrap().downloaded);
    assert!(catalog_requests(&fake).is_empty());

    // Online refresh discovers the new RTL gateway and excludes IncompleteOrg.
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    let refreshed: GatewaysView = ok(&t.app, &RefreshGateways { kind: None }).await;
    assert!(find_gw(&refreshed, "zz", "IncompleteOrg").is_none());
    let sd = find_gw(&refreshed, "sd-test", "NewRtlOrg").expect("discovered sd-test");
    assert_eq!(sd.package.autonym, "سنڌي ٽيسٽ");
    assert_eq!(sd.package.direction, Direction::Rtl);
    assert!(!sd.downloaded);

    // Sources lists it too with downloaded=false, and can inspect its catalog and download it.
    let sources: SourcesView = ok(&t.app, &Sources { at: at.clone() }).await;
    let sd_src = sources
        .gateways
        .iter()
        .find(|g| g.package.gateway.language == "sd-test")
        .expect("sd-test in sources");
    assert!(!sd_src.downloaded);

    let gw_ref = GatewayRef {
        language: "sd-test".to_owned(),
        owner: "NewRtlOrg".to_owned(),
    };
    let catalog = ok(
        &t.app,
        &Catalog {
            at: at.clone(),
            gateway: gw_ref.clone(),
            book: BookId::Titus,
        },
    )
    .await;
    let repos: Vec<String> = catalog.rows.into_iter().map(|r| r.repo).collect();
    assert!(repos.contains(&"sd-test_tn".to_owned()), "{repos:?}");

    fake.clear_requests();
    let job = ok(
        &t.app,
        &Download {
            request: rid(50),
            at: at.clone(),
            gateway: gw_ref.clone(),
            book: BookId::Titus,
            repos: vec![
                "sd-test_tn".to_owned(),
                "sd-test_tw".to_owned(),
                "sd-test_ta".to_owned(),
                "sd-test_twl".to_owned(),
            ],
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );
    // Download must NOT send a catalog search (#1224 rule).
    assert!(
        catalog_requests(&fake).is_empty(),
        "download must not trigger a catalog refresh"
    );

    // Now sd-test is marked downloaded in both Gateways and Sources, and appears in Settings.
    let after_dl: GatewaysView = ok(&t.app, &Gateways { kind: None }).await;
    assert!(
        find_gw(&after_dl, "sd-test", "NewRtlOrg")
            .unwrap()
            .downloaded
    );
    let settings: SettingsView = ok(
        &t.app,
        &ViewFromHome {
            project: folder(SAMPLE),
        },
    )
    .await;
    match settings.gateway.options {
        FromInstalls::Listed(options) => assert!(
            options
                .iter()
                .any(|o| o.gateway.language == "sd-test" && o.gateway.owner == "NewRtlOrg"),
            "downloaded dynamic gateway must show in Project Settings: {options:?}"
        ),
        FromInstalls::Failed { reason } => panic!("options failed: {reason}"),
    }
    let plan_job = ok(
        &t.app,
        &PlanGateway {
            request: rid(51),
            at: at.clone(),
            gateway: gw_ref,
        },
    )
    .await;
    match ended(&t.app, plan_job).await {
        JobState::Done(JobOutcome::PlanReady(_)) => {}
        other => panic!("expected PlanReady for dynamic gateway, got {other:?}"),
    }

    // Restart offline: refreshed list persists in catalog.json with 0 network requests.
    t.app.quit().await;
    fake.clear_requests();
    let restarted = start_app(dir.path(), Some(&fake), None, true).await;
    let offline_view: GatewaysView = ok(&restarted.app, &Gateways { kind: None }).await;
    assert!(
        find_gw(&offline_view, "sd-test", "NewRtlOrg")
            .unwrap()
            .downloaded
    );
    assert!(catalog_requests(&fake).is_empty());
    restarted.app.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn downloaded_dropout_stays_and_non_downloaded_dropout_leaves() {
    let fake_with = FakeDoor43::start().await.unwrap();
    add_complete_gateway(&fake_with, "KeepOrg", "kp-test", "Kept Lang", "ltr", "v1").await;
    add_complete_gateway(&fake_with, "DropOrg", "dp-test", "Drop Lang", "ltr", "v1").await;

    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), Some(&fake_with), None, true).await;
    let at = open_sample(&t.app).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    let first: GatewaysView = ok(&t.app, &RefreshGateways { kind: None }).await;
    assert!(find_gw(&first, "kp-test", "KeepOrg").is_some());
    assert!(find_gw(&first, "dp-test", "DropOrg").is_some());

    // Download kp-test through the real Download job so it is installed on disk.
    let job = ok(
        &t.app,
        &Download {
            request: rid(52),
            at,
            gateway: GatewayRef {
                language: "kp-test".to_owned(),
                owner: "KeepOrg".to_owned(),
            },
            book: BookId::Titus,
            repos: vec![
                "kp-test_tn".to_owned(),
                "kp-test_tw".to_owned(),
                "kp-test_ta".to_owned(),
                "kp-test_twl".to_owned(),
            ],
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );
    t.app.quit().await;

    // Restart against a Door43 catalog that still publishes another gateway, while both
    // kp-test and dp-test have dropped out.
    let fake_other = FakeDoor43::start().await.unwrap();
    add_complete_gateway(
        &fake_other,
        "OtherOrg",
        "ot-test",
        "Other Lang",
        "ltr",
        "v1",
    )
    .await;
    let t2 = start_app(dir.path(), Some(&fake_other), None, true).await;
    set_internet(&t2.app, true, 2).await;
    t2.app.catalog().wait_idle().await;
    let second: GatewaysView = ok(&t2.app, &RefreshGateways { kind: None }).await;
    let kept = find_gw(&second, "kp-test", "KeepOrg").expect("downloaded dropout must stay");
    assert!(kept.downloaded);
    assert_eq!(kept.package.autonym, "Kept Lang");
    assert!(
        find_gw(&second, "dp-test", "DropOrg").is_none(),
        "non-downloaded dropout must leave"
    );
    assert!(find_gw(&second, "ot-test", "OtherOrg").is_some());
    t2.app.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bundled_gateways_file_loads_offline_without_network() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("bundle");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::write(
        bundle.join("gateways.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "gateways": [{
                "language": "sw",
                "owner": "BuildOrg",
                "name": "",
                "autonym": "Kiswahili",
                "direction": "ltr",
                "hasTwl": true,
                "seenTn": "v5",
                "seenTw": "v6",
                "seenTa": "v7"
            }]
        })
        .to_string(),
    )
    .unwrap();
    let fake = FakeDoor43::start().await.unwrap();
    let t = start_app(dir.path(), Some(&fake), Some(bundle), false).await;
    let view: GatewaysView = ok(&t.app, &Gateways { kind: None }).await;
    assert_eq!(view.gateways.len(), 19);
    let sw = find_gw(&view, "sw", "BuildOrg").expect("embedded build-time gateway");
    assert_eq!(sw.package.autonym, "Kiswahili");
    assert!(!sw.downloaded);
    assert!(fake.requests().is_empty());
    t.app.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_refresh_keeps_previous_gateway_list() {
    let fake = FakeDoor43::start().await.unwrap();
    add_complete_gateway(&fake, "KeepOrg", "kp-test", "Kept Lang", "ltr", "v1").await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), Some(&fake), None, true).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    let first: GatewaysView = ok(&t.app, &RefreshGateways { kind: None }).await;
    assert!(find_gw(&first, "kp-test", "KeepOrg").is_some());

    fake.inject(FaultRule::once(
        "GET",
        CATALOG_SEARCH,
        Fault::Status {
            status: 500,
            message: "boom".into(),
        },
    ));
    let failed = err(&t.app, &RefreshGateways { kind: None }).await;
    assert!(matches!(failed, ApiError::Refused(_)), "{failed:?}");
    let after: GatewaysView = ok(&t.app, &Gateways { kind: None }).await;
    assert!(find_gw(&after, "kp-test", "KeepOrg").is_some());

    // Internet off refuses refresh cleanly and keeps the list.
    set_internet(&t.app, false, 2).await;
    let offline = err(&t.app, &RefreshGateways { kind: None }).await;
    assert_eq!(offline, ApiError::NeedsInternet(NetKind::Sources));
    let still_there: GatewaysView = ok(&t.app, &Gateways { kind: None }).await;
    assert!(find_gw(&still_there, "kp-test", "KeepOrg").is_some());
    t.app.quit().await;

    // A degraded Door43 response that discovers zero gateways also keeps the previous list.
    let fake_empty = FakeDoor43::start().await.unwrap();
    let t2 = start_app(dir.path(), Some(&fake_empty), None, true).await;
    set_internet(&t2.app, true, 3).await;
    t2.app.catalog().wait_idle().await;
    let empty_err = err(&t2.app, &RefreshGateways { kind: None }).await;
    assert!(matches!(empty_err, ApiError::Refused(_)), "{empty_err:?}");
    let kept: GatewaysView = ok(&t2.app, &Gateways { kind: None }).await;
    assert!(find_gw(&kept, "kp-test", "KeepOrg").is_some());
    t2.app.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_refresh_gateways_joins_into_one_request() {
    let fake = FakeDoor43::start().await.unwrap();
    add_complete_gateway(&fake, "JoinOrg", "jn-test", "Joined Lang", "ltr", "v1").await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), Some(&fake), None, true).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    fake.clear_requests();

    fake.inject(FaultRule::once("GET", CATALOG_SEARCH, Fault::Hold));
    let (a, b) = (t.app.clone(), t.app.clone());
    let h1 = tokio::spawn(async move { ok(&a, &RefreshGateways { kind: None }).await });
    let h2 = tokio::spawn(async move { ok(&b, &RefreshGateways { kind: None }).await });

    tokio::time::timeout(
        Duration::from_secs(10),
        until("the single gateway catalog request reaches fake", || {
            fake.held() == 1
        }),
    )
    .await
    .expect("first refresh should reach Door43");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        catalog_requests(&fake).len(),
        1,
        "concurrent RefreshGateways must join the running request"
    );
    fake.release_held();
    let (v1, v2) = tokio::join!(h1, h2);
    assert!(find_gw(&v1.unwrap(), "jn-test", "JoinOrg").is_some());
    assert!(find_gw(&v2.unwrap(), "jn-test", "JoinOrg").is_some());
    t.app.quit().await;
}
