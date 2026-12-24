//! Kept list of Door43 source-text versions and their books (issue #1224):
//! - `INV-VERSIONS-ASKED-ONLY-WHEN-TOLD`
//! - `INV-FAILED-REFRESH-KEEPS-THE-LIST`
//! - `INV-UNKNOWN-IS-NOT-MISSING`
//! - `INV-OPENING-A-BOOK-KEEPS-ITS-PLACE`

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tc_api::ApiError;
use tc_api::endpoint::NetKind;
use tc_api::ids::{JobId, Scope};
use tc_api::jobs::{JobOutcome, JobState};
use tc_api::net::Set;
use tc_api::prefs::{PlaceChange, PlaceMode, PlaceUpdate, RecordPlace};
use tc_api::refusal::{Refusal, ResourceRefusal, UpdateCheckFailure};
use tc_api::resources::{
    BookFitView, CheckUpdates, Download, Downloaded, GatewayRef, RefreshVersions, Sources,
    VersionBooksView, Versions, VersionsTarget, VersionsView,
};
use tc_api::session::{Open, OpenUnit};
use tc_api::{Endpoint, Reply};
use tc_app::backend::memory::MemoryBackend;
use tc_app::backend::scenario::install_resources_into;
use tc_app::config::ProjectsFolder;
use tc_app::prefs::DiskFiles;
use tc_app::reports::ReportOp;
use tc_app::{App, FilesChoice, StoreChoice};
use tc_core::BookId;
use tc_door43_fake::{CommitSeed, FakeDoor43, Fault, FaultRule, ReleaseKind, RepoSeed, SeedFile};
use tc_resources::catalog::{CatalogList, RefreshScope};
use tc_store::fault::FaultFs;

use super::common::{Parts, TestApp, folder, rid};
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

async fn open_sample(app: &App, unit: Option<OpenUnit>, id: u8) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(id),
            project: folder(SAMPLE),
            unit,
        },
    )
    .await;
    match ended(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("{other:?}"),
    }
}

async fn start_app_with(
    dir: &Path,
    fake: &FakeDoor43,
    backend: Arc<MemoryBackend>,
    parts: &Parts,
    on_disk: bool,
) -> TestApp {
    let url = fake.url().to_owned();
    TestApp::start_with(dir, parts, |config, deps| {
        deps.store = StoreChoice::Given(backend);
        if on_disk {
            deps.files = FilesChoice::OnDisk;
        }
        config.door43 = url.parse().unwrap();
    })
    .await
}

async fn start_app(dir: &Path, fake: &FakeDoor43, seed_resources: bool) -> TestApp {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    if seed_resources {
        install_resources_into(&dir.join("app-data"), &state.resources().unwrap()).unwrap();
    }
    start_app_with(dir, fake, Arc::new(backend), &Parts::new(), false).await
}

async fn start_app_on_disk(dir: &Path, fake: &FakeDoor43, seed_resources: bool) -> TestApp {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    if seed_resources {
        install_resources_into(&dir.join("app-data"), &state.resources().unwrap()).unwrap();
    }
    start_app_with(dir, fake, Arc::new(backend), &Parts::new(), true).await
}

fn three_book_backend() -> Arc<MemoryBackend> {
    use tc_app::backend::memory::MemoryProject;
    use tc_journal::change::{Cause, Change, ChangeBody};
    use tc_journal::fold::ProjectKind;
    use tc_journal::ids::{BatchRef, DeviceId, DeviceSeq, WallTime};
    use tc_journal::record::{BookPresence, PresentHow, Record};
    use tc_journal::{BatchId, ProjectId};

    let dev = DeviceId::from_bytes([1; 16]).unwrap();
    let changes = [BookId::Genesis, BookId::Mark, BookId::Titus]
        .into_iter()
        .enumerate()
        .map(|(idx, book)| {
            let seq = (idx + 1) as u64;
            Change::new(ChangeBody {
                v: 0,
                record: Record::BookPresence {
                    book,
                    value: BookPresence::Present {
                        scope: tc_journal::record::Scope::Whole,
                        how: PresentHow::Added,
                    },
                },
                parents: Vec::new(),
                device: dev,
                seq: DeviceSeq(seq),
                at: WallTime(1_000 + (seq as i64) * 1_000),
                batch: BatchRef::new(BatchId::from_bytes([idx as u8 + 1; 16]), 1).unwrap(),
                cause: Cause::Edit,
            })
            .unwrap()
        })
        .collect();
    let backend = MemoryBackend::new();
    backend
        .add(
            folder(SAMPLE),
            MemoryProject::from_changes(
                ProjectId::from_bytes([42; 16]),
                ProjectKind::Bible,
                changes,
            ),
        )
        .unwrap();
    Arc::new(backend)
}

