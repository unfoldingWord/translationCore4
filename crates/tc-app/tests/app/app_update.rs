//! "Check for a new version" of the app itself (J31), through `App::request` against the
//! fake's GitHub: the check, the download job and its one-at-a-time slot, and every refusal.
//! No test reaches github.com.
//!
//! The installers are the Linux x64 ones: the tests run on x86_64 Linux (CI), where that is
//! the installer the app takes. The macOS and Windows choices are the unit tests of
//! `src/app_update/asset.rs`.

use std::path::Path;
use std::time::Duration;

use tc_api::app_update::{
    AppUpdateStatus, AppUpdateView, CheckUpdate, DownloadUpdate, InstallerKind, ReadyUpdate,
    ReleaseVersion, UpdateStatusQuery,
};
use tc_api::endpoint::NetKind;
use tc_api::ids::JobId;
use tc_api::jobs::{Cancel, JobOutcome, JobState};
use tc_api::net::Set;
use tc_api::refusal::{AppUpdateRefusal, Refusal};
use tc_api::{ApiError, Endpoint, Reply};
use tc_app::App;
use tc_door43::github::GithubBases;
use tc_door43_fake::github::{AssetFacts, DigestSeed, GithubAssetSeed, GithubReleaseSeed};
use tc_door43_fake::{FakeDoor43, Fault, FaultRule};

use super::common::{TestApp, rid, until};

const OWNER: &str = "unfoldingWord";
const REPO: &str = "translationCore4";
const RUNNING: &str = "4.1.0";

fn v(text: &str) -> ReleaseVersion {
    ReleaseVersion::parse(text).unwrap()
}

fn linux_zip(version: &str) -> String {
    format!("translationCore4-{version}-linux-x64.zip")
}

/// v4.2.0, with a Linux installer of `bytes` bytes; `edit` changes the asset.
fn seed(fake: &FakeDoor43, bytes: usize, edit: impl FnOnce(&mut GithubAssetSeed)) -> AssetFacts {
    let mut asset = GithubAssetSeed::new(&linux_zip("4.2.0"), bytes);
    edit(&mut asset);
    let facts = fake.set_github_releases(
        OWNER,
        REPO,
        vec![GithubReleaseSeed {
            tag: "v4.2.0".to_owned(),
            draft: false,
            prerelease: false,
            assets: vec![asset],
        }],
    );
    facts.into_iter().next().unwrap()
}

fn paced(asset: &mut GithubAssetSeed) {
    asset.pace = Some(Duration::from_millis(50));
}

/// An app of version `version` whose GitHub is `github`, the internet on.
async fn start_at(github: &str, version: &str) -> (tempfile::TempDir, TestApp) {
    let dir = tempfile::tempdir().unwrap();
    let t = start_on(dir.path(), github, version).await;
    (dir, t)
}

/// [`start_at`] on a folder the caller made.
async fn start_on(dir: &Path, github: &str, version: &str) -> TestApp {
    let bases = GithubBases::parse_single(github).unwrap();
    let version = version.to_owned();
    let t = TestApp::start_in(dir, |config, deps| {
        config.build.version = version;
        deps.github = bases;
    })
    .await;
    internet(&t.app, true, 200).await;
    t
}

async fn start(fake: &FakeDoor43) -> (tempfile::TempDir, TestApp) {
    start_at(&format!("{}/github", fake.url()), RUNNING).await
}

async fn reply<E: Endpoint>(app: &App, req: &E) -> Result<E::Ok, ApiError> {
    match app.request(req).await.unwrap() {
        Reply::Ok(ok) => Ok(ok),
        Reply::Err(e) => Err(e),
    }
}

