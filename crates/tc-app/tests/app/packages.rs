//! Listing, updating, and removing downloaded Door43 source packages (#1121).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tc_api::ApiError;
use tc_api::endpoint::NetKind;
use tc_api::ids::{JobId, ProjectRef, Scope};
use tc_api::jobs::{Cancel, JobOutcome, JobState};
use tc_api::net::Set;
use tc_api::refusal::{Refusal, ResourceRefusal};
use tc_api::resources::{
    Downloaded, PackageId, Packages, PackagesView, RemovePackage, UpdatePackage,
};
use tc_api::session::{Open, OpenUnit};
use tc_api::{Endpoint, Reply};
use tc_app::backend::memory::MemoryBackend;
use tc_app::backend::scenario::install_resources_into;
use tc_app::backend::{ProjectStore, StoreError};
use tc_app::{App, StoreChoice};
use tc_core::BookId;
use tc_door43_fake::{CommitSeed, FakeDoor43, Fault, FaultRule, ReleaseKind, RepoSeed, SeedFile};
use tc_journal::fold::DerivedFile;
use tc_resources::{ResourcePin, ResourceStore};

use super::common::{Parts, TestApp, folder, rid};
use super::scenario::scenario;

const SAMPLE: &str = "sample_burrito";
const SAMPLE_NAME: &str = "Equipo Ejemplo — Tito y Jonás";
const SECOND: &str = "second_project";
const OTHER_OWNER: &str = "Door43-Catalog";
const OTHER_REPO: &str = "en_tn";
const HELD_AT: usize = 1000;

fn sample_fixture(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/tc4/test-fixtures/resources/en_tn@v86");
    std::fs::read(dir.join(name)).unwrap()
}

async fn seed_repo(fake: &FakeDoor43, owner: &str, repo: &str, commits: Vec<CommitSeed>) {
    fake.add_repo(RepoSeed {
        owner: owner.into(),
        name: repo.into(),
        subject: "TSV Translation Notes".into(),
        language: "en".into(),
        topics: vec!["tc-ready".into()],
        private: false,
        commits,
    })
    .await
    .unwrap();
}

fn note_commit(tag: &str, message: &str) -> CommitSeed {
    CommitSeed {
        message: message.into(),
        files: vec![
            SeedFile::regular("metadata.json", sample_fixture("metadata.json")),
            SeedFile::regular("ingredients/TIT.tsv", sample_fixture("TIT.tsv")),
            SeedFile::regular("ingredients/JON.tsv", sample_fixture("JON.tsv")),
        ],
        tag: Some(tag.into()),
        release: Some(ReleaseKind::Published),
    }
}

async fn install_from_fake(
    app_data: &Path,
    fake: &FakeDoor43,
    owner: &str,
    repo: &str,
    tag: &str,
) -> ResourcePin {
    let store = ResourceStore::open(app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let internet = tc_door43::InternetSwitch::new();
    internet.turn_on();
    let client = tc_door43::Door43Client::new(fake.url().parse().unwrap(), internet).unwrap();
    let path: tc_resources::RepoPath = format!("{}/{owner}/{repo}", tc_resources::DCS_HOST)
        .parse()
        .unwrap();
    let pin = tc_resources::pin_release(&client, &path, &tag.parse().unwrap())
        .await
        .unwrap();
    tc_resources::install_dcs_as(
        &store,
        &client,
        &pin,
        tc_resources::Packaging::BurritoExport,
    )
    .await
    .unwrap()
    .dcs_pin()
    .unwrap()
}

async fn start_memory(door43: Option<&FakeDoor43>) -> (tempfile::TempDir, TestApp) {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let url = door43.map(|f| f.url().to_owned());
    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        deps.store = StoreChoice::Given(Arc::new(backend));
        if let Some(url) = url {
            config.door43 = url.parse().unwrap();
        }
    })
    .await;
    (dir, t)
}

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
        Reply::Ok(ok) => panic!("{}: expected error, got {ok:?}", E::PATH),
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