fn burrito_metadata(
    owner: &str,
    name: &str,
    language: &str,
    title: &str,
    book_files: &[(&str, &[u8])],
) -> Vec<u8> {
    let mut ingredients = serde_json::Map::new();
    for (b, bytes) in book_files {
        ingredients.insert(
            format!("ingredients/{}.usfm", b.to_ascii_uppercase()),
            serde_json::json!({
                "checksum": { "md5": tc_journal::Md5::of(bytes).to_hex() },
                "mimeType": "text/usfm",
                "size": bytes.len(),
                "scope": { b.to_ascii_uppercase(): [] }
            }),
        );
    }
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
            "name": { "en": title },
            "abbreviation": { "en": name },
            "primary": { "dcs": { format!("{owner}/{name}"): { "revision": "v1", "timestamp": "2026-01-01T00:00:00Z" } } }
        },
        "languages": [{ "tag": language, "name": { "en": language }, "scriptDirection": "ltr" }],
        "type": {
            "flavorType": {
                "name": "scripture",
                "flavor": { "name": "textTranslation", "projectType": "standard" }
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

async fn add_versioned_repo(
    fake: &FakeDoor43,
    owner: &str,
    name: &str,
    language: &str,
    versions: &[(&str, &[&str])],
) {
    let commits = versions
        .iter()
        .map(|(tag, books)| {
            let book_files: Vec<(&str, Vec<u8>)> = books
                .iter()
                .map(|b| {
                    let bytes = format!("\\id {}\n\\c 1\n\\v 1 Test\n", b.to_ascii_uppercase())
                        .into_bytes();
                    (*b, bytes)
                })
                .collect();
            let meta_refs: Vec<(&str, &[u8])> = book_files
                .iter()
                .map(|(b, bytes)| (*b, bytes.as_slice()))
                .collect();
            let mut files = vec![SeedFile::regular(
                "metadata.json",
                burrito_metadata(owner, name, language, name, &meta_refs),
            )];
            for (b, bytes) in book_files {
                files.push(SeedFile::regular(
                    &format!("ingredients/{}.usfm", b.to_ascii_uppercase()),
                    bytes,
                ));
            }
            CommitSeed {
                message: format!("Release {tag}"),
                files,
                tag: Some((*tag).to_owned()),
                release: Some(ReleaseKind::Published),
            }
        })
        .collect();
    fake.add_repo(RepoSeed {
        owner: owner.to_owned(),
        name: name.to_owned(),
        subject: "Aligned Bible".to_owned(),
        language: language.to_owned(),
        topics: vec!["tc-ready".to_owned()],
        private: false,
        commits,
    })
    .await
    .unwrap();
}

fn catalog_requests(fake: &FakeDoor43) -> Vec<tc_door43_fake::RecordedRequest> {
    fake.requests()
        .into_iter()
        .filter(|r| r.path == CATALOG_SEARCH)
        .collect()
}

fn files_of(fs: &FaultFs, root: &Path) -> Vec<String> {
    fs.files_under(root)
        .into_keys()
        .map(|p| {
            p.strip_prefix(root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect()
}

fn temporary(name: &str) -> bool {
    name.rsplit('/').next().unwrap().starts_with(".~")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_versions_asked_only_when_told_switch_on_checks_installed_gateways_latest_only() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    // Seed an uninstalled gateway language; switch-on check must not ask for it.
    add_versioned_repo(
        &fake,
        "bahtraku",
        "id_tn",
        "id",
        &[("v24", &["tit"]), ("v25", &["tit", "mrk"])],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data")).unwrap();
    // Pre-seed an older cached release of unfoldingWord/en_tn (v86); latest-only check must keep it.
    let cached = serde_json::json!({
        "schemaVersion": 1,
        "repos": [{
            "repo": { "owner": "unfoldingWord", "name": "en_tn" },
            "language": "en",
            "title": "Translation Notes",
            "subject": "TSV Translation Notes",
            "flavor": "x-bcvnotes",
            "versions": [{
                "tag": "v86",
                "sha": "8686868686868686868686868686868686868686",
                "released": "2024-01-01T00:00:00Z",
                "books": { "type": "books", "value": ["TIT"] }
            }]
        }]
    });
    std::fs::write(
        dir.path().join("app-data/catalog.json"),
        serde_json::to_vec(&cached).unwrap(),
    )
    .unwrap();
    let t = start_app_on_disk(dir.path(), &fake, true).await;
    fake.clear_requests();

    // Turning internet on checks installed gateway languages (en under unfoldingWord and
    // es-419 under es-419_gl from scenario("sample")), latest only, and not bahtraku/id.
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    let reqs = catalog_requests(&fake);
    assert_eq!(
        reqs.len(),
        2,
        "INV-VERSIONS-ASKED-ONLY-WHEN-TOLD: expected 2 switch-on checks (en + es-419), got {reqs:?}"
    );
    let queries: Vec<&str> = reqs
        .iter()
        .map(|r| r.query.as_deref().unwrap_or_default())
        .collect();
    assert!(
        queries
            .iter()
            .any(|q| q.contains("owner=unfoldingWord") && q.contains("lang=en")),
        "expected unfoldingWord/en in queries: {queries:?}"
    );
    assert!(
        queries
            .iter()
            .any(|q| q.contains("owner=es-419_gl") && q.contains("lang=es-419")),
        "expected es-419_gl/es-419 in queries: {queries:?}"
    );
    for q in &queries {
        assert!(
            !q.contains("bahtraku") && !q.contains("lang=id"),
            "switch-on check must not ask for uninstalled gateway language: {q}"
        );
        assert!(
            !q.contains("includeHistory=true"),
            "INV-VERSIONS-ASKED-ONLY-WHEN-TOLD: switch-on check must not ask for older releases: {q}"
        );
    }

    // Kept list now includes the newest released en_tn (v91) and preserves older cached v86.
    let view = ok(
        &t.app,
        &Versions {
            target: VersionsTarget::Repos {
                repos: vec!["unfoldingWord/en_tn".into()],
            },
            at: None,
        },
    )
    .await;
    let tags: Vec<&str> = view.repos[0]
        .versions
        .iter()
        .map(|v| v.tag.as_str())
        .collect();
    assert!(
        tags.contains(&"v91") && tags.contains(&"v86"),
        "expected both latest v91 and preserved older v86 in kept list, got {tags:?}"
    );

    // Turning on again when already on sends nothing.
    fake.clear_requests();
    set_internet(&t.app, true, 2).await;
    t.app.catalog().wait_idle().await;
    assert!(
        catalog_requests(&fake).is_empty(),
        "already-on net/set must send no catalog request"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_versions_asked_only_when_told_screens_refresh_and_download_sends_none() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    add_versioned_repo(
        &fake,
        "es-419_gl",
        "es-419_glt",
        "es-419",
        &[("v40", &["tit"]), ("v41", &["tit", "mrk"])],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), &fake, true).await;
    let at = open_sample(&t.app, Some(OpenUnit::Book(BookId::Titus)), 10).await;
    assert!(
        catalog_requests(&fake).is_empty(),
        "opening a project offline sends no catalog request"
    );

    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    fake.clear_requests();

    // resources/sources and resources/versions send no catalog request even while online.
    let _ = ok(&t.app, &Sources { at: at.clone() }).await;
    let _ = ok(
        &t.app,
        &Versions {
            target: VersionsTarget::Language {
                language: "es-419".into(),
                owner: Some("es-419_gl".into()),
            },
            at: Some(at.clone()),
        },
    )
    .await;
    assert!(catalog_requests(&fake).is_empty());

    // resources/refreshVersions asks with includeHistory=true and updates the kept list.
    let refreshed: VersionsView = ok(
        &t.app,
        &RefreshVersions {
            target: VersionsTarget::Language {
                language: "es-419".into(),
                owner: Some("es-419_gl".into()),
            },
            at: Some(at.clone()),
        },
    )
    .await;
    let reqs = catalog_requests(&fake);
    assert_eq!(reqs.len(), 1);
    assert!(
        reqs[0]
            .query
            .as_deref()
            .unwrap_or_default()
            .contains("includeHistory=true")
    );
    let glt = refreshed
        .repos
        .iter()
        .find(|r| r.name == "es-419_glt")
        .unwrap();
    let tags: Vec<&str> = glt.versions.iter().map(|v| v.tag.as_str()).collect();
    assert_eq!(tags, ["v41", "v40"]);

    // Pane label Get / Try again (#1024) refreshes specific repos with history.
    fake.clear_requests();
    let by_repo: VersionsView = ok(
        &t.app,
        &RefreshVersions {
            target: VersionsTarget::Repos {
                repos: vec!["es-419_gl/es-419_glt".into()],
            },
            at: Some(at.clone()),
        },
    )
    .await;
    let repo_reqs = catalog_requests(&fake);
    assert_eq!(repo_reqs.len(), 1);
    assert!(
        repo_reqs[0]
            .query
            .as_deref()
            .unwrap_or_default()
            .contains("includeHistory=true")
    );
    assert_eq!(by_repo.repos.len(), 1);
    assert_eq!(by_repo.repos[0].name, "es-419_glt");
    let repo_tags: Vec<&str> = by_repo.repos[0]
        .versions
        .iter()
        .map(|v| v.tag.as_str())
        .collect();
    assert_eq!(repo_tags, ["v41", "v40"]);

    // Download sends NO catalog request (use Door43-Catalog ml gateway so MemoryBackend need not adopt pins).
    add_versioned_repo(&fake, "Door43-Catalog", "en_tn", "en", &[("v1", &["tit"])]).await;
    fake.clear_requests();
    let job = ok(
        &t.app,
        &Download {
            request: rid(20),
            at: at.clone(),
            gateway: GatewayRef {
                language: "ml".into(),
                owner: "Door43-Catalog".into(),
            },
            book: BookId::Titus,
            repos: vec!["en_tn".into()],
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );
    assert!(
        catalog_requests(&fake).is_empty(),
        "INV-VERSIONS-ASKED-ONLY-WHEN-TOLD: a finished download must send no catalog request"
    );

    // Check for updates refreshes the project's repos in the kept list.
    fake.clear_requests();
    let _ = ok(&t.app, &CheckUpdates { at }).await;
    assert!(!catalog_requests(&fake).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_versions_asked_only_when_told_concurrent_refresh_joins_without_second_request() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    add_versioned_repo(
        &fake,
        "es-419_gl",
        "es-419_glt",
        "es-419",
        &[("v41", &["tit"])],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), &fake, false).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;
    fake.clear_requests();

    fake.inject(FaultRule::once("GET", CATALOG_SEARCH, Fault::Hold));
    let req = RefreshVersions {
        target: VersionsTarget::Language {
            language: "es-419".into(),
            owner: Some("es-419_gl".into()),
        },
        at: None,
    };
    let (a, b) = (t.app.clone(), t.app.clone());
    let (ra, rb) = (req.clone(), req);
    let h1 = tokio::spawn(async move { ok(&a, &ra).await });
    let h2 = tokio::spawn(async move { ok(&b, &rb).await });

    tokio::time::timeout(
        Duration::from_secs(10),
        super::common::until("the single catalog request reaches fake", || {
            fake.held() == 1
        }),
    )
    .await
    .expect("first refresh should reach Door43");
    // Give the second request a moment to join.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        catalog_requests(&fake).len(),
        1,
        "concurrent refresh must join running request instead of sending a second"
    );
    fake.release_held();
    let (v1, v2) = tokio::join!(h1, h2);
    // start_seeded already has es-419_gl/es-419_tn beside our added es-419_glt.
    let v1 = v1.unwrap();
    let v2 = v2.unwrap();
    assert_eq!(v1.repos.len(), 2);
    assert_eq!(v2.repos.len(), 2);
    assert!(v1.repos.iter().any(|r| r.name == "es-419_glt"));
    assert_eq!(catalog_requests(&fake).len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_failed_refresh_keeps_the_list_on_door43_error_and_switch_off() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    add_versioned_repo(
        &fake,
        "es-419_gl",
        "es-419_glt",
        "es-419",
        &[("v40", &["tit"]), ("v41", &["tit", "mrk"])],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let t = start_app(dir.path(), &fake, false).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;

    let req = RefreshVersions {
        target: VersionsTarget::Language {
            language: "es-419".into(),
            owner: Some("es-419_gl".into()),
        },
        at: None,
    };
    let initial = ok(&t.app, &req).await;
    // start_seeded already has es-419_gl/es-419_tn beside our added es-419_glt.
    assert_eq!(initial.repos.len(), 2);

    // Door43 500 error leaves the previous list unchanged.
    fake.inject(FaultRule::once(
        "GET",
        CATALOG_SEARCH,
        Fault::Status {
            status: 500,
            message: "boom".into(),
        },
    ));
    let failed = err(&t.app, &req).await;
    assert!(matches!(
        failed,
        ApiError::Refused(Refusal::Resources(
            ResourceRefusal::UpdateCheckFailed { .. }
        ))
    ));
    let after_err = ok(
        &t.app,
        &Versions {
            target: req.target.clone(),
            at: None,
        },
    )
    .await;
    assert_eq!(
        after_err, initial,
        "INV-FAILED-REFRESH-KEEPS-THE-LIST: failed refresh must preserve previous list"
    );

    // An immediate retry after failure must start a fresh request, never return a stale error.
    fake.clear_requests();
    let retried = ok(&t.app, &req).await;
    assert_eq!(catalog_requests(&fake).len(), 1);
    assert_eq!(retried, initial);

    // Turning internet off mid-refresh stops it and leaves the previous list unchanged.
    fake.clear_requests();
    fake.inject(FaultRule::once("GET", CATALOG_SEARCH, Fault::Hold));
    let app = t.app.clone();
    let req2 = req.clone();
    let in_flight = tokio::spawn(async move { err(&app, &req2).await });
    tokio::time::timeout(
        Duration::from_secs(10),
        super::common::until("held refresh reached fake", || fake.held() == 1),
    )
    .await
    .unwrap();
    set_internet(&t.app, false, 2).await;
    let offline_err = in_flight.await.unwrap();
    assert_eq!(offline_err, ApiError::NeedsInternet(NetKind::Sources));
    fake.release_held();
    t.app.catalog().wait_idle().await;
    let after_offline = ok(
        &t.app,
        &Versions {
            target: req.target,
            at: None,
        },
    )
    .await;
    assert_eq!(after_offline, initial);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_failed_refresh_keeps_the_list_while_empty_history_clears_stale_releases() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data")).unwrap();

    // Seed catalog.json with a stale repo, a stale language, and an unrelated repo; none exist
    // on FakeDoor43 so successful history refreshes return empty results.
    let raw = serde_json::json!({
        "schemaVersion": 1,
        "repos": [
            {
                "repo": { "owner": "unfoldingWord", "name": "en_stale" },
                "language": "en",
                "title": "Stale Notes",
                "subject": "TSV Translation Notes",
                "flavor": "x-bcvnotes",
                "versions": [{
                    "tag": "v1",
                    "sha": "1111111111111111111111111111111111111111",
                    "released": "2025-01-01T00:00:00Z",
                    "books": { "type": "books", "value": ["TIT"] }
                }]
            },
            {
                "repo": { "owner": "gone_org", "name": "zz_stale" },
                "language": "zz",
                "title": "Gone Language",
                "subject": "Aligned Bible",
                "flavor": "textTranslation",
                "versions": [{
                    "tag": "v2",
                    "sha": "2222222222222222222222222222222222222222",
                    "released": "2025-01-01T00:00:00Z",
                    "books": { "type": "books", "value": ["TIT"] }
                }]
            },
            {
                "repo": { "owner": "es-419_gl", "name": "es-419_keep" },
                "language": "es-419",
                "title": "Keep",
                "subject": "Aligned Bible",
                "flavor": "textTranslation",
                "versions": [{
                    "tag": "v3",
                    "sha": "3333333333333333333333333333333333333333",
                    "released": "2025-01-01T00:00:00Z",
                    "books": { "type": "books", "value": ["TIT"] }
                }]
            }
        ]
    });
    std::fs::write(
        dir.path().join("app-data/catalog.json"),
        serde_json::to_vec(&raw).unwrap(),
    )
    .unwrap();

    let t = start_app_on_disk(dir.path(), &fake, false).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;

    let repo_target = VersionsTarget::Repos {
        repos: vec!["unfoldingWord/en_stale".into()],
    };
    let lang_target = VersionsTarget::Language {
        language: "zz".into(),
        owner: Some("gone_org".into()),
    };
    let keep_target = VersionsTarget::Repos {
        repos: vec!["es-419_gl/es-419_keep".into()],
    };

    // A failed refresh (HTTP 500) leaves the cached stale repo intact.
    fake.inject(FaultRule::once(
        "GET",
        CATALOG_SEARCH,
        Fault::Status {
            status: 500,
            message: "boom".into(),
        },
    ));
    let failed = err(
        &t.app,
        &RefreshVersions {
            target: repo_target.clone(),
            at: None,
        },
    )
    .await;
    assert!(matches!(
        failed,
        ApiError::Refused(Refusal::Resources(
            ResourceRefusal::UpdateCheckFailed { .. }
        ))
    ));
    let after_fail = ok(
        &t.app,
        &Versions {
            target: repo_target.clone(),
            at: None,
        },
    )
    .await;
    assert_eq!(after_fail.repos.len(), 1);

    // A successful empty ReposHistory refresh clears only en_stale.
    let cleared_repo = ok(
        &t.app,
        &RefreshVersions {
            target: repo_target.clone(),
            at: None,
        },
    )
    .await;
    assert!(cleared_repo.repos.is_empty());

    // A successful empty LanguageHistory refresh clears only gone_org/zz.
    let cleared_lang = ok(
        &t.app,
        &RefreshVersions {
            target: lang_target,
            at: None,
        },
    )
    .await;
    assert!(cleared_lang.repos.is_empty());

    // Unrelated repo remains untouched on disk too.
    let kept = ok(
        &t.app,
        &Versions {
            target: keep_target,
            at: None,
        },
    )
    .await;
    assert_eq!(kept.repos.len(), 1);
    assert_eq!(kept.repos[0].versions[0].tag, "v3");
    let persisted: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("app-data/catalog.json")).unwrap())
            .unwrap();
    assert_eq!(persisted["repos"].as_array().unwrap().len(), 1);
    assert_eq!(persisted["repos"][0]["repo"]["name"], "es-419_keep");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_failed_refresh_keeps_the_list_when_history_has_unreadable_entries() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data")).unwrap();

    let raw = serde_json::json!({
        "schemaVersion": 1,
        "repos": [{
            "repo": { "owner": "es-419_gl", "name": "es-419_glt" },
            "language": "es-419",
            "title": "GLT",
            "subject": "Aligned Bible",
            "flavor": "textTranslation",
            "versions": [{
                "tag": "v40",
                "sha": "1111111111111111111111111111111111111111",
                "released": "2025-01-01T00:00:00Z",
                "books": { "type": "books", "value": ["TIT"] }
            }]
        }]
    });
    let catalog_path = dir.path().join("app-data/catalog.json");
    std::fs::write(&catalog_path, serde_json::to_vec(&raw).unwrap()).unwrap();

    let t = start_app_on_disk(dir.path(), &fake, false).await;
    set_internet(&t.app, true, 1).await;
    t.app.catalog().wait_idle().await;

    let target = VersionsTarget::Repos {
        repos: vec!["es-419_gl/es-419_glt".into()],
    };
    fake.inject(FaultRule::once(
        "GET",
        CATALOG_SEARCH,
        Fault::Raw {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::json!({
                "ok": true,
                "data": [{ "name": "no-owner" }]
            })
            .to_string()
            .into_bytes(),
        },
    ));
    let failed = err(
        &t.app,
        &RefreshVersions {
            target: target.clone(),
            at: None,
        },
    )
    .await;
    assert_eq!(
        failed,
        ApiError::Refused(Refusal::Resources(ResourceRefusal::UpdateCheckFailed {
            why: UpdateCheckFailure::Server,
        }))
    );

    let after = ok(&t.app, &Versions { target, at: None }).await;
    assert_eq!(after.repos.len(), 1);
    assert_eq!(after.repos[0].versions[0].tag, "v40");

    let persisted: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&catalog_path).unwrap()).unwrap();
    assert_eq!(persisted["repos"].as_array().unwrap().len(), 1);
    assert_eq!(persisted["repos"][0]["versions"][0]["tag"], "v40");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_versions_asked_only_when_told_offline_and_unpinned_language_survives_restart() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    add_versioned_repo(
        &fake,
        "browsed_org",
        "pt-br_glt",
        "pt-br",
        &[("v1", &["tit"]), ("v2", &["tit", "mrk"])],
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let target = VersionsTarget::Language {
        language: "pt-br".into(),
        owner: Some("browsed_org".into()),
    };

    // First session: refresh a language no project uses, then turn internet off and quit.
    let first = start_app_on_disk(dir.path(), &fake, false).await;
    set_internet(&first.app, true, 1).await;
    first.app.catalog().wait_idle().await;
    let refreshed = ok(
        &first.app,
        &RefreshVersions {
            target: target.clone(),
            at: None,
        },
    )
    .await;
    assert_eq!(refreshed.repos.len(), 1);
    set_internet(&first.app, false, 2).await;
    first.app.quit().await;
    drop(first);

    // Second session over the same app-data directory, offline: reads the kept list with 0 requests.
    fake.clear_requests();
    let second = start_app_on_disk(dir.path(), &fake, false).await;
    let offline = ok(&second.app, &Versions { target, at: None }).await;
    assert_eq!(offline, refreshed);
    assert!(
        catalog_requests(&fake).is_empty(),
        "INV-VERSIONS-ASKED-ONLY-WHEN-TOLD: offline read must send no Door43 request"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_opening_a_book_keeps_its_place_and_orders_project_books() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data")).unwrap();
    // Seed a repo that only holds Genesis, so Mark and Titus are missing.
    let raw = serde_json::json!({
        "schemaVersion": 1,
        "repos": [{
            "repo": { "owner": "unfoldingWord", "name": "en_gen_only" },
            "language": "en",
            "title": "Genesis Only",
            "subject": "Aligned Bible",
            "flavor": "textTranslation",
            "versions": [{
                "tag": "v1",
                "sha": "3333333333333333333333333333333333333333",
                "released": "2026-01-01T00:00:00Z",
                "books": { "type": "books", "value": ["GEN"] }
            }]
        }]
    });
    std::fs::write(
        dir.path().join("app-data/catalog.json"),
        serde_json::to_vec(&raw).unwrap(),
    )
    .unwrap();

    let backend = three_book_backend();
    let parts = Parts::new();
    let query = VersionsTarget::Repos {
        repos: vec!["unfoldingWord/en_gen_only".into()],
    };
    let t = start_app_with(dir.path(), &fake, backend.clone(), &parts, true).await;
    let at = open_sample(&t.app, None, 1).await;
    let pid = t.app.read(&at).unwrap().id().clone();

    // No place records: Bible order [GEN, MRK, TIT] and missing in that same order.
    let initial = ok(
        &t.app,
        &Versions {
            target: query.clone(),
            at: Some(at.clone()),
        },
    )
    .await;
    assert_eq!(
        initial.project_books,
        [BookId::Genesis, BookId::Mark, BookId::Titus]
    );
    assert_eq!(
        initial.repos[0].versions[0].fit,
        Some(BookFitView::Counted {
            have: 1,
            total: 3,
            missing: vec![BookId::Mark, BookId::Titus],
        })
    );

    // Record MRK first (t+1s), then TIT (t+2s): recent-first then Bible order [TIT, MRK, GEN].
    parts.clock.advance(1_000);
    t.app.prefs().record_place(
        pid.clone(),
        PlaceUpdate::Book {
            book: BookId::Mark,
            mode: Some(PlaceMode::Read),
            chapter: Some(2),
            verse: PlaceChange::Set(tc_api::ids::RefPart::parse("1").unwrap()),
            tool: None,
        },
    );
    parts.clock.advance(1_000);
    t.app.prefs().record_place(
        pid.clone(),
        PlaceUpdate::Book {
            book: BookId::Titus,
            mode: Some(PlaceMode::Draft),
            chapter: Some(3),
            verse: PlaceChange::Set(tc_api::ids::RefPart::parse("5").unwrap()),
            tool: None,
        },
    );
    let after_records = ok(
        &t.app,
        &Versions {
            target: query.clone(),
            at: Some(at.clone()),
        },
    )
    .await;
    assert_eq!(
        after_records.project_books,
        [BookId::Titus, BookId::Mark, BookId::Genesis]
    );

    // Opening MRK via rail RecordPlace(BookOpened) moves it first and keeps ch 2, v 1, Read.
    parts.clock.advance(1_000);
    ok(
        &t.app,
        &RecordPlace {
            at: at.clone(),
            request: rid(2),
            place: PlaceUpdate::BookOpened { book: BookId::Mark },
        },
    )
    .await;
    let mrk = t.app.prefs().place(&pid, "MRK").unwrap();
    assert_eq!(mrk.chapter, 2, "INV-OPENING-A-BOOK-KEEPS-ITS-PLACE");
    assert_eq!(mrk.mode, PlaceMode::Read);
    assert_eq!(mrk.verse, Some(tc_app::prefs::PlaceVerse::Text("1".into())));
    let after_rail = ok(
        &t.app,
        &Versions {
            target: query.clone(),
            at: Some(at.clone()),
        },
    )
    .await;
    assert_eq!(
        after_rail.project_books,
        [BookId::Mark, BookId::Titus, BookId::Genesis]
    );

    // Opening TIT via Home tile session/open(OpenUnit::Book) moves it first and keeps ch 3, v 5, Draft.
    parts.clock.advance(1_000);
    let at_tit = open_sample(&t.app, Some(OpenUnit::Book(BookId::Titus)), 3).await;
    let tit = t.app.prefs().place(&pid, "TIT").unwrap();
    assert_eq!(tit.chapter, 3, "INV-OPENING-A-BOOK-KEEPS-ITS-PLACE");
    assert_eq!(tit.mode, PlaceMode::Draft);
    assert_eq!(tit.verse, Some(tc_app::prefs::PlaceVerse::Text("5".into())));
    let after_home = ok(
        &t.app,
        &Versions {
            target: query.clone(),
            at: Some(at_tit),
        },
    )
    .await;
    assert_eq!(
        after_home.project_books,
        [BookId::Titus, BookId::Mark, BookId::Genesis]
    );

    // Recent-book order persists across restart.
    t.app.quit().await;
    drop(t);
    let restarted = start_app_with(dir.path(), &fake, backend, &parts, true).await;
    let at_restart = open_sample(&restarted.app, None, 4).await;
    let after_restart = ok(
        &restarted.app,
        &Versions {
            target: query,
            at: Some(at_restart),
        },
    )
    .await;
    assert_eq!(
        after_restart.project_books,
        [BookId::Titus, BookId::Mark, BookId::Genesis]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_unknown_is_not_missing_through_app_versions() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("app-data")).unwrap();

    // Seed catalog.json with:
    // - en_unk (unpinned, Unknown books -> must stay BookFitView::Unknown)
    // - en_pin_fallback (pinned by the project with Pin::books = [TIT], Unknown in catalog -> fallback to pin)
    // - en_tw (NotBookScoped -> no book count)
    let raw = serde_json::json!({
        "schemaVersion": 1,
        "repos": [
            {
                "repo": { "owner": "unfoldingWord", "name": "en_unk" },
                "language": "en",
                "title": "Unknown",
                "subject": "Aligned Bible",
                "flavor": "textTranslation",
                "versions": [{
                    "tag": "v1",
                    "sha": "1111111111111111111111111111111111111111",
                    "released": "2026-01-01T00:00:00Z",
                    "books": { "type": "unknown" }
                }]
            },
            {
                "repo": { "owner": "unfoldingWord", "name": "en_pin_fallback" },
                "language": "en",
                "title": "Pinned Fallback",
                "subject": "Aligned Bible",
                "flavor": "textTranslation",
                "versions": [{
                    "tag": "v2",
                    "sha": "4444444444444444444444444444444444444444",
                    "released": "2026-01-01T00:00:00Z",
                    "books": { "type": "unknown" }
                }]
            },
            {
                "repo": { "owner": "unfoldingWord", "name": "en_tw" },
                "language": "en",
                "title": "Translation Words",
                "subject": "Translation Words",
                "flavor": "x-peripheralArticles",
                "versions": [{
                    "tag": "v91",
                    "sha": "2222222222222222222222222222222222222222",
                    "released": "2026-01-01T00:00:00Z",
                    "books": { "type": "notBookScoped" }
                }]
            }
        ]
    });
    std::fs::write(
        dir.path().join("app-data/catalog.json"),
        serde_json::to_vec(&raw).unwrap(),
    )
    .unwrap();

    // Build a 1-book project (TIT) pinned to unfoldingWord/en_pin_fallback@4444... with books=[TIT].
    let backend = Arc::new(MemoryBackend::new());
    {
        use tc_app::backend::memory::MemoryProject;
        use tc_journal::change::{Cause, Change, ChangeBody};
        use tc_journal::fold::ProjectKind;
        use tc_journal::ids::{BatchRef, DeviceId, DeviceSeq, WallTime};
        use tc_journal::keys::PinGroup;
        use tc_journal::record::{BookPresence, PresentHow, Record};
        use tc_journal::{BatchId, ProjectId};
        use tc_resources::{
            BookCoverage, GatewayLanguage, LanguageSet, ProjectPins, ResourcePin, SetSlot,
        };

        let pin = ResourcePin::new(
            "git.door43.org/unfoldingWord/en_pin_fallback"
                .parse()
                .unwrap(),
            "4444444444444444444444444444444444444444".parse().unwrap(),
        )
        .with_version("v2".parse().unwrap())
        .with_flavor("x-bcvnotes")
        .with_books(BookCoverage::from_codes(&["TIT"]).unwrap());
        let absent_pin = ResourcePin::new(
            "git.door43.org/unfoldingWord/en_pin_absent"
                .parse()
                .unwrap(),
            "5555555555555555555555555555555555555555".parse().unwrap(),
        )
        .with_version("v1".parse().unwrap())
        .with_flavor("x-bcvnotes")
        .with_books(BookCoverage::from_codes(&["TIT"]).unwrap());
        let set = LanguageSet::new(GatewayLanguage {
            language: "en".into(),
            owner: "unfoldingWord".parse().unwrap(),
        })
        .with(SetSlot::TranslationNotes, pin)
        .with(SetSlot::TranslationQuestions, absent_pin);
        let pins = ProjectPins {
            primary: Some(set),
            ..ProjectPins::default()
        };
        let dev = DeviceId::from_bytes([2; 16]).unwrap();
        let changes = vec![
            Change::new(ChangeBody {
                v: 0,
                record: Record::BookPresence {
                    book: BookId::Titus,
                    value: BookPresence::Present {
                        scope: tc_journal::record::Scope::Whole,
                        how: PresentHow::Added,
                    },
                },
                parents: Vec::new(),
                device: dev,
                seq: DeviceSeq(1),
                at: WallTime(1_000),
                batch: BatchRef::new(BatchId::from_bytes([10; 16]), 1).unwrap(),
                cause: Cause::Edit,
            })
            .unwrap(),
            Change::new(ChangeBody {
                v: 0,
                record: Record::Pins {
                    group: PinGroup::Primary,
                    value: pins.group_value(PinGroup::Primary).unwrap(),
                },
                parents: Vec::new(),
                device: dev,
                seq: DeviceSeq(2),
                at: WallTime(2_000),
                batch: BatchRef::new(BatchId::from_bytes([11; 16]), 1).unwrap(),
                cause: Cause::Edit,
            })
            .unwrap(),
        ];
        backend
            .add(
                folder(SAMPLE),
                MemoryProject::from_changes(
                    ProjectId::from_bytes([43; 16]),
                    ProjectKind::Bible,
                    changes,
                ),
            )
            .unwrap();
    }

    let t = start_app_with(dir.path(), &fake, backend, &Parts::new(), true).await;
    let at = open_sample(&t.app, None, 1).await;
    let view = ok(
        &t.app,
        &Versions {
            target: VersionsTarget::Repos {
                repos: vec![
                    "unfoldingWord/en_unk".into(),
                    "unfoldingWord/en_pin_fallback".into(),
                    "unfoldingWord/en_pin_absent".into(),
                    "unfoldingWord/en_tw".into(),
                ],
            },
            at: Some(at.clone()),
        },
    )
    .await;
    assert_eq!(view.repos[0].versions[0].books, VersionBooksView::Unknown);
    assert_eq!(
        view.repos[0].versions[0].fit,
        Some(BookFitView::Unknown),
        "INV-UNKNOWN-IS-NOT-MISSING"
    );
    // Pinned source falls back to the pin's own books record when catalog.json is Unknown.
    assert_eq!(
        view.repos[1].versions[0].fit,
        Some(BookFitView::Counted {
            have: 1,
            total: 1,
            missing: Vec::new(),
        })
    );
    // Pinned source completely absent from catalog.json still answers from its pin's books record.
    assert_eq!(view.repos[2].name, "en_pin_absent");
    assert_eq!(
        view.repos[2].versions[0].fit,
        Some(BookFitView::Counted {
            have: 1,
            total: 1,
            missing: Vec::new(),
        })
    );
    assert_eq!(
        view.repos[3].versions[0].books,
        VersionBooksView::NotBookScoped
    );
    assert_eq!(
        view.repos[3].versions[0].fit,
        Some(BookFitView::NotBookScoped)
    );

    // A language's list answers from the same pin records, with no request to Door43.
    fake.clear_requests();
    let by_language = ok(
        &t.app,
        &Versions {
            target: VersionsTarget::Language {
                language: "en".into(),
                owner: Some("unfoldingWord".into()),
            },
            at: Some(at),
        },
    )
    .await;
    let absent = by_language
        .repos
        .iter()
        .find(|r| r.name == "en_pin_absent")
        .expect("a pinned repo absent from catalog.json is in its language's list");
    assert_eq!(
        absent.versions[0].fit,
        Some(BookFitView::Counted {
            have: 1,
            total: 1,
            missing: Vec::new(),
        })
    );
    assert!(catalog_requests(&fake).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_failed_refresh_keeps_the_list_crash_during_catalog_write_leaves_old_or_new() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    add_versioned_repo(
        &fake,
        "es-419_gl",
        "es-419_glt",
        "es-419",
        &[("v40", &["tit"])],
    )
    .await;
    let root = PathBuf::from("/app-data");

    let old_bytes = br#"{"schemaVersion":1,"repos":[{"repo":{"owner":"es-419_gl","name":"es-419_glt"},"language":"es-419","title":"old","subject":"Aligned Bible","flavor":"textTranslation","versions":[{"tag":"v39","sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","released":"2025-01-01T00:00:00Z","books":{"type":"books","value":["TIT"]}}]}]}"#.to_vec();

    // Measure write points for one catalog refresh over an existing catalog.json.
    let measure_fs = FaultFs::new();
    measure_fs.put(&root.join("catalog.json"), &old_bytes, None);
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let url = fake.url().to_owned();
    let m_files = Arc::new(DiskFiles::open(Arc::new(measure_fs.clone()), &root));
    let m_app = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects.clone());
        deps.files = FilesChoice::Given(m_files.clone());
        config.door43 = url.parse().unwrap();
    })
    .await;
    set_internet(&m_app.app, true, 1).await;
    m_app.app.catalog().wait_idle().await;
    let before = measure_fs.ops();
    m_app
        .app
        .catalog()
        .refresh(RefreshScope::LanguageHistory {
            language: "es-419".into(),
            owner: Some("es-419_gl".parse().unwrap()),
        })
        .await
        .unwrap();
    let points = measure_fs.ops() - before;
    assert!(points >= 4, "create, write, flush, rename, flush: {points}");
    drop(m_app);

    let mut seen = std::collections::BTreeSet::new();
    for n in 0..=points {
        for torn in [false, true] {
            for power_cut in [false, true] {
                let fs = FaultFs::new();
                fs.put(&root.join("catalog.json"), &old_bytes, None);
                let files = Arc::new(DiskFiles::open(Arc::new(fs.clone()), &root));
                let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
                    config.projects = ProjectsFolder::Given(projects.clone());
                    deps.files = FilesChoice::Given(files.clone());
                    config.door43 = url.parse().unwrap();
                })
                .await;
                set_internet(&t.app, true, 1).await;
                t.app.catalog().wait_idle().await;
                let base = fs.ops();
                fs.kill_before(base + n, torn);
                let _ = t
                    .app
                    .catalog()
                    .refresh(RefreshScope::LanguageHistory {
                        language: "es-419".into(),
                        owner: Some("es-419_gl".parse().unwrap()),
                    })
                    .await;
                drop(t);

                let next = fs.crash(power_cut);
                let next_files = Arc::new(DiskFiles::open(Arc::new(next.clone()), &root));
                let again = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
                    config.projects = ProjectsFolder::Given(projects.clone());
                    deps.files = FilesChoice::Given(next_files.clone());
                    config.door43 = url.parse().unwrap();
                })
                .await;
                let view = ok(
                    &again.app,
                    &Versions {
                        target: VersionsTarget::Language {
                            language: "es-419".into(),
                            owner: Some("es-419_gl".into()),
                        },
                        at: None,
                    },
                )
                .await;
                let tag = view.repos[0].versions[0].tag.clone();
                assert!(
                    ["v39", "v40"].contains(&tag.as_str()),
                    "point {n}, torn {torn}, power_cut {power_cut}: unexpected tag {tag}"
                );
                seen.insert(tag);
                assert!(
                    again
                        .app
                        .reports()
                        .all()
                        .iter()
                        .all(|r| r.op != ReportOp::PrefsWrite),
                    "point {n}: catalog.json must parse cleanly: {:?}",
                    again.app.reports().all()
                );
                assert!(
                    files_of(&next, &root).iter().all(|f| !temporary(f)),
                    "point {n}: leftovers must be swept on restart: {:?}",
                    files_of(&next, &root)
                );
                // Check valid JSON parsing directly too.
                let bytes = next.peek(&root.join("catalog.json")).unwrap();
                assert!(CatalogList::from_bytes(&bytes).is_ok());
            }
        }
    }
    assert_eq!(
        seen.len(),
        2,
        "both old and new outcomes must happen: {seen:?}"
    );
}