async fn ok<E: Endpoint>(app: &App, req: &E) -> E::Ok {
    reply(app, req)
        .await
        .unwrap_or_else(|e| panic!("{}: {e:?}", E::PATH))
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

async fn check(app: &App) -> Result<AppUpdateView, ApiError> {
    reply(app, &CheckUpdate {}).await
}

async fn status(app: &App) -> AppUpdateStatus {
    ok(app, &UpdateStatusQuery {}).await
}

async fn download(app: &App, id: u8, version: &str) -> Result<JobId, ApiError> {
    reply(
        app,
        &DownloadUpdate {
            request: rid(id),
            version: v(version),
        },
    )
    .await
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

async fn ready_of(app: &App, job: JobId) -> ReadyUpdate {
    match ended(app, job).await {
        JobState::Done(JobOutcome::UpdateReady(ready)) => ready,
        other => panic!("{other:?}"),
    }
}

fn refusal(refusal: AppUpdateRefusal) -> ApiError {
    ApiError::Refused(Refusal::AppUpdate(refusal))
}

async fn failed_with(app: &App, job: JobId, expected: ApiError) {
    assert_eq!(ended(app, job).await, JobState::Failed(expected));
}

/// Waits until the job has received some bytes.
async fn until_some_bytes(app: &App, job: JobId) {
    until("the download has received some bytes", || {
        matches!(
            app.jobs().view(job).map(|view| view.state),
            Some(JobState::Running(progress)) if progress.done > 0
        )
    })
    .await;
}

/// The files in `<app-data>/updates`, which is not there until a download makes it.
fn updates_in(app_data: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(app_data.join("updates")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn asset_requests(fake: &FakeDoor43) -> Vec<String> {
    fake.requests()
        .into_iter()
        .map(|r| r.path)
        .filter(|path| path.contains("/releases/download/") || path.contains("/_assets/"))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_check_offers_the_newest_release_with_this_computers_installer() {
    let fake = FakeDoor43::start().await.unwrap();
    let facts = seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    let view = check(&t.app).await.unwrap();
    assert_eq!(view.running, v(RUNNING));
    let offer = view.offer.unwrap();
    assert_eq!(offer.version, v("4.2.0"));
    assert_eq!(offer.installer, InstallerKind::LinuxZip);
    assert_eq!(offer.file_name, linux_zip("4.2.0"));
    assert_eq!(offer.size, facts.size);
    assert_eq!(
        offer.notes.as_str(),
        format!("{}/github/{OWNER}/{REPO}/releases/tag/v4.2.0", fake.url())
    );
    // A check downloads nothing.
    assert_eq!(asset_requests(&fake), Vec::<String>::new());

    fake.set_github_releases(OWNER, REPO, Vec::new());
    let view = check(&t.app).await.unwrap();
    assert_eq!(view.offer, None, "an empty list is \"newest\"");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_running_version_that_is_not_a_release_is_refused_and_sends_nothing() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start_at(&format!("{}/github", fake.url()), "0").await;
    let refused = refusal(AppUpdateRefusal::VersionUnknown);
    assert_eq!(check(&t.app).await, Err(refused.clone()));
    assert_eq!(download(&t.app, 1, "4.2.0").await, Err(refused));
    assert!(fake.requests().is_empty(), "{:?}", fake.requests());
}

/// INV-APP-UPDATE-NO-DIGEST-NO-DOWNLOAD.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_without_a_digest_is_refused_before_any_download() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |asset| asset.digest = DigestSeed::None);
    let (_dir, t) = start(&fake).await;
    let refused = refusal(AppUpdateRefusal::NoDigest {
        version: v("4.2.0"),
    });
    assert_eq!(check(&t.app).await, Err(refused.clone()));
    let job = download(&t.app, 1, "4.2.0").await.unwrap();
    failed_with(&t.app, job, refused).await;
    assert_eq!(asset_requests(&fake), Vec::<String>::new());
    assert_eq!(updates_in(&t.app_data), Vec::<String>::new());
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
}

/// INV-APP-UPDATE-NEEDS-INTERNET.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn app_update_check_and_download_are_refused_while_the_internet_is_off() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    internet(&t.app, false, 201).await;
    let question = ApiError::NeedsInternet(NetKind::AppUpdate);
    assert_eq!(check(&t.app).await, Err(question.clone()));
    assert_eq!(download(&t.app, 1, "4.2.0").await, Err(question));
    assert!(fake.requests().is_empty(), "{:?}", fake.requests());
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
}

/// INV-APP-UPDATE-NEEDS-INTERNET: the status reads the slot only.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn update_status_answers_with_the_internet_off_and_sends_nothing() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    let ready = ready_of(&t.app, download(&t.app, 1, "4.2.0").await.unwrap()).await;
    internet(&t.app, false, 201).await;
    let before = fake.requests().len();
    assert_eq!(status(&t.app).await, AppUpdateStatus::Ready(ready));
    assert_eq!(fake.requests().len(), before);

    let (_dir, fresh) = start(&fake).await;
    internet(&fresh.app, false, 201).await;
    let before = fake.requests().len();
    assert_eq!(status(&fresh.app).await, AppUpdateStatus::Idle);
    assert_eq!(fake.requests().len(), before);
}

/// INV-APP-UPDATE-VERIFIED: the download is checked and kept under its asset name, and the
/// status says so; asking again for the same version answers the same file at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verified_download_is_kept_and_answered_again() {
    let fake = FakeDoor43::start().await.unwrap();
    let facts = seed(&fake, 300_000, |_| {});
    let (_dir, t) = start(&fake).await;
    let job = download(&t.app, 1, "4.2.0").await.unwrap();
    let ready = ready_of(&t.app, job).await;
    let name = linux_zip("4.2.0");
    assert_eq!(ready.version, v("4.2.0"));
    assert_eq!(ready.file_name, name);
    assert_eq!(ready.size, facts.size);
    assert_eq!(ready.sha256.as_str(), facts.sha256);
    assert_eq!(ready.installer, InstallerKind::LinuxZip);
    let path = t.app_data.join("updates").join(&name);
    assert_eq!(ready.path, path.to_str().unwrap());
    assert_eq!(
        std::fs::read(&path).unwrap(),
        tc_door43_fake::github::asset_bytes(&name, 300_000)
    );
    assert_eq!(updates_in(&t.app_data), vec![name]);
    assert_eq!(status(&t.app).await, AppUpdateStatus::Ready(ready.clone()));

    let downloads = asset_requests(&fake).len();
    let again = download(&t.app, 2, "4.2.0").await.unwrap();
    assert_ne!(again, job);
    assert_eq!(ready_of(&t.app, again).await, ready);
    assert_eq!(
        asset_requests(&fake).len(),
        downloads,
        "nothing downloaded again"
    );
}

/// INV-APP-UPDATE-VERIFIED: a kept installer that another program removed or changed (a virus
/// scanner, say) is not answered again: asking for it again downloads it anew, so after the
/// shell refused to install it the translator can download it again without restarting.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kept_installer_removed_or_changed_is_downloaded_again() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    let ready = ready_of(&t.app, download(&t.app, 1, "4.2.0").await.unwrap()).await;
    let path = std::path::PathBuf::from(&ready.path);
    let bytes = std::fs::read(&path).unwrap();
    let mut flipped = bytes.clone();
    flipped[0] ^= 1;
    for (id, how) in (2u8..).zip(["removed", "changed, the same size", "cut short"]) {
        match how {
            "removed" => std::fs::remove_file(&path).unwrap(),
            "cut short" => std::fs::write(&path, b"short").unwrap(),
            _ => std::fs::write(&path, &flipped).unwrap(),
        }
        let downloads = asset_requests(&fake).len();
        let again = ready_of(&t.app, download(&t.app, id, "4.2.0").await.unwrap()).await;
        assert_eq!(again, ready, "{how}");
        assert!(
            asset_requests(&fake).len() > downloads,
            "{how}: downloaded anew"
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "{how}");
        assert_eq!(updates_in(&t.app_data), vec![linux_zip("4.2.0")], "{how}");
        assert_eq!(status(&t.app).await, AppUpdateStatus::Ready(ready.clone()));
    }
}