async fn open_project(app: &App, name: &str, id: u8) -> Scope {
    let job = ok(
        app,
        &Open {
            request: rid(id),
            project: folder(name),
            unit: Some(OpenUnit::Book(BookId::Titus)),
        },
    )
    .await;
    match ended(app, job).await {
        JobState::Done(JobOutcome::Opened(opened)) => opened.session.at,
        other => panic!("{other:?}"),
    }
}

async fn internet(app: &App, on: bool, id: u8) {
    ok(
        app,
        &Set {
            request: rid(id),
            on,
        },
    )
    .await;
}

fn pkg_id(pin: &ResourcePin) -> PackageId {
    PackageId {
        owner: pin.repo.owner().as_str().to_owned(),
        repo: pin.repo.name().as_str().to_owned(),
        sha: pin.sha.to_hex(),
    }
}

/// Wrapper that forwards to an inner [`ProjectStore`] while failing `derived_file` for
/// `DerivedFile::Resources` on a chosen project, simulating an unreadable pin file.
struct UnreadablePinsStore {
    inner: Arc<dyn ProjectStore>,
    fail_for: ProjectRef,
}

impl ProjectStore for UnreadablePinsStore {
    fn installation_secret(&self) -> [u8; 32] {
        self.inner.installation_secret()
    }
    fn list(&self) -> Result<tc_app::backend::Listing, StoreError> {
        self.inner.list()
    }
    fn peek(&self, folder: &ProjectRef) -> Result<tc_app::backend::ProjectPeek, StoreError> {
        self.inner.peek(folder)
    }
    fn summary_files(
        &self,
        folder: &ProjectRef,
        books: &[BookId],
        watch: &tc_app::backend::SummaryWatch,
    ) -> Result<tc_app::backend::SummaryFiles, StoreError> {
        self.inner.summary_files(folder, books, watch)
    }
    fn derived_file(
        &self,
        folder: &ProjectRef,
        file: &DerivedFile,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        if *folder == self.fail_for && matches!(file, DerivedFile::Resources) {
            return Err(StoreError::Other("permission denied".into()));
        }
        self.inner.derived_file(folder, file)
    }
    fn open(
        &self,
        folder: &ProjectRef,
        progress: tc_app::jobs::ProgressSink,
    ) -> Result<Arc<dyn tc_app::backend::ProjectHandle>, tc_app::backend::OpenFailure> {
        self.inner.open(folder, progress)
    }
    fn copy(
        &self,
        folder: &ProjectRef,
        name: &ProjectRef,
    ) -> Result<(), tc_app::backend::CopyFailure> {
        self.inner.copy(folder, name)
    }
    fn trust_lock(&self, folder: &ProjectRef) {
        self.inner.trust_lock(folder);
    }
    fn name_run(&self, run: tc_api::ids::ServerInstance) {
        self.inner.name_run(run);
    }
    fn reset(&self) -> Result<(), StoreError> {
        self.inner.reset()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_packages_lists_language_owner_and_version() {
    let (_dir, t) = start_memory(None).await;
    let view: PackagesView = ok(&t.app, &Packages {}).await;
    assert_eq!(view.unreadable, 0);
    assert!(!view.packages.is_empty());
    let en_ult = view
        .packages
        .iter()
        .find(|p| p.id.repo == "en_ult" && p.id.owner == "unfoldingWord")
        .expect("en_ult is listed");
    assert_eq!(en_ult.language, "English");
    assert_eq!(en_ult.language_code, "en");
    assert!(!en_ult.version.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_frees_unpinned_folder_without_touching_projects() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    seed_repo(
        &fake,
        OTHER_OWNER,
        OTHER_REPO,
        vec![note_commit("v86", "v86")],
    )
    .await;
    let (_dir, t) = start_memory(Some(&fake)).await;
    let pin = install_from_fake(&t.app_data, &fake, OTHER_OWNER, OTHER_REPO, "v86").await;
    let store = ResourceStore::open(t.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let dir_before = store.dcs(&pin).unwrap().unwrap().dir().to_path_buf();
    assert!(dir_before.exists());

    ok(
        &t.app,
        &RemovePackage {
            request: rid(10),
            package: pkg_id(&pin),
        },
    )
    .await;
    assert!(!dir_before.exists(), "removed package folder is freed");
    assert!(store.dcs(&pin).unwrap().is_none());
    let view = ok(&t.app, &Packages {}).await;
    assert!(view.packages.iter().all(|p| p.id != pkg_id(&pin)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_refuses_when_closed_project_pins_it_naming_project() {
    let (_dir, t) = start_memory(None).await;
    let view = ok(&t.app, &Packages {}).await;
    let en_ult = view
        .packages
        .iter()
        .find(|p| p.id.repo == "en_ult")
        .unwrap()
        .clone();
    let error = err(
        &t.app,
        &RemovePackage {
            request: rid(11),
            package: en_ult.id.clone(),
        },
    )
    .await;
    match error {
        ApiError::Refused(Refusal::Resources(ResourceRefusal::PackagePinned { projects })) => {
            assert_eq!(
                projects, SAMPLE_NAME,
                "refusal names the pinning project: {projects}"
            );
        }
        other => panic!("expected PackagePinned, got {other:?}"),
    }
    let after = ok(&t.app, &Packages {}).await;
    assert!(after.packages.iter().any(|p| p.id == en_ult.id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_refuses_when_open_project_pins_it_naming_project() {
    let (_dir, t) = start_memory(None).await;
    let _at = open_project(&t.app, SAMPLE, 1).await;
    let view = ok(&t.app, &Packages {}).await;
    let en_ult = view
        .packages
        .iter()
        .find(|p| p.id.repo == "en_ult")
        .unwrap()
        .clone();
    let error = err(
        &t.app,
        &RemovePackage {
            request: rid(12),
            package: en_ult.id.clone(),
        },
    )
    .await;
    assert!(
        matches!(
            error,
            ApiError::Refused(Refusal::Resources(ResourceRefusal::PackagePinned { ref projects }))
                if projects == SAMPLE_NAME
        ),
        "{error:?}"
    );
    let after = ok(&t.app, &Packages {}).await;
    assert!(after.packages.iter().any(|p| p.id == en_ult.id));
}

/// Wrapper that mirrors `source` under a second folder `alias` with display name
/// `alias_name` so a test can verify removal refusal names every pinning project.
struct AliasProjectStore {
    inner: Arc<dyn ProjectStore>,
    source: ProjectRef,
    alias: ProjectRef,
    alias_name: String,
}

impl ProjectStore for AliasProjectStore {
    fn installation_secret(&self) -> [u8; 32] {
        self.inner.installation_secret()
    }
    fn list(&self) -> Result<tc_app::backend::Listing, StoreError> {
        let mut listing = self.inner.list()?;
        if let Some(mut cloned) = listing
            .projects
            .iter()
            .find(|e| e.folder == self.source)
            .cloned()
        {
            cloned.folder = self.alias.clone();
            listing.projects.push(cloned);
        }
        Ok(listing)
    }
    fn peek(&self, folder: &ProjectRef) -> Result<tc_app::backend::ProjectPeek, StoreError> {
        if *folder == self.alias {
            let mut peek = self.inner.peek(&self.source)?;
            if let Ok(meta) = &mut peek.metadata
                && let Some(obj) = meta
                    .pointer_mut("/identification/name")
                    .and_then(serde_json::Value::as_object_mut)
            {
                for v in obj.values_mut() {
                    *v = serde_json::Value::String(self.alias_name.clone());
                }
            }
            return Ok(peek);
        }
        self.inner.peek(folder)
    }
    fn summary_files(
        &self,
        folder: &ProjectRef,
        books: &[BookId],
        watch: &tc_app::backend::SummaryWatch,
    ) -> Result<tc_app::backend::SummaryFiles, StoreError> {
        self.inner.summary_files(folder, books, watch)
    }
    fn derived_file(
        &self,
        folder: &ProjectRef,
        file: &DerivedFile,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        let target = if *folder == self.alias {
            &self.source
        } else {
            folder
        };
        self.inner.derived_file(target, file)
    }
    fn open(
        &self,
        folder: &ProjectRef,
        progress: tc_app::jobs::ProgressSink,
    ) -> Result<Arc<dyn tc_app::backend::ProjectHandle>, tc_app::backend::OpenFailure> {
        self.inner.open(folder, progress)
    }
    fn copy(
        &self,
        folder: &ProjectRef,
        name: &ProjectRef,
    ) -> Result<(), tc_app::backend::CopyFailure> {
        self.inner.copy(folder, name)
    }
    fn trust_lock(&self, folder: &ProjectRef) {
        self.inner.trust_lock(folder);
    }
    fn name_run(&self, run: tc_api::ids::ServerInstance) {
        self.inner.name_run(run);
    }
    fn reset(&self) -> Result<(), StoreError> {
        self.inner.reset()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_refuses_when_multiple_projects_pin_it_naming_all() {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let wrapped = Arc::new(AliasProjectStore {
        inner: Arc::new(backend),
        source: folder(SAMPLE),
        alias: folder(SECOND),
        alias_name: "Second Bible".into(),
    });
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_config, deps| {
        deps.store = StoreChoice::Given(wrapped);
    })
    .await;
    let view = ok(&t.app, &Packages {}).await;
    let en_ult = view
        .packages
        .iter()
        .find(|p| p.id.repo == "en_ult")
        .unwrap()
        .clone();
    let error = err(
        &t.app,
        &RemovePackage {
            request: rid(13),
            package: en_ult.id.clone(),
        },
    )
    .await;
    match error {
        ApiError::Refused(Refusal::Resources(ResourceRefusal::PackagePinned { projects })) => {
            assert_eq!(
                projects,
                format!("{SAMPLE_NAME}, Second Bible"),
                "both projects are named: {projects}"
            );
        }
        other => panic!("expected PackagePinned, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_fails_closed_when_project_pins_unreadable() {
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let wrapped = Arc::new(UnreadablePinsStore {
        inner: Arc::new(backend),
        fail_for: folder(SAMPLE),
    });
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_config, deps| {
        deps.store = StoreChoice::Given(wrapped);
    })
    .await;
    let view = ok(&t.app, &Packages {}).await;
    let en_ult = view
        .packages
        .iter()
        .find(|p| p.id.repo == "en_ult")
        .unwrap()
        .clone();
    let error = err(
        &t.app,
        &RemovePackage {
            request: rid(14),
            package: en_ult.id.clone(),
        },
    )
    .await;
    assert!(
        matches!(
            error,
            ApiError::Refused(Refusal::Resources(
                ResourceRefusal::PackageRemoveFailed { .. }
            ))
        ),
        "unreadable pins fail closed: {error:?}"
    );
    let after = ok(&t.app, &Packages {}).await;
    assert!(after.packages.iter().any(|p| p.id == en_ult.id));
}

/// Wrapper that overrides `DerivedFile::Resources` for one project so a test can verify
/// removal catches a usable pin sitting in an `unreadable` slot.
struct PatchPinsStore {
    inner: Arc<dyn ProjectStore>,
    patch_for: ProjectRef,
    bytes: Vec<u8>,
}

impl ProjectStore for PatchPinsStore {
    fn installation_secret(&self) -> [u8; 32] {
        self.inner.installation_secret()
    }
    fn list(&self) -> Result<tc_app::backend::Listing, StoreError> {
        self.inner.list()
    }
    fn peek(&self, folder: &ProjectRef) -> Result<tc_app::backend::ProjectPeek, StoreError> {
        self.inner.peek(folder)
    }
    fn summary_files(
        &self,
        folder: &ProjectRef,
        books: &[BookId],
        watch: &tc_app::backend::SummaryWatch,
    ) -> Result<tc_app::backend::SummaryFiles, StoreError> {
        self.inner.summary_files(folder, books, watch)
    }
    fn derived_file(
        &self,
        folder: &ProjectRef,
        file: &DerivedFile,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        if *folder == self.patch_for && matches!(file, DerivedFile::Resources) {
            return Ok(Some(self.bytes.clone()));
        }
        self.inner.derived_file(folder, file)
    }
    fn open(
        &self,
        folder: &ProjectRef,
        progress: tc_app::jobs::ProgressSink,
    ) -> Result<Arc<dyn tc_app::backend::ProjectHandle>, tc_app::backend::OpenFailure> {
        self.inner.open(folder, progress)
    }
    fn copy(
        &self,
        folder: &ProjectRef,
        name: &ProjectRef,
    ) -> Result<(), tc_app::backend::CopyFailure> {
        self.inner.copy(folder, name)
    }
    fn trust_lock(&self, folder: &ProjectRef) {
        self.inner.trust_lock(folder);
    }
    fn name_run(&self, run: tc_api::ids::ServerInstance) {
        self.inner.name_run(run);
    }
    fn reset(&self) -> Result<(), StoreError> {
        self.inner.reset()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_remove_package_refuses_usable_pin_in_unreadable_slot() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    seed_repo(
        &fake,
        OTHER_OWNER,
        OTHER_REPO,
        vec![note_commit("v86", "v86")],
    )
    .await;
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let app_data = dir.path().join("app-data");
    install_resources_into(&app_data, &state.resources().unwrap()).unwrap();
    let pin = install_from_fake(&app_data, &fake, OTHER_OWNER, OTHER_REPO, "v86").await;

    let raw = backend
        .derived_file(&folder(SAMPLE), &DerivedFile::Resources)
        .unwrap()
        .unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    // Lowercase book code puts the slot in `set.unreadable`, while `view_of` still resolves it.
    json["languageSets"]["fallback"]["translationNotes"] = serde_json::json!({
        "repoPath": format!("{}/{OTHER_OWNER}/{OTHER_REPO}", tc_resources::DCS_HOST),
        "version": pin.version,
        "sha": pin.sha.to_hex(),
        "flavor": "parascriptural/x-bcvnotes",
        "books": ["tit"],
    });
    let patched = serde_json::to_vec(&json).unwrap();
    let parsed = tc_resources::ProjectPins::from_resources_json(&json).unwrap();
    assert!(
        parsed.all_pins().iter().all(|p| !p.same_identity(&pin)),
        "fixture puts pin only in unreadable slot"
    );
    assert!(
        parsed
            .all_readable_pins()
            .iter()
            .any(|p| p.same_identity(&pin)),
        "all_readable_pins catches usable pin in unreadable slot"
    );

    let wrapped = Arc::new(PatchPinsStore {
        inner: Arc::new(backend),
        patch_for: folder(SAMPLE),
        bytes: patched,
    });
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_config, deps| {
        deps.store = StoreChoice::Given(wrapped);
    })
    .await;
    let error = err(
        &t.app,
        &RemovePackage {
            request: rid(15),
            package: pkg_id(&pin),
        },
    )
    .await;
    match error {
        ApiError::Refused(Refusal::Resources(ResourceRefusal::PackagePinned { projects })) => {
            assert_eq!(projects, SAMPLE_NAME);
        }
        other => panic!("expected PackagePinned, got {other:?}"),
    }
    let after = ok(&t.app, &Packages {}).await;
    assert!(after.packages.iter().any(|p| p.id == pkg_id(&pin)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_update_package_downloads_newer_version_beside_old_without_moving_pins() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    seed_repo(
        &fake,
        OTHER_OWNER,
        OTHER_REPO,
        vec![
            note_commit("v86", "first release"),
            note_commit("v87", "second release"),
        ],
    )
    .await;
    let state = scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let backend = Arc::new(backend);
    let before_pins = backend
        .derived_file(&folder(SAMPLE), &DerivedFile::Resources)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        deps.store = StoreChoice::Given(backend.clone());
        config.door43 = fake.url().parse().unwrap();
    })
    .await;
    let old_pin = install_from_fake(&t.app_data, &fake, OTHER_OWNER, OTHER_REPO, "v86").await;

    internet(&t.app, true, 1).await;
    let job = ok(
        &t.app,
        &UpdatePackage {
            request: rid(20),
            package: pkg_id(&old_pin),
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::Fetched))
    );
    let store = ResourceStore::open(t.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let matches: Vec<_> = store
        .installed_dcs_pins()
        .unwrap()
        .into_iter()
        .filter(|p| p.repo.owner().as_str() == OTHER_OWNER && p.repo.name().as_str() == OTHER_REPO)
        .collect();
    assert_eq!(matches.len(), 2, "newer version sits beside old one");
    assert!(matches.iter().any(|p| p.same_identity(&old_pin)));
    let after_pins = backend
        .derived_file(&folder(SAMPLE), &DerivedFile::Resources)
        .unwrap();
    assert_eq!(after_pins, before_pins, "no project pins moved");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_update_package_already_latest_returns_already_here() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    seed_repo(
        &fake,
        OTHER_OWNER,
        OTHER_REPO,
        vec![note_commit("v86", "only release")],
    )
    .await;
    let (_dir, t) = start_memory(Some(&fake)).await;
    let pin = install_from_fake(&t.app_data, &fake, OTHER_OWNER, OTHER_REPO, "v86").await;
    internet(&t.app, true, 1).await;
    let before = fake.requests().len();
    let job = ok(
        &t.app,
        &UpdatePackage {
            request: rid(21),
            package: pkg_id(&pin),
        },
    )
    .await;
    assert_eq!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Downloaded(Downloaded::AlreadyHere))
    );
    let requests = fake.requests();
    let downloads: Vec<_> = requests[before..]
        .iter()
        .filter(|r| r.path.contains("/sb/") || r.path.contains("/archive/"))
        .collect();
    assert!(downloads.is_empty(), "already latest fetches no archive");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inv_update_package_requires_internet_and_can_be_cancelled() {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    seed_repo(
        &fake,
        OTHER_OWNER,
        OTHER_REPO,
        vec![
            note_commit("v86", "first release"),
            note_commit("v87", "second release"),
        ],
    )
    .await;
    let (_dir, t) = start_memory(Some(&fake)).await;
    let pin = install_from_fake(&t.app_data, &fake, OTHER_OWNER, OTHER_REPO, "v86").await;

    // Offline -> NeedsInternet(Sources).
    let error = err(
        &t.app,
        &UpdatePackage {
            request: rid(22),
            package: pkg_id(&pin),
        },
    )
    .await;
    assert_eq!(error, ApiError::NeedsInternet(NetKind::Sources));

    // Online with held body -> Cancel stops it cleanly and keeps only the old version.
    fake.inject(FaultRule::once(
        "GET",
        &format!("/{OTHER_OWNER}/{OTHER_REPO}/sb/"),
        Fault::HoldBody { after: HELD_AT },
    ));
    internet(&t.app, true, 2).await;
    let job = ok(
        &t.app,
        &UpdatePackage {
            request: rid(23),
            package: pkg_id(&pin),
        },
    )
    .await;
    let started = std::time::Instant::now();
    loop {
        if let Some(JobState::Running(progress)) = t.app.jobs().view(job).map(|v| v.state)
            && progress.done >= HELD_AT as u64
        {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "hung: no bytes arrived"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    ok(
        &t.app,
        &Cancel {
            request: rid(24),
            job,
        },
    )
    .await;
    assert_eq!(ended(&t.app, job).await, JobState::Cancelled);
    let store = ResourceStore::open(t.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let matches: Vec<_> = store
        .installed_dcs_pins()
        .unwrap()
        .into_iter()
        .filter(|p| p.repo.owner().as_str() == OTHER_OWNER && p.repo.name().as_str() == OTHER_REPO)
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "cancelled update leaves only the old copy"
    );
    assert!(matches[0].same_identity(&pin));
}