/// INV-APP-UPDATE-FOLDER-CLEARED: a new download empties the updates folder first, so an
/// installer an earlier run kept goes then; a start alone leaves it, as the macOS Installer may
/// still be reading it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_download_empties_the_updates_folder() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let dir = tempfile::tempdir().unwrap();
    let updates = dir.path().join("app-data").join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    std::fs::write(updates.join(linux_zip("4.0.0")), b"x").unwrap();
    let t = start_on(dir.path(), &format!("{}/github", fake.url()), RUNNING).await;
    assert_eq!(
        updates_in(&t.app_data),
        vec![linux_zip("4.0.0")],
        "a start leaves it"
    );
    ready_of(&t.app, download(&t.app, 1, "4.2.0").await.unwrap()).await;
    assert_eq!(updates_in(&t.app_data), vec![linux_zip("4.2.0")]);
}

/// INV-APP-UPDATE-KEPT-AT-START, through the app: the part file a download cut short by a
/// power cut left in the updates folder is gone once the app starts again, and every finished
/// installer stays, as the macOS Installer may still be reading one. A link named like a part
/// file is not followed or removed. (This module runs on Linux x64 only; the unit tests of
/// `remove_part_files` run on every platform.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_removes_a_cut_short_download_and_keeps_the_installers() {
    let fake = FakeDoor43::start().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let updates = dir.path().join("app-data").join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    let installers = [
        linux_zip("4.0.0"),
        "translationCore4-4.0.0-macos-arm64.pkg".to_owned(),
    ];
    for name in installers
        .iter()
        .map(String::as_str)
        .chain(["app-update-123-0.part"])
    {
        std::fs::write(updates.join(name), b"x").unwrap();
    }
    let outside = dir.path().join("elsewhere.part");
    std::fs::write(&outside, b"keep").unwrap();
    std::os::unix::fs::symlink(&outside, updates.join("app-update-9-9.part")).unwrap();
    let t = start_on(dir.path(), &format!("{}/github", fake.url()), RUNNING).await;
    assert_eq!(
        updates_in(&t.app_data),
        [
            "app-update-9-9.part",
            "translationCore4-4.0.0-linux-x64.zip",
            "translationCore4-4.0.0-macos-arm64.pkg",
        ],
        "only the part file went"
    );
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
}

/// INV-APP-UPDATE-VERIFIED, through the app.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_digest_fails_the_download_and_keeps_nothing() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |asset| asset.digest = DigestSeed::Wrong);
    let (_dir, t) = start(&fake).await;
    let job = download(&t.app, 1, "4.2.0").await.unwrap();
    failed_with(&t.app, job, refusal(AppUpdateRefusal::Mismatch)).await;
    assert_eq!(updates_in(&t.app_data), Vec::<String>::new());
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_version_no_longer_offered_is_refused() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    let job = download(&t.app, 1, "4.3.0").await.unwrap();
    failed_with(
        &t.app,
        job,
        refusal(AppUpdateRefusal::NotOffered {
            version: v("4.3.0"),
        }),
    )
    .await;
    assert_eq!(asset_requests(&fake), Vec::<String>::new());
}

/// INV-APP-UPDATE-CANCEL-LEAVES-NOTHING.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancelled_download_leaves_no_file() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 4 << 20, paced);
    let (_dir, t) = start(&fake).await;
    let job = download(&t.app, 1, "4.2.0").await.unwrap();
    until_some_bytes(&t.app, job).await;
    assert_eq!(
        updates_in(&t.app_data).len(),
        1,
        "the part file while it runs"
    );
    ok(
        &t.app,
        &Cancel {
            request: rid(2),
            job,
        },
    )
    .await;
    assert_eq!(ended(&t.app, job).await, JobState::Cancelled);
    assert_eq!(updates_in(&t.app_data), Vec::<String>::new());
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
}

/// INV-APP-UPDATE-NEEDS-INTERNET: the switch turned off mid-download ends the job with the
/// question, and nothing is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_internet_off_mid_download_ends_it_with_the_question() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 4 << 20, paced);
    let (_dir, t) = start(&fake).await;
    let job = download(&t.app, 1, "4.2.0").await.unwrap();
    until_some_bytes(&t.app, job).await;
    internet(&t.app, false, 201).await;
    failed_with(&t.app, job, ApiError::NeedsInternet(NetKind::AppUpdate)).await;
    assert_eq!(updates_in(&t.app_data), Vec::<String>::new());
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
}

/// INV-APP-UPDATE-SLOT: a second Download while one runs answers the first job.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_download_follows_the_first_job() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 4 << 20, paced);
    let (_dir, t) = start(&fake).await;
    let first = download(&t.app, 1, "4.2.0").await.unwrap();
    let second = download(&t.app, 2, "4.2.0").await.unwrap();
    assert_eq!(second, first);
    assert_eq!(
        status(&t.app).await,
        AppUpdateStatus::Downloading {
            version: v("4.2.0"),
            job: first
        }
    );
    // The job has listed the releases before it is cancelled, or there is no listing to count.
    until_some_bytes(&t.app, first).await;
    ok(
        &t.app,
        &Cancel {
            request: rid(3),
            job: first,
        },
    )
    .await;
    assert_eq!(ended(&t.app, first).await, JobState::Cancelled);
    let listings = fake
        .requests()
        .iter()
        .filter(|r| r.path.ends_with("/releases"))
        .count();
    assert_eq!(listings, 1, "one job listed once");
}

/// INV-APP-UPDATE-SLOT: a job that fails at once leaves the slot idle, so the next Download
/// starts a new job instead of following the dead one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_that_fails_at_once_leaves_the_slot_idle() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    fake.inject(FaultRule::once(
        "GET",
        "/github/repos/",
        Fault::Status {
            status: 500,
            message: "down".into(),
        },
    ));
    let first = download(&t.app, 1, "4.2.0").await.unwrap();
    failed_with(&t.app, first, refusal(AppUpdateRefusal::Server)).await;
    assert_eq!(status(&t.app).await, AppUpdateStatus::Idle);
    let second = download(&t.app, 2, "4.2.0").await.unwrap();
    assert_ne!(second, first);
    ready_of(&t.app, second).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rate_limits_server_errors_and_no_answer_are_told_apart() {
    let fake = FakeDoor43::start().await.unwrap();
    seed(&fake, 1000, |_| {});
    let (_dir, t) = start(&fake).await;
    fake.inject(FaultRule::once(
        "GET",
        "/github/repos/",
        Fault::RateLimited {
            retry_after_secs: 60,
        },
    ));
    assert_eq!(
        check(&t.app).await,
        Err(refusal(AppUpdateRefusal::RateLimited))
    );
    fake.inject(FaultRule::once(
        "GET",
        "/github/repos/",
        Fault::Status {
            status: 502,
            message: "bad gateway".into(),
        },
    ));
    assert_eq!(check(&t.app).await, Err(refusal(AppUpdateRefusal::Server)));
    fake.inject(FaultRule::once(
        "GET",
        "/github/repos/",
        Fault::Raw {
            status: 200,
            headers: Vec::new(),
            body: b"not json".to_vec(),
        },
    ));
    assert_eq!(check(&t.app).await, Err(refusal(AppUpdateRefusal::Server)));
    assert!(check(&t.app).await.unwrap().offer.is_some());

    // Nothing listens on port 9 of this computer.
    let (_dir, nowhere) = start_at("http://127.0.0.1:9/github", RUNNING).await;
    assert_eq!(
        check(&nowhere.app).await,
        Err(refusal(AppUpdateRefusal::Unreachable))
    );
}
