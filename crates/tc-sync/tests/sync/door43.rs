//! Syncs against `tc-door43-fake`: two computers, each with a store on a real folder, and one
//! Door43 repository.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tc_door43::{
    Credentials, Door43Client, InternetSwitch, Limits, NewRepoOwner, Password, ProxyAnswer,
    ProxyFinder, Session, TokenScope, Visibility,
};
use tc_door43_fake::{FakeDoor43, FakeProxy, seeded};
use tc_journal::command::{Command, SeedSource};
use tc_journal::fold::ProjectKind;
use tc_journal::record::{Scope, VerseValue, VersificationValue};
use tc_journal::{BookId, ChapterNo, MetaField, MetaPath, Record, RecordKey, VerseNo};
use tc_store::{
    FakePlatform, ManualClock, NewProject, OpenOptions, ProjectHandle, Store, StoreConfig,
};
use tc_sync::machine::{Ended, Received};
use tc_sync::{Pause, SyncReport};
use url::Url;

/// A join's gate that lets every project through.
async fn through(_: &tc_sync::Fetched<'_>) -> Result<(), std::convert::Infallible> {
    Ok(())
}

/// Waits nothing between rounds and counts them.
#[derive(Default)]
pub struct NoPause;

impl Pause for NoPause {
    async fn pause(&self, _attempt: u8) {}
}

pub struct Computer {
    pub store: Store,
    pub projects: PathBuf,
}

impl Drop for Computer {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let problems = self.store.hooks().burrito_problems();
        assert!(
            problems.is_empty(),
            "the store wrote a state that is not a valid burrito: {problems:#?}"
        );
    }
}

pub fn computer(dir: &Path, name: &str) -> Computer {
    computer_on(
        dir,
        name,
        FakePlatform {
            host: name.to_owned(),
            machine: format!("machine-of-{name}"),
            ..FakePlatform::default()
        },
    )
}

pub fn computer_on(dir: &Path, name: &str, platform: FakePlatform) -> Computer {
    let projects = dir.join(format!("projects-{name}"));
    std::fs::create_dir_all(&projects).unwrap();
    let store = Store::start(StoreConfig {
        app_data: dir.join(format!("app-{name}")),
        projects: projects.clone(),
        vfs: Arc::new(tc_store::StdFs),
        platform: Arc::new(platform),
        clock: Arc::new(ManualClock::at(1_792_195_200_000)),
        threads: 2,
        watch_debounce: std::time::Duration::from_millis(20),
    })
    .unwrap();
    store.wait_cleanup();
    store.hooks().check_burrito(|folder: &Path| {
        let began = by_hand().get(folder).cloned();
        let found = tc_burrito::validate_dir(folder);
        // A look that overlaps the test's own edit of a file reads bytes the app has not
        // been shown yet (#1006): that is the person's edit, not a state the app wrote.
        if found.is_empty() || edited_outside().contains(folder) {
            return Vec::new();
        }
        let ended = by_hand().get(folder).cloned();
        let respelled = Respelled::read(folder, &found);
        // Nor is a folder the test renamed by hand before the window's look at it (#1028).
        // The watcher tells the rename, but only that look relists the folder (#994), so a
        // write in between leaves the list as it was. Only the ledger proves that state: a
        // list the app wrote wrong after it learned the disk's names is still counted.
        let renaming = matches!(
            ended,
            Some(HandRename {
                stage: Stage::Begun,
                ..
            })
        );
        if renaming && unseen_rename(&found, &respelled) {
            return Vec::new();
        }
        let context = look_context(&respelled, began.as_ref(), ended.as_ref());
        found
            .iter()
            .map(|p| format!("{p:?}"))
            .chain([context])
            .collect()
    });
    Computer { store, projects }
}

/// The project folders a test is editing as another program would, until the app has looked.
fn edited_outside() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<PathBuf>> {
    static FOLDERS: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    FOLDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A folder of the project that a test renames by hand, as in Explorer.
#[derive(Clone)]
struct HandRename {
    /// "ingredients/audio to Audio".
    rename: String,
    stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// The test began the rename; the app's look at the folder has not returned.
    Begun,
    /// Windows refused the rename.
    Refused,
    /// The folder is renamed and the app's look at it returned.
    Looked,
}

/// The last rename by hand of each project folder.
fn by_hand() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<PathBuf, HandRename>> {
    static RENAMES: std::sync::Mutex<std::collections::BTreeMap<PathBuf, HandRename>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    RENAMES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The keys of object `field` in the JSON file `rel` of the folder, each with its value;
/// `None` when the file cannot be read as that.
fn json_entries(folder: &Path, rel: &str, field: &str) -> Option<Vec<(String, serde_json::Value)>> {
    let bytes = std::fs::read(folder.join(rel)).ok()?;
    let doc: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(doc[field].as_object()?.clone().into_iter().collect())
}

/// A file the disk holds under another letter case than `metadata.json` names it, with the
/// name the app's ledger has for it. The ledger learns a spelling when the app looks at the
/// folder (#988).
#[derive(Debug, PartialEq)]
struct Respelled {
    on_disk: String,
    listed: String,
    ledger: Option<String>,
}

impl Respelled {
    /// Those among the unlisted files of `found`, from the folder's list and ledger as they
    /// are after the look. None when either cannot be read.
    fn read(folder: &Path, found: &[tc_burrito::Problem]) -> Vec<Self> {
        let (Some(listed), Some(ledger)) = (
            json_entries(folder, "metadata.json", "ingredients"),
            json_entries(folder, ".tc/materialized.json", "paths"),
        ) else {
            return Vec::new();
        };
        let listed: Vec<String> = listed.into_iter().map(|(path, _)| path).collect();
        let ledger: Vec<String> = ledger
            .into_iter()
            .map(|(path, entry)| entry["spelled"].as_str().map_or(path, str::to_owned))
            .collect();
        Self::among(found, &listed, &ledger)
    }

    fn among(found: &[tc_burrito::Problem], listed: &[String], ledger: &[String]) -> Vec<Self> {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        found
            .iter()
            .filter_map(|problem| match problem {
                tc_burrito::Problem::UnlistedFile { path } => Some(path),
                _ => None,
            })
            .filter_map(|on_disk| {
                let listed = listed.iter().find(|l| *l != on_disk && same(l, on_disk))?;
                Some(Self {
                    on_disk: on_disk.clone(),
                    listed: listed.clone(),
                    ledger: ledger.iter().find(|l| same(l, on_disk)).cloned(),
                })
            })
            .collect()
    }
}

/// Whether a look found only a folder renamed by hand that the app has not looked at since:
/// every problem is a file the list names under another letter case, and the ledger still
/// has the listed name for each. A ledger that has the disk's name beside a list that does
/// not is a list the app wrote wrong, and is no such look.
fn unseen_rename(found: &[tc_burrito::Problem], respelled: &[Respelled]) -> bool {
    respelled.len() == found.len()
        && respelled
            .iter()
            .all(|file| file.ledger.as_ref() == Some(&file.listed))
}

/// What a look that found problems adds to them (#1028): the files the list spells
/// otherwise than the disk, and the test's rename by hand when the look began and when it
/// ended. The rename says when the look was made, not whose state it saw: the probe of the
/// app's own look runs before the test can note that the look returned.
fn look_context(
    respelled: &[Respelled],
    began: Option<&HandRename>,
    ended: Option<&HandRename>,
) -> String {
    let shown = |by_hand: Option<&HandRename>| {
        by_hand.map_or("none".to_owned(), |by_hand| {
            format!("{} ({:?})", by_hand.rename, by_hand.stage)
        })
    };
    format!(
        "the test's rename by hand when the look began: {}; when it ended: {}; \
         read after the look: {respelled:?}",
        shown(began),
        shown(ended),
    )
}

#[test]
fn only_a_look_at_a_rename_the_app_has_not_seen_is_set_aside() {
    let unlisted = |path: &str| tc_burrito::Problem::UnlistedFile { path: path.into() };
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).into()).collect() };
    let found = [
        unlisted("ingredients/audio/Intro.mp3"),
        unlisted("ingredients/audio/notes.mp3"),
    ];
    let listed = names(&["ingredients/Audio/Intro.mp3", "ingredients/Audio/notes.mp3"]);
    let set_aside = |found: &[tc_burrito::Problem], ledger: &[&str]| {
        unseen_rename(found, &Respelled::among(found, &listed, &names(ledger)))
    };
    // The nightly's look of 2026-11-13: the ledger still has the names the list has.
    assert!(set_aside(
        &found,
        &["ingredients/Audio/Intro.mp3", "ingredients/Audio/notes.mp3"]
    ));
    // The app looked and learned the disk's names, and the list does not have them.
    assert!(!set_aside(
        &found,
        &["ingredients/audio/Intro.mp3", "ingredients/audio/notes.mp3"]
    ));
    // The ledger has one of the files under neither spelling.
    assert!(!set_aside(&found, &["ingredients/Audio/Intro.mp3"]));
    // A problem that is no respelled file is counted with the rest.
    let more = [
        unlisted("ingredients/audio/Intro.mp3"),
        unlisted("ingredients/audio/notes.mp3"),
        unlisted("ingredients/audio/other.mp3"),
    ];
    assert!(!set_aside(
        &more,
        &["ingredients/Audio/Intro.mp3", "ingredients/Audio/notes.mp3"]
    ));
    // A list or a ledger that cannot be read gives no respelled file.
    assert!(!unseen_rename(&found, &[]));
}

/// Another program writes `rel` in the project folder, and the person comes back to the app.
fn put_outside(handle: &ProjectHandle, folder: &Path, rel: &str, bytes: &[u8]) {
    edited_outside().insert(folder.to_owned());
    std::fs::create_dir_all(folder.join(rel).parent().unwrap()).unwrap();
    std::fs::write(folder.join(rel), bytes).unwrap();
    blocking(|| handle.focus().wait().unwrap());
    handle.wait_idle();
    edited_outside().remove(folder);
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn json(text: &str) -> tc_journal::Json {
    tc_journal::json::parse(text.as_bytes()).unwrap()
}

/// A Titus project on `computer`, seeded from the ULT.
pub fn titus(computer: &Computer) -> PathBuf {
    let meta = |field: MetaField, value: &str| Record::ProjectMeta {
        field,
        value: Some(json(value)),
    };
    let extra = |path: &str| MetaField::Extra(MetaPath::parse(path).unwrap());
    computer
        .store
        .create(&NewProject {
            name: "Titus".into(),
            kind: ProjectKind::Bible,
            records: vec![
                meta(MetaField::Name, r#"{"en":"Titus"}"#),
                meta(MetaField::Abbreviation, r#"{"en":"tit"}"#),
                meta(
                    MetaField::Languages,
                    r#"[{"name":{"en":"English"},"scriptDirection":"ltr","tag":"en"}]"#,
                ),
                meta(extra("meta.dateCreated"), r#""2026-10-17T00:00:00.000Z""#),
                meta(extra("meta.defaultLocale"), r#""en""#),
                Record::Versification {
                    value: VersificationValue {
                        name: Some("eng".into()),
                        bytes: tc_versification::StandardScheme::Eng.json().to_owned(),
                    },
                },
            ],
            books: vec![(
                BookId::Titus,
                Scope::Whole,
                SeedSource {
                    usfm: std::fs::read_to_string(
                        repo_root().join("fixtures/tc4/test-fixtures/en_ult/TIT.usfm"),
                    )
                    .unwrap(),
                },
            )],
            texts: Vec::new(),
            stories: Vec::new(),
            carried: Vec::new(),
        })
        .unwrap()
}

pub fn open(computer: &Computer, folder: &Path) -> ProjectHandle {
    let handle = computer
        .store
        .open(folder, &OpenOptions::default())
        .unwrap();
    handle.wait_idle();
    handle
}

fn verse(c: u16, v: u16) -> RecordKey {
    RecordKey::Verse(
        BookId::Titus,
        ChapterNo::new(c).unwrap(),
        VerseNo::new(v).unwrap(),
    )
}

pub fn save(handle: &ProjectHandle, c: u16, v: u16, words: &str) {
    let shown = handle.mint(&verse(c, v), None).unwrap();
    handle
        .submit(Command::SaveVerse {
            shown,
            words: words.to_owned(),
        })
        .wait()
        .unwrap();
}

pub fn words(handle: &ProjectHandle, c: u16, v: u16) -> Option<String> {
    match handle.snapshot().fold().projected(&verse(c, v)) {
        Some(Record::Verse {
            value: VerseValue::Text { words, .. },
            ..
        }) => Some(words),
        _ => None,
    }
}

pub struct Door43 {
    pub fake: FakeDoor43,
    pub client: Door43Client,
    pub session: Session,
}

/// The fake, signed in as its seeded user, with an empty repository `name` of theirs.
pub async fn door43(name: &str) -> Door43 {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    let switch = InternetSwitch::new();
    switch.turn_on();
    let client = Door43Client::new(fake.url().parse().unwrap(), switch).unwrap();
    let credentials =
        Credentials::new(seeded::USER, Password::new(seeded::PASSWORD.to_owned())).unwrap();
    let session = client
        .mint_token(
            &credentials,
            &"translationCore".parse().unwrap(),
            &TokenScope::FOR_SHARING,
        )
        .await
        .unwrap();
    client
        .create_repo(
            &session,
            &NewRepoOwner::SignedInUser,
            &name.parse().unwrap(),
            Visibility::Public,
        )
        .await
        .unwrap();
    Door43 {
        fake,
        client,
        session,
    }
}

/// `origin` and `tc.branch` of the project's repository: what share, join or connect set.
pub fn connect(handle: &ProjectHandle, door43: &Door43, name: &str) {
    connect_to(handle, door43, seeded::USER, name);
}

pub fn connect_to(handle: &ProjectHandle, door43: &Door43, owner: &str, name: &str) {
    let repo: tc_door43::RepoRef = format!("{owner}/{name}").parse().unwrap();
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(tc_sync::connect(
            handle,
            door43.client.server(),
            &repo,
            "main",
        ))
    })
    .unwrap();
}

pub async fn sync(handle: &ProjectHandle, door43: &Door43) -> SyncReport {
    tc_sync::sync(handle, &door43.client, Some(&door43.session), &NoPause).await
}

pub fn synced(report: &SyncReport) {
    assert!(
        matches!(
            report.ended,
            Ended::Synced {
                confirmed: true,
                ..
            }
        ),
        "{report:?}"
    );
}

/// A copy of a project folder on another computer, as a USB stick carries it.
pub fn copy_to(from: &Path, to: &Computer) -> PathBuf {
    let into = to.projects.join(from.file_name().unwrap());
    copy_dir(from, &into);
    into
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn branch_on_door43(door43: &Door43, name: &str) -> Option<git2::Oid> {
    let dir = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init_bare(dir.path()).unwrap();
    let url = format!(
        "{}/{}/{name}.git",
        door43.fake.url().trim_end_matches('/'),
        seeded::USER
    );
    let mut remote = repo.remote_anonymous(&url).unwrap();
    remote.connect(git2::Direction::Fetch).unwrap();
    remote
        .list()
        .unwrap()
        .iter()
        .find(|h| h.name() == "refs/heads/main")
        .map(|h| h.oid())
}

/// The first sync of a project with an empty repository pushes its history, and Door43's
/// branch is read back at it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_sync_pushes_the_project_and_confirms_it() {
    let door43 = door43("titus-first").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let handle = open(&ana, &folder);
    save(&handle, 1, 1, "Paul, a servant of God");
    connect(&handle, &door43, "titus-first");
    let report = sync(&handle, &door43).await;
    synced(&report);
    let git = git2::Repository::open(handle.facts().git_dir.unwrap()).unwrap();
    let head = git.head().unwrap().target().unwrap();
    assert_eq!(branch_on_door43(&door43, "titus-first"), Some(head));
    assert_eq!(report.confirmed, Some(head.to_string()));
    let file = handle.sync_file().await.unwrap().expect(".tc/sync.json");
    assert_eq!(file.branch, "main");
    assert!(file.remote_url.ends_with("/titus-first.git"), "{file:?}");
    assert_eq!(
        file.confirmed.map(|c| c.commit),
        Some(head.to_string()),
        "the confirmed commit is recorded"
    );
    handle.close().unwrap();
}

/// Another program commits to the project's history while the checkpoint `handle` takes is
/// stopped before it moves HEAD, `times` times running.
async fn history_moves_under_the_checkpoint(
    hooks: &tc_store::Hooks,
    handle: &ProjectHandle,
    times: u64,
) {
    let point = tc_store::Point::BeforeHeadUpdate;
    let reached = hooks.reached(point);
    hooks.hold(point);
    let git_dir = handle.facts().git_dir.unwrap();
    for n in 1..=times {
        held_at(hooks, point, reached + n).await;
        let repo = git2::Repository::open(&git_dir).unwrap();
        let old = repo.head().unwrap().peel_to_commit().unwrap();
        let author = git2::Signature::now("another program", "audit@example.invalid").unwrap();
        repo.commit(
            Some("HEAD"),
            &author,
            &author,
            "another program moved history",
            &old.tree().unwrap(),
            &[&old],
        )
        .unwrap();
        hooks.release(point);
        if n < times {
            hooks.hold(point);
        }
    }
}

/// A checkpoint that finds the history moved once is taken again, and the sync goes on with
/// that checkpoint: a save that lands while a sync starts never makes the sync fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_takes_its_checkpoint_again_when_the_history_moved_once() {
    let door43 = door43("titus-checkpoint-again").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-checkpoint-again");
    synced(&sync(&a, &door43).await);
    let remote_before = branch_on_door43(&door43, "titus-checkpoint-again");
    let saved = "the verse saved before the checkpoint that is taken twice";
    save(&a, 1, 1, saved);
    a.wait_idle();

    let (report, ()) = tokio::join!(
        sync(&a, &door43),
        history_moves_under_the_checkpoint(ana.store.hooks(), &a, 1)
    );
    synced(&report);
    assert!(report.confirmed.is_some(), "{report:?}");
    assert_ne!(
        branch_on_door43(&door43, "titus-checkpoint-again"),
        remote_before,
        "the checkpoint with the save reached Door43"
    );
    assert_eq!(words(&a, 1, 1).as_deref(), Some(saved));
    a.close().unwrap();
}

/// #961: a history that moves under every try of the prerequisite checkpoint keeps it from
/// moving HEAD. That is a failed sync, even though the old tree could still be pushed and
/// confirmed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_confirms_only_a_made_checkpoint() {
    let door43 = door43("titus-checkpoint-race").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-checkpoint-race");
    synced(&sync(&a, &door43).await);
    let before = a.sync_file().await.unwrap().unwrap().confirmed;
    let remote_before = branch_on_door43(&door43, "titus-checkpoint-race");
    let requests_before = door43.fake.requests().len();
    let saved = "the verse saved before the refused checkpoint";
    save(&a, 1, 1, saved);
    a.wait_idle();

    // Three: every try the sync makes (`tc_sync`'s `checkpoint::TRIES`).
    let (report, ()) = tokio::join!(
        sync(&a, &door43),
        history_moves_under_the_checkpoint(ana.store.hooks(), &a, 3)
    );

    assert_eq!(words(&a, 1, 1).as_deref(), Some(saved));
    assert!(
        matches!(
            report.ended,
            Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(
                tc_api::refusal::SyncRefusal::Io { .. }
            ))
        ),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: {report:?}"
    );
    assert_eq!(report.confirmed, None);
    assert_eq!(a.sync_file().await.unwrap().unwrap().confirmed, before);
    assert!(
        door43.fake.requests()[requests_before..]
            .iter()
            .all(|r| !r.path.contains(".git/")),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: a refused checkpoint started git transport"
    );
    assert_eq!(
        branch_on_door43(&door43, "titus-checkpoint-race"),
        remote_before
    );

    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let repo = format!("{}/titus-checkpoint-race", seeded::USER)
        .parse()
        .unwrap();
    let received = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap();
    let b = open(&juan, &received.folder);
    assert_eq!(
        words(&b, 1, 1).as_deref(),
        Some(saved),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: retry did not send the saved verse"
    );
    b.close().unwrap();
}

/// #961: missing local history must not be hidden by a successful push of the old HEAD.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_keeps_its_previous_confirmation_until_a_missing_pack_is_repaired() {
    let door43 = door43("titus-checkpoint-pack").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-checkpoint-pack");
    synced(&sync(&a, &door43).await);
    let before = a.sync_file().await.unwrap().unwrap().confirmed;
    let remote_before = branch_on_door43(&door43, "titus-checkpoint-pack");
    let requests_before = door43.fake.requests().len();
    let saved = "the verse saved before the missing pack was repaired";
    save(&a, 1, 1, saved);
    a.wait_idle();

    let (pack, bytes) = packs_on_door43(&door43, "titus-checkpoint-pack")
        .into_iter()
        .next()
        .unwrap();
    let git_dir = a.facts().git_dir.unwrap();
    let repo = git2::Repository::open(&git_dir).unwrap();
    let blob = repo
        .head()
        .unwrap()
        .peel_to_tree()
        .unwrap()
        .get_path(Path::new(&pack))
        .unwrap()
        .id()
        .to_string();
    let object = git_dir.join("objects").join(&blob[..2]).join(&blob[2..]);
    let object_bytes = std::fs::read(&object).unwrap();
    // This external deletion deliberately makes the folder invalid. Check it again once
    // repaired; the ordinary fixture's probe cannot attribute this damage to the app.
    ana.store.hooks().check_burrito(|_| Vec::new());
    std::fs::remove_file(&object).unwrap();
    std::fs::remove_file(folder.join(&pack)).unwrap();
    let report = sync(&a, &door43).await;
    std::fs::write(&object, object_bytes).unwrap();
    std::fs::write(folder.join(&pack), bytes).unwrap();

    assert!(
        matches!(
            report.ended,
            Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(
                tc_api::refusal::SyncRefusal::Io { .. }
            ))
        ),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: {report:?}"
    );
    assert_eq!(report.confirmed, None);
    assert_eq!(a.sync_file().await.unwrap().unwrap().confirmed, before);
    assert_eq!(words(&a, 1, 1).as_deref(), Some(saved));
    assert!(
        door43.fake.requests()[requests_before..]
            .iter()
            .all(|r| !r.path.contains(".git/")),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: a missing pack started git transport"
    );
    assert_eq!(
        branch_on_door43(&door43, "titus-checkpoint-pack"),
        remote_before
    );
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    assert!(tc_burrito::validate_dir(&folder).is_empty());
    assert!(
        String::from_utf8(
            on_door43(&door43, "titus-checkpoint-pack", "ingredients/TIT.usfm").unwrap()
        )
        .unwrap()
        .contains(saved),
        "INV-SYNC-CONFIRMS-ONLY-A-MADE-CHECKPOINT: repair and retry did not send the verse"
    );
}

/// Two computers save different verses and sync in turn: each ends with both verses, and
/// their book files are byte for byte the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_computers_converge_through_door43() {
    let door43 = door43("titus-team").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    connect(&a, &door43, "titus-team");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();

    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    save(&b, 1, 2, "in hope, as Juan has it");
    save(&a, 1, 3, "in his time, as Ana has it");
    synced(&sync(&b, &door43).await);
    let report = sync(&a, &door43).await;
    synced(&report);
    assert!(
        matches!(
            report.ended,
            Ended::Synced {
                received: Received::Integrated,
                ..
            }
        ),
        "{report:?}"
    );
    assert!(report.received.packs > 0, "{report:?}");
    synced(&sync(&b, &door43).await);
    for handle in [&a, &b] {
        assert_eq!(words(handle, 1, 1).as_deref(), Some("Paul, as Ana has it"));
        assert_eq!(
            words(handle, 1, 2).as_deref(),
            Some("in hope, as Juan has it")
        );
        assert_eq!(
            words(handle, 1, 3).as_deref(),
            Some("in his time, as Ana has it")
        );
    }
    a.close().unwrap();
    b.close().unwrap();
    let usfm = "ingredients/TIT.usfm";
    assert_eq!(
        std::fs::read(folder_a.join(usfm)).unwrap(),
        std::fs::read(folder_b.join(usfm)).unwrap()
    );
}

fn head(handle: &ProjectHandle) -> Option<git2::Oid> {
    let git = git2::Repository::open(handle.facts().git_dir.unwrap()).unwrap();
    git.head().ok().and_then(|h| h.target())
}

/// Q8: an account that may read the repository but not push to it is refused before the
/// fetch, and nothing changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_write_access_is_refused_before_the_fetch_with_nothing_changed() {
    let door43 = door43("unused").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let handle = open(&ana, &folder);
    connect_to(&handle, &door43, seeded::READ_ONLY_ORG, "es-419_tn");
    let before = head(&handle);
    let report = sync(&handle, &door43).await;
    assert_eq!(
        report.ended,
        Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(
            tc_api::refusal::SyncRefusal::NoWriteAccess {
                server_message: String::new()
            }
        )),
        "{report:?}"
    );
    assert_eq!(head(&handle), before);
    assert!(
        !door43
            .fake
            .requests()
            .iter()
            .any(|r| r.path.contains("git-upload-pack")),
        "no fetch"
    );
    handle.close().unwrap();
}

/// Names one proxy for every origin.
struct Through(Url);

impl ProxyFinder for Through {
    fn proxy_for(&self, _: &Url) -> Option<ProxyAnswer> {
        Some(ProxyAnswer::Through(self.0.clone()))
    }
}

/// A proxy that refuses Door43 stops a sync at its gate, as unreachable, before any git call.
/// libgit2's WinHTTP transport would read the proxy's 403 as Door43 refusing the account,
/// which signs the person out (tc-door43 test `a_git_fetch_goes_through_the_proxy_the_finder_names`);
/// the gate's API request meets the proxy first and reads it right.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_proxy_that_refuses_door43_stops_sync_as_unreachable_before_any_git_call() {
    let door43 = door43("unused").await;
    let proxy = FakeProxy::start().await.unwrap();
    let switch = InternetSwitch::new();
    switch.turn_on();
    // A loopback server never goes through a proxy, so the client names a Door43 that only
    // the proxy could reach.
    let proxied = Door43 {
        client: Door43Client::with_proxy_finder(
            "https://door43.test".parse().unwrap(),
            switch,
            Limits::default(),
            Some(Arc::new(Through(proxy.url().parse().unwrap()))),
        )
        .unwrap(),
        ..door43
    };
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let handle = open(&ana, &folder);
    connect(&handle, &proxied, "unused");
    let before = head(&handle);
    let report = sync(&handle, &proxied).await;
    assert_eq!(
        report.ended,
        Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(
            tc_api::refusal::SyncRefusal::Unreachable
        )),
        "{report:?}"
    );
    assert_eq!(head(&handle), before);
    // One tunnel, for the gate's API request: no git call followed it.
    assert_eq!(proxy.requests(), ["CONNECT door43.test:443 HTTP/1.1"]);
    handle.close().unwrap();
}

/// §6.4 Y1: a fetch cut off part way changes nothing, and the next sync takes the work.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fetch_cut_off_mid_pack_changes_nothing() {
    let door43 = door43("titus-cut").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-cut");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    save(&b, 1, 2, "in hope, as Juan has it");
    synced(&sync(&b, &door43).await);
    let a = open(&ana, &folder_a);
    door43.fake.inject(tc_door43_fake::FaultRule::once(
        "POST",
        &format!("/{}/titus-cut.git/git-upload-pack", seeded::USER),
        tc_door43_fake::Fault::BreakOff { after: 64 },
    ));
    let report = sync(&a, &door43).await;
    assert!(
        matches!(
            report.ended,
            Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(_))
        ),
        "{report:?}"
    );
    assert_eq!(words(&a, 1, 2).as_deref(), Some("___"));
    synced(&sync(&a, &door43).await);
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    a.close().unwrap();
    b.close().unwrap();
}

/// §6.4 Y6: a push whose reply is cut off was applied on Door43 but not confirmed; the next
/// sync finds Door43's branch at this computer's commit and confirms it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_push_whose_reply_is_cut_off_is_sent_not_confirmed_and_the_next_sync_confirms() {
    let door43 = door43("titus-y6").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-y6");
    save(&a, 1, 1, "Paul, a servant of God");
    door43.fake.inject(tc_door43_fake::FaultRule::once(
        "POST",
        &format!("/{}/titus-y6.git/git-receive-pack", seeded::USER),
        tc_door43_fake::Fault::BreakOff { after: 0 },
    ));
    let report = sync(&a, &door43).await;
    assert!(
        matches!(report.ended, Ended::Failed(_)),
        "the push's answer never came: {report:?}"
    );
    assert_eq!(report.confirmed, None);
    assert_eq!(branch_on_door43(&door43, "titus-y6"), head(&a), "applied");
    let again = sync(&a, &door43).await;
    synced(&again);
    assert_eq!(again.confirmed, head(&a).map(|h| h.to_string()));
    a.close().unwrap();
}

/// §9.5: a teammate pushes while this computer's push waits; Door43 refuses the second push
/// as not a fast-forward, the sync fetches again, merges and pushes, and nothing is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_push_that_loses_a_race_fetches_again_and_keeps_both() {
    let door43 = door43("titus-race").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-race");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    save(&b, 1, 2, "in hope, as Juan has it");
    // Ana's work is committed already and Door43 has something new for her (an edit of a
    // file the app does not own), so the one commit her sync makes is its merge, after the
    // fetch. It waits there while Juan pushes, so Ana's push loses the race. The store's hold
    // stops a known step; the fake's Hold of the push hung under load.
    a.checkpoint(tc_store::CheckpointReason::Other("before the sync".into()))
        .await
        .unwrap();
    door43_commit(&door43, "titus-race", "README.md", Some(b"# Titus\n"));
    let hooks = ana.store.hooks();
    let point = tc_store::Point::BeforeHeadUpdate;
    hooks.hold(point);
    let teammate = async {
        held_at(hooks, point, 1).await;
        let report = sync(&b, &door43).await;
        hooks.release(point);
        report
    };
    let (ana_report, juan_report) = tokio::join!(sync(&a, &door43), teammate);
    synced(&juan_report);
    synced(&ana_report);
    assert!(ana_report.raced >= 1, "{ana_report:?}");
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    synced(&sync(&b, &door43).await);
    assert_eq!(words(&b, 1, 1).as_deref(), Some("Paul, as Ana has it"));
    a.close().unwrap();
    b.close().unwrap();
}

/// gap-tc4-straggler-sync-safety state 3b, owner ruling 2026-10-24 ("recreate it"): Door43's
/// branch was deleted by its owner. The sync pushes this copy as the branch again, as tC4
/// does, and the report says so, so the person can tell the team to sync.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_branch_this_sync_recreated_is_reported() {
    let door43 = door43("titus-gone").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-gone");
    synced(&sync(&a, &door43).await);
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, "titus-gone")).unwrap();
    bare.find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
    save(&a, 1, 1, "Paul, a servant of God");
    let report = sync(&a, &door43).await;
    synced(&report);
    assert!(report.recreated, "{report:?}");
    let local = git2::Repository::open(a.facts().git_dir.unwrap())
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    assert_eq!(branch_on_door43(&door43, "titus-gone"), Some(local));
    assert!(!sync(&a, &door43).await.recreated, "said once");
    a.close().unwrap();
}

/// INV-RECREATED-IS-THIS-SYNC-S (#983): Door43's branch is gone when Ana's sync reads it, and
/// Juan's sync makes it again before her push lands. Her push loses the race, her next read
/// finds his branch, and her report does not say her copy put the branch back: his does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teammate_s_recreated_branch_is_not_reported_as_ours() {
    let door43 = door43("titus-theirs").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-theirs");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    save(&b, 1, 2, "in hope, as Juan has it");
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, "titus-theirs")).unwrap();
    bare.find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
    // A sync that finds no branch goes from its read straight to its push, with no step of
    // the store between, so Door43 holds the push's first request: Ana has read by then.
    door43.fake.inject(
        tc_door43_fake::FaultRule::once(
            "GET",
            &format!("/{}/titus-theirs.git/info/refs", seeded::USER),
            tc_door43_fake::Fault::Hold,
        )
        .with_query("git-receive-pack"),
    );
    let teammate = async {
        let start = std::time::Instant::now();
        while door43.fake.held() == 0 {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(60),
                "Ana's push never reached Door43"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let report = sync(&b, &door43).await;
        door43.fake.release_held();
        report
    };
    let (ana_report, juan_report) = tokio::join!(sync(&a, &door43), teammate);
    synced(&juan_report);
    assert!(juan_report.recreated, "{juan_report:?}");
    synced(&ana_report);
    assert!(ana_report.raced >= 1, "{ana_report:?}");
    assert!(
        !ana_report.recreated,
        "INV-RECREATED-IS-THIS-SYNC-S: {ana_report:?}"
    );
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    a.close().unwrap();
    b.close().unwrap();
}

/// §9.6 Join: a teammate gets the project from Door43. It opens with Ana's text and the same
/// book file bytes, and their next syncs carry each other's work.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_joined_project_holds_the_teams_work_and_syncs_both_ways() {
    let door43 = door43("titus-join").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    connect(&a, &door43, "titus-join");
    synced(&sync(&a, &door43).await);

    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/titus-join", seeded::USER).parse().unwrap();
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(words(&b, 1, 1).as_deref(), Some("Paul, as Ana has it"));
    assert_ne!(b.facts().device, a.facts().device, "a device of its own");
    let restored: Vec<_> = b
        .notices()
        .into_iter()
        .filter(|n| {
            matches!(
                n.notice,
                tc_journal::fold::Notice::PackRestored { .. }
                    | tc_journal::fold::Notice::FixedFileRestored { .. }
            )
        })
        .collect();
    assert!(
        restored.is_empty(),
        "every file came from the tree: {restored:?}"
    );
    let usfm = "ingredients/TIT.usfm";
    assert_eq!(
        std::fs::read(folder_a.join(usfm)).unwrap(),
        std::fs::read(folder_b.join(usfm)).unwrap()
    );
    let file = b.sync_file().await.unwrap().expect(".tc/sync.json");
    assert_eq!(file.branch, "main");
    save(&b, 1, 2, "in hope, as Juan has it");
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    a.close().unwrap();
    b.close().unwrap();
}

/// §9.6 Share: a new repository, the project connected to it, and its history pushed and
/// confirmed; a second share with the same name is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn share_makes_the_repository_and_pushes_the_project() {
    let door43 = door43("unused-share").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    save(&a, 1, 1, "Paul, a servant of God");
    let name: tc_door43::NewRepoName = "en_tit_ana".parse().unwrap();
    let (created, report) = tc_sync::share(
        &a,
        &door43.client,
        &door43.session,
        &NewRepoOwner::SignedInUser,
        &name,
        Visibility::Public,
        &NoPause,
        || {},
    )
    .await
    .unwrap();
    assert_eq!(created.repo.name.as_str(), "en_tit_ana");
    synced(&report);
    assert_eq!(branch_on_door43(&door43, "en_tit_ana"), head(&a));
    let again = tc_sync::share(
        &a,
        &door43.client,
        &door43.session,
        &NewRepoOwner::SignedInUser,
        &name,
        Visibility::Public,
        &NoPause,
        || panic!("nothing is pushed under a name that exists"),
    )
    .await;
    assert!(
        matches!(again, Err(tc_sync::ShareError::NameExists)),
        "{again:?}"
    );
    a.close().unwrap();
}

/// Commits on Door43's branch with no translationCore trailer, as another tool (or Door43's
/// own editor) makes, and the change it makes to `path`.
fn commit_by_another_tool(
    door43: &Door43,
    name: &str,
    path: &str,
    edit: impl Fn(&[u8]) -> Vec<u8>,
) {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    let head = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let tree = head.tree().unwrap();
    let old = bare
        .find_blob(tree.get_path(Path::new(path)).unwrap().id())
        .unwrap()
        .content()
        .to_vec();
    let blob = bare.blob(&edit(&old)).unwrap();
    let mut update = git2::build::TreeUpdateBuilder::new();
    update.upsert(path, blob, git2::FileMode::Blob);
    let tree = bare
        .find_tree(update.create_updated(&bare, &tree).unwrap())
        .unwrap();
    let sig = git2::Signature::now("jdoe", "jdoe@example.org").unwrap();
    bare.commit(
        Some("refs/heads/main"),
        &sig,
        &sig,
        "Edit TIT.usfm",
        &tree,
        &[&head],
    )
    .unwrap();
}

/// `rulings/2026-10-22-H18.md` B and delta L152: a book changed on Door43 with another tool
/// is reported once, by its author and commit; the project keeps its own text, and the
/// sync's merge puts translationCore's file back on Door43.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_door43_edit_by_another_tool_is_reported_once() {
    let door43 = door43("titus-web").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    save(&a, 1, 1, "Paul, a servant of God");
    connect(&a, &door43, "titus-web");
    synced(&sync(&a, &door43).await);
    let ours = std::fs::read(folder.join("ingredients/TIT.usfm")).unwrap();
    commit_by_another_tool(&door43, "titus-web", "ingredients/TIT.usfm", |bytes| {
        String::from_utf8_lossy(bytes)
            .replace("Paul, a servant of God", "Paul, a slave of God")
            .into_bytes()
    });
    let report = sync(&a, &door43).await;
    synced(&report);
    assert_eq!(
        report.other_tools.len(),
        1,
        "INV-ONLY-TRANSLATIONCORE-MERGES: {report:?}"
    );
    assert_eq!(report.other_tools[0].author, "jdoe");
    assert_eq!(report.other_tools[0].books, [BookId::Titus]);
    assert_eq!(words(&a, 1, 1).as_deref(), Some("Paul, a servant of God"));
    assert_eq!(
        std::fs::read(folder.join("ingredients/TIT.usfm")).unwrap(),
        ours
    );
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, "titus-web")).unwrap();
    let tip = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let on_door43 = bare
        .find_blob(
            tip.get_path(Path::new("ingredients/TIT.usfm"))
                .unwrap()
                .id(),
        )
        .unwrap()
        .content()
        .to_vec();
    assert_eq!(
        on_door43, ours,
        "the merge puts translationCore's file back on Door43"
    );
    let again = sync(&a, &door43).await;
    synced(&again);
    assert!(again.other_tools.is_empty(), "said once: {again:?}");
    a.close().unwrap();
}

/// INV-OWN-WORK-NEVER-REVERTED: both computers change one verse; the sync keeps both
/// versions as a conflict, lists it as new, and says who sent the changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_versions_of_one_verse_are_a_listed_conflict_after_sync() {
    let door43 = door43("titus-both").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-both");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    save(&b, 1, 1, "Paul, as Juan has it");
    synced(&sync(&b, &door43).await);
    let report = sync(&a, &door43).await;
    synced(&report);
    assert_eq!(report.new_conflicts.len(), 1, "{report:?}");
    assert!(report.received_by.values().sum::<u32>() > 0, "{report:?}");
    let snapshot = a.snapshot();
    let conflict = snapshot
        .fold()
        .conflicts()
        .next()
        .expect("a conflict")
        .clone();
    let texts: Vec<String> = conflict
        .candidates
        .iter()
        .filter_map(|c| match &c.value {
            Record::Verse {
                value: VerseValue::Text { words, .. },
                ..
            } => Some(words.clone()),
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&"Paul, as Ana has it".to_owned()),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Paul, as Juan has it".to_owned()),
        "{texts:?}"
    );
    a.close().unwrap();
    b.close().unwrap();
}

/// Every file under `ingredients/` and `metadata.json`, by path.
fn project_files(folder: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![folder.join("ingredients")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(folder)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out.insert(
        "metadata.json".into(),
        std::fs::read(folder.join("metadata.json")).unwrap(),
    );
    out
}

/// J26: three computers, each with its own saves, converge through Door43 with the same
/// project files byte for byte (INV-SYNC-CONVERGES).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn three_devices_converge_with_byte_identical_derived_files() {
    let door43 = door43("titus-three").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-three");
    synced(&sync(&a, &door43).await);
    let repo: tc_door43::RepoRef = format!("{}/titus-three", seeded::USER).parse().unwrap();
    let mut others = Vec::new();
    for name in ["juan", "maria"] {
        let computer = computer(dir.path(), name);
        let folder = tc_sync::join(
            &computer.store,
            &door43.client,
            Some(&door43.session),
            &repo,
            "Titus",
            through,
        )
        .await
        .unwrap()
        .folder;
        others.push((computer, folder));
    }
    let b = open(&others[0].0, &others[0].1);
    let c = open(&others[1].0, &others[1].1);
    save(&a, 1, 1, "Paul, as Ana has it");
    save(&b, 1, 2, "in hope, as Juan has it");
    save(&c, 1, 3, "in his time, as Maria has it");
    for handle in [&a, &b, &c, &a, &b] {
        synced(&sync(handle, &door43).await);
    }
    for handle in [&a, &b, &c] {
        assert_eq!(words(handle, 1, 1).as_deref(), Some("Paul, as Ana has it"));
        assert_eq!(
            words(handle, 1, 2).as_deref(),
            Some("in hope, as Juan has it")
        );
        assert_eq!(
            words(handle, 1, 3).as_deref(),
            Some("in his time, as Maria has it")
        );
    }
    a.close().unwrap();
    b.close().unwrap();
    c.close().unwrap();
    let first = project_files(&folder_a);
    for (_, folder) in &others {
        let files = project_files(folder);
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            first.keys().collect::<Vec<_>>()
        );
        for (path, bytes) in &first {
            assert_eq!(&files[path], bytes, "{path} differs");
        }
    }
}

/// A commit on Door43's branch with no translationCore trailer that sets `path` to `bytes`, or
/// removes it.
fn door43_commit(door43: &Door43, name: &str, path: &str, bytes: Option<&[u8]>) {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    let head = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let mut update = git2::build::TreeUpdateBuilder::new();
    match bytes {
        Some(bytes) => {
            let blob = bare.blob(bytes).unwrap();
            update.upsert(path, blob, git2::FileMode::Blob);
        }
        None => {
            update.remove(path);
        }
    }
    let tree = bare
        .find_tree(update.create_updated(&bare, &head.tree().unwrap()).unwrap())
        .unwrap();
    let sig = git2::Signature::now("owner", "owner@example.org").unwrap();
    bare.commit(
        Some("refs/heads/main"),
        &sig,
        &sig,
        "web edit",
        &tree,
        &[&head],
    )
    .unwrap();
}

fn on_door43(door43: &Door43, name: &str, path: &str) -> Option<Vec<u8>> {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    let tree = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let entry = tree.get_path(Path::new(path)).ok()?;
    Some(bare.find_blob(entry.id()).unwrap().content().to_vec())
}

/// §9.4: a file the app does not own (a README, a style guide) is Door43's: an edit made on
/// Door43 stays after a sync, and a file deleted on Door43 stays deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_the_app_does_not_own_follows_door43() {
    let door43 = door43("titus-readme").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-readme");
    synced(&sync(&a, &door43).await);
    door43_commit(&door43, "titus-readme", "README.md", Some(b"# Titus\n"));
    save(&a, 1, 1, "Paul");
    synced(&sync(&a, &door43).await);
    assert_eq!(
        on_door43(&door43, "titus-readme", "README.md").as_deref(),
        Some(&b"# Titus\n"[..])
    );
    door43_commit(
        &door43,
        "titus-readme",
        "README.md",
        Some(b"# Titus, by the team\n"),
    );
    save(&a, 1, 2, "in hope");
    synced(&sync(&a, &door43).await);
    assert_eq!(
        on_door43(&door43, "titus-readme", "README.md").as_deref(),
        Some(&b"# Titus, by the team\n"[..]),
        "the edit made on Door43 stays"
    );
    door43_commit(&door43, "titus-readme", "README.md", None);
    save(&a, 1, 3, "in his time");
    synced(&sync(&a, &door43).await);
    assert_eq!(
        on_door43(&door43, "titus-readme", "README.md"),
        None,
        "the file deleted on Door43 stays deleted"
    );
    a.close().unwrap();
}

/// Owner ruling "carry, skip on disk": foreign files whose names Windows cannot write, or
/// that Windows or macOS would store as one, travel in the exchange file byte for byte, and
/// a project made from the file writes none of them and lists them all.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreign_files_windows_cannot_write_are_carried_and_not_written() {
    let door43 = door43("titus-foreign").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-foreign");
    synced(&sync(&a, &door43).await);
    for (path, bytes) in [
        (".gitea/con.txt", &b"device name"[..]),
        ("A.md", b"upper"),
        ("a.md", b"lower"),
        ("README.md", b"# Titus\n"),
    ] {
        door43_commit(&door43, "titus-foreign", path, Some(bytes));
    }
    save(&a, 1, 1, "Paul");
    synced(&sync(&a, &door43).await);
    let stick = dir.path().join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    let exported = tc_sync::exchange::export(&a, &stick, "Ana")
        .await
        .unwrap()
        .path;
    a.close().unwrap();

    let mut zip = zip::ZipArchive::new(std::fs::File::open(&exported).unwrap()).unwrap();
    let mut carried = Vec::new();
    zip.by_name(".tc-root/.gitea/con.txt")
        .unwrap()
        .read_to_end(&mut carried)
        .unwrap();
    assert_eq!(carried, b"device name", "the bytes travel as they are");
    assert!(zip.by_name(".tc-root/A.md").is_ok() && zip.by_name(".tc-root/a.md").is_ok());

    let juan = computer(dir.path(), "juan");
    let made = tc_sync::exchange::receive_new(&juan.store, &exported, "Titus").unwrap();
    assert_eq!(made.not_written, [".gitea/con.txt", "A.md", "a.md"]);
    for path in made.not_written.iter() {
        assert!(!made.folder.join(path).exists(), "{path}");
    }
    assert!(made.folder.join("README.md").is_file());
    let b = open(&juan, &made.folder);
    assert_eq!(words(&b, 1, 1).as_deref(), Some("Paul"));
    // The new project keeps them in its history: a later export (which checkpoints first)
    // carries all three again, byte for byte, and the folder still lacks them.
    save(&b, 1, 2, "in hope");
    let again = tc_sync::exchange::export(&b, &stick, "Juan")
        .await
        .unwrap()
        .path;
    let missing: Vec<_> = b
        .notices()
        .into_iter()
        .filter(|n| {
            matches!(
                n.notice,
                tc_journal::fold::Notice::CarriedBytesMissing { .. }
            )
        })
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    b.close().unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&again).unwrap()).unwrap();
    for (path, bytes) in [
        (".gitea/con.txt", &b"device name"[..]),
        ("A.md", b"upper"),
        ("a.md", b"lower"),
    ] {
        let mut carried = Vec::new();
        zip.by_name(&format!(".tc-root/{path}"))
            .unwrap()
            .read_to_end(&mut carried)
            .unwrap();
        assert_eq!(carried, bytes, "{path}");
        assert!(!made.folder.join(path).exists(), "{path}");
    }
}

/// Owner ruling "carry, skip on disk": a join writes no foreign file whose name Windows
/// cannot write, lists it, and the file is no deletion: the next sync leaves it on Door43.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_join_skips_a_foreign_file_and_the_next_sync_keeps_it() {
    let door43 = door43("titus-skip").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-skip");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    door43_commit(&door43, "titus-skip", "notes~1.md", Some(b"short name"));

    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/titus-skip", seeded::USER).parse().unwrap();
    let joined = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap();
    assert_eq!(joined.not_written, ["notes~1.md"]);
    assert!(!joined.folder.join("notes~1.md").exists());
    let b = open(&juan, &joined.folder);
    save(&b, 1, 1, "Paul, as Juan has it");
    synced(&sync(&b, &door43).await);
    b.close().unwrap();
    assert_eq!(
        on_door43(&door43, "titus-skip", "notes~1.md").as_deref(),
        Some(&b"short name"[..]),
        "a file not written is not a deletion"
    );
}

/// INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING (#1013): the gate reads the fetched files before the
/// project is placed; a gate that stops the join adds no project and leaves no staging folder
/// for the next start to report; the next join of the same repository makes the one project.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gate_that_stops_the_join_adds_no_project_and_leaves_no_part_copy() {
    let door43 = door43("titus-gate").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-gate");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();

    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/titus-gate", seeded::USER).parse().unwrap();
    let entries = |c: &Computer| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&c.projects)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let before = entries(&juan);
    let seen = std::sync::Mutex::new(None);
    let derived = std::sync::Mutex::new(None);
    let stopped = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        async |fetched: &tc_sync::Fetched<'_>| {
            // The gate runs with the files in the staging folder and nothing placed.
            *seen.lock().unwrap() = Some((
                fetched.file("metadata.json").is_some(),
                fetched.file("no/such/file").is_some(),
                juan.projects.join("Titus").exists(),
            ));
            // A derived file comes from the fetched journal: for a repository nobody edited,
            // it is the file Door43 holds, byte for byte.
            let titus = tc_journal::fold::DerivedFile::Usfm(BookId::Titus);
            let made = fetched.derived(&titus);
            *derived.lock().unwrap() =
                Some(made.is_some() && made.as_deref() == fetched.file(&titus.path()));
            Err("not ready")
        },
    )
    .await;
    assert!(
        matches!(stopped, Err(tc_sync::JoinStop::Gate("not ready"))),
        "{stopped:?}"
    );
    assert_eq!(*seen.lock().unwrap(), Some((true, false, false)));
    assert_eq!(
        *derived.lock().unwrap(),
        Some(true),
        "the gate reads the book as the fetched journal makes it"
    );
    assert_eq!(
        entries(&juan),
        before,
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: no project and no staging folder"
    );

    let joined = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap();
    assert_eq!(joined.folder, juan.projects.join("Titus"));
}

/// PLAN Q8: the merge fails after the teammate's work was taken in (here, before the branch
/// moves); the sync reports a failure after intake, the work stays, and the next sync ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_merge_that_fails_after_intake_says_the_work_was_kept() {
    let door43 = door43("titus-q8").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-q8");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    save(&b, 1, 2, "in hope, as Juan has it");
    synced(&sync(&b, &door43).await);
    let a = open(&ana, &folder_a);
    ana.store
        .hooks()
        .fail(tc_store::Point::BeforeHeadUpdate, tc_store::Failure::Stop);
    let report = sync(&a, &door43).await;
    assert!(
        matches!(
            report.ended,
            Ended::Failed(tc_api::refusal::SyncFailure::AfterIntake(_))
        ),
        "{report:?}"
    );
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    ana.store.hooks().heal(tc_store::Point::BeforeHeadUpdate);
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    b.close().unwrap();
}

fn username_of(handle: &ProjectHandle) -> Option<String> {
    match handle
        .snapshot()
        .fold()
        .projected(&RecordKey::DeviceProfile(handle.facts().device))
    {
        Some(Record::DeviceProfile { value, .. }) => {
            value.door43_username.map(|u| u.as_str().to_owned())
        }
        _ => None,
    }
}

/// A session of another account; `record_username` reads only its name.
fn session_as(user: &str) -> Session {
    Session {
        username: user.parse().unwrap(),
        token: tc_door43::Token::new("a-token-of-another-account".to_owned()).unwrap(),
    }
}

/// Q7 and #680: the username is written once, after a sync and the name notice, and another
/// account signing in later does not change it; without the notice nothing is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn username_written_once_after_first_successful_fetch() {
    let door43 = door43("titus-name").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-name");
    assert!(matches!(
        tc_sync::record_username(&a, &door43.session).await,
        Err(tc_sync::UsernameError::NotSynced)
    ));
    synced(&sync(&a, &door43).await);
    // share_no_username_without_consent: the sync alone writes no name.
    assert_eq!(username_of(&a), None);
    assert!(tc_sync::record_username(&a, &door43.session).await.unwrap());
    assert_eq!(username_of(&a).as_deref(), Some(seeded::USER));
    let other = session_as("juan-p");
    assert!(!tc_sync::record_username(&a, &other).await.unwrap());
    assert_eq!(username_of(&a).as_deref(), Some(seeded::USER), "first wins");
    a.close().unwrap();
}

/// #161: a folder copied to another computer copies the name; the first signed-in sync there
/// replaces it with the account that signs in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copied_username_is_replaced_by_the_first_signed_in_fetch() {
    let door43 = door43("titus-copied").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-copied");
    synced(&sync(&a, &door43).await);
    tc_sync::record_username(&a, &door43.session).await.unwrap();
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    assert_eq!(username_of(&b).as_deref(), Some(seeded::USER), "copied");
    synced(&sync(&b, &door43).await);
    let other = session_as("juan-p");
    assert!(tc_sync::record_username(&b, &other).await.unwrap());
    assert_eq!(username_of(&b).as_deref(), Some("juan-p"));
    b.close().unwrap();
}

/// INV-PUSH-IS-NEVER-FORCED: a push refspec is built from branch names only, so one that
/// would force cannot be made.
#[test]
fn push_is_never_forced() {
    use tc_door43::FastForwardRefspec;
    assert_eq!(
        FastForwardRefspec::branch("main").unwrap().as_str(),
        "refs/heads/main:refs/heads/main"
    );
    for bad in [
        "+main",
        "-main",
        "main:other",
        "ma in",
        "",
        "..",
        "main.lock",
    ] {
        assert!(FastForwardRefspec::branch(bad).is_err(), "{bad:?}");
    }
}

/// §9.2 N1 and #813/#821: a repository still in tC4's team format is blocked before anything
/// is taken or sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tc4_team_repository_is_blocked_and_nothing_changes() {
    let door43 = door43("titus-tc4").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-tc4");
    synced(&sync(&a, &door43).await);
    // A tC4 computer turns the repository back into its team format.
    door43_commit(&door43, "titus-tc4", "ingredients/tc/format.json", None);
    door43_commit(
        &door43,
        "titus-tc4",
        "ingredients/checking/journal/0001.json",
        Some(b"{}"),
    );
    let tip = on_door43_tip(&door43, "titus-tc4");
    save(&a, 1, 1, "Paul");
    let report = sync(&a, &door43).await;
    assert_eq!(
        report.ended,
        Ended::Failed(tc_api::refusal::SyncFailure::Blocked(
            tc_api::refusal::SyncBlock::Tc4TeamRepository
        )),
        "{report:?}"
    );
    assert_eq!(on_door43_tip(&door43, "titus-tc4"), tip, "nothing sent");
    let git = git2::Repository::open(a.facts().git_dir.unwrap()).unwrap();
    let last = git.find_commit(head(&a).unwrap()).unwrap();
    assert_eq!(last.parent_count(), 1, "no merge commit");
    a.close().unwrap();
}

fn on_door43_tip(door43: &Door43, name: &str) -> git2::Oid {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    bare.refname_to_id("refs/heads/main").unwrap()
}

/// TC4-REQUEST-MOVED-NOTICE: `ingredients/tc/moved.json`, written once by the team move, is
/// never rewritten or deleted by a sync.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_never_rewrites_or_deletes_moved_json() {
    let door43 = door43("titus-moved").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-moved");
    synced(&sync(&a, &door43).await);
    let moved = br#"{"format":"tc-moved","version":1,"to":"https://git.door43.org/team/titus"}"#;
    door43_commit(
        &door43,
        "titus-moved",
        "ingredients/tc/moved.json",
        Some(moved),
    );
    for v in 1..=2 {
        save(&a, 1, v, "a verse");
        synced(&sync(&a, &door43).await);
        assert_eq!(
            on_door43(&door43, "titus-moved", "ingredients/tc/moved.json").as_deref(),
            Some(&moved[..]),
            "sync {v}"
        );
    }
    a.close().unwrap();
}

/// An empty repository of the seeded user made as Door43 makes one that was migrated or made
/// long ago: its default branch is `master`.
async fn door43_with_master(name: &str, private: bool) -> Door43 {
    let fake = FakeDoor43::start_seeded().await.unwrap();
    fake.add_repo(tc_door43_fake::RepoSeed {
        owner: seeded::USER.to_owned(),
        name: name.to_owned(),
        subject: String::new(),
        language: String::new(),
        topics: Vec::new(),
        private,
        commits: Vec::new(),
    })
    .await
    .unwrap();
    let switch = InternetSwitch::new();
    switch.turn_on();
    let client = Door43Client::new(fake.url().parse().unwrap(), switch).unwrap();
    let credentials =
        Credentials::new(seeded::USER, Password::new(seeded::PASSWORD.to_owned())).unwrap();
    let session = client
        .mint_token(
            &credentials,
            &"translationCore".parse().unwrap(),
            &TokenScope::FOR_SHARING,
        )
        .await
        .unwrap();
    Door43 {
        fake,
        client,
        session,
    }
}

fn ref_on_door43(door43: &Door43, name: &str, refname: &str) -> Option<git2::Oid> {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    bare.refname_to_id(refname).ok()
}

/// Waits until the store's threads have stopped at `point` `n` times while it was held. A sync
/// that never gets there fails the test instead of hanging it.
async fn held_at(hooks: &tc_store::Hooks, point: tc_store::Point, n: u64) {
    let start = std::time::Instant::now();
    while hooks.reached(point) < n {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(60),
            "the sync never stopped at {point:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Runs a store command that waits for its reply from inside a test's runtime.
fn blocking<T>(f: impl FnOnce() -> T) -> T {
    tokio::task::block_in_place(f)
}

/// L30 (sync-design §9.2): a repository whose default branch is `master` syncs on `master`.
/// The branch is recorded at connect and at join, and neither side makes a `main`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_master_branch() {
    let door43 = door43_with_master("titus-master", false).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    let repo: tc_door43::RepoRef = format!("{}/titus-master", seeded::USER).parse().unwrap();
    blocking(|| {
        tokio::runtime::Handle::current().block_on(tc_sync::connect(
            &a,
            door43.client.server(),
            &repo,
            "master",
        ))
    })
    .unwrap();
    synced(&sync(&a, &door43).await);
    assert_eq!(
        ref_on_door43(&door43, "titus-master", "refs/heads/master"),
        head(&a)
    );
    assert_eq!(
        ref_on_door43(&door43, "titus-master", "refs/heads/main"),
        None
    );
    let juan = computer(dir.path(), "juan");
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(b.sync_file().await.unwrap().unwrap().branch, "master");
    save(&b, 1, 2, "in hope, as Juan has it");
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    assert_eq!(
        ref_on_door43(&door43, "titus-master", "refs/heads/main"),
        None
    );
    a.close().unwrap();
    b.close().unwrap();
}

/// L31 (sync-design §9.1): a private repository syncs and joins, because the fetch and the
/// join send the account's token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_private_repository() {
    let door43 = door43_with_master("titus-private", true).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    let repo: tc_door43::RepoRef = format!("{}/titus-private", seeded::USER).parse().unwrap();
    blocking(|| {
        tokio::runtime::Handle::current().block_on(tc_sync::connect(
            &a,
            door43.client.server(),
            &repo,
            "master",
        ))
    })
    .unwrap();
    synced(&sync(&a, &door43).await);
    let juan = computer(dir.path(), "juan");
    let anonymous = tc_sync::join(&juan.store, &door43.client, None, &repo, "Titus", through).await;
    assert!(anonymous.is_err(), "a private repository is not public");
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(words(&b, 1, 1).as_deref(), Some("Paul, as Ana has it"));
    save(&b, 1, 2, "in hope, as Juan has it");
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    let fetches: Vec<_> = door43
        .fake
        .requests()
        .into_iter()
        .filter(|r| r.path.ends_with("/titus-private.git/git-upload-pack"))
        .collect();
    assert!(!fetches.is_empty());
    assert!(
        fetches
            .iter()
            .all(|r| r.authorization != tc_door43_fake::AuthSeen::None),
        "{fetches:?}"
    );
    a.close().unwrap();
    b.close().unwrap();
}

/// Puts a pre-receive hook in Door43's copy of `name` that refuses every push with `text`, as
/// Gitea refuses a push to a protected branch.
fn protect(door43: &Door43, name: &str, text: &str) {
    let hook = door43
        .fake
        .git_dir(seeded::USER, name)
        .join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!("#!/bin/sh\ncat >/dev/null\necho '{text}' >&2\nexit 1\n"),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// L20 (F11) and L34: Door43 takes the pack and then refuses the ref (a protected branch).
/// The push returned no error, yet the sync fails with Door43's own words, nothing reads as
/// on Door43, and the confirmed commit stays the last one Door43 really showed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_protected_branch_reported() {
    let door43 = door43("titus-protected").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-protected");
    synced(&sync(&a, &door43).await);
    let confirmed = a.sync_file().await.unwrap().unwrap().confirmed;
    let tip = on_door43_tip(&door43, "titus-protected");
    let words_of_door43 = "Not allowed to push to protected branch main";
    protect(&door43, "titus-protected", words_of_door43);
    save(&a, 1, 1, "Paul, a servant of God");
    let report = sync(&a, &door43).await;
    match &report.ended {
        Ended::Failed(
            tc_api::refusal::SyncFailure::BeforeIntake(tc_api::refusal::SyncRefusal::RefRejected {
                server_message,
            })
            | tc_api::refusal::SyncFailure::AfterIntake(tc_api::refusal::SyncRefusal::RefRejected {
                server_message,
            }),
        ) => assert!(server_message.contains(words_of_door43), "{server_message}"),
        other => panic!("a refused ref read as {other:?}"),
    }
    assert_eq!(report.confirmed, None, "{report:?}");
    assert_eq!(on_door43_tip(&door43, "titus-protected"), tip);
    assert_ne!(head(&a), Some(tip), "the new work is only here");
    assert_eq!(
        a.sync_file().await.unwrap().unwrap().confirmed,
        confirmed,
        "nothing newer reads as on Door43"
    );
    a.close().unwrap();
}

/// L23 (F14): the person saves while a sync runs (here, while its commit waits to move the
/// branch). The saves are taken at once, the sync ends, and the next sync sends them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loss_f14_edits_during_sync_kept() {
    let door43 = door43("titus-during").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-during");
    save(&a, 1, 1, "Paul, a servant of God");
    let hooks = ana.store.hooks();
    hooks.hold(tc_store::Point::BeforeHeadUpdate);
    let editor = async {
        held_at(hooks, tc_store::Point::BeforeHeadUpdate, 1).await;
        // The saves run beside this thread, so a save that waits for the sync fails the test
        // instead of hanging it.
        blocking(|| {
            std::thread::scope(|scope| {
                let (done, saved) = std::sync::mpsc::channel();
                let a = &a;
                scope.spawn(move || {
                    save(a, 1, 2, "saved while the sync ran");
                    save(a, 1, 1, "Paul, changed while the sync ran");
                    let _ = done.send(());
                });
                let in_time = saved.recv_timeout(std::time::Duration::from_secs(60));
                hooks.release(tc_store::Point::BeforeHeadUpdate);
                assert!(in_time.is_ok(), "a save waited for the sync");
            });
        });
    };
    let (report, ()) = tokio::join!(sync(&a, &door43), editor);
    synced(&report);
    assert_eq!(words(&a, 1, 2).as_deref(), Some("saved while the sync ran"));
    assert_eq!(
        words(&a, 1, 1).as_deref(),
        Some("Paul, changed while the sync ran")
    );
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/titus-during", seeded::USER).parse().unwrap();
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(words(&b, 1, 2).as_deref(), Some("saved while the sync ran"));
    assert_eq!(
        words(&b, 1, 1).as_deref(),
        Some("Paul, changed while the sync ran")
    );
    b.close().unwrap();
}

/// L89 (§9.2 N1, N2): `project.json` deleted on Door43 is not another project: the sync
/// goes on and its merge commit puts the file back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_project_json_deleted_on_door43_restored() {
    let door43 = door43("titus-pj").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-pj");
    synced(&sync(&a, &door43).await);
    let ours = std::fs::read(folder.join("ingredients/tc/project.json")).unwrap();
    door43_commit(&door43, "titus-pj", "ingredients/tc/project.json", None);
    save(&a, 1, 1, "Paul");
    synced(&sync(&a, &door43).await);
    assert_eq!(
        on_door43(&door43, "titus-pj", "ingredients/tc/project.json"),
        Some(ours)
    );
    a.close().unwrap();
}

/// L29 (sync-design §9.1): a file the project carries (an audio recording) travels to
/// Door43 and to a teammate who joins, byte for byte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loss_carried_file_travels() {
    let door43 = door43("titus-audio").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    let song = "ingredients/audio/TIT_01_01.mp3";
    let bytes: Vec<u8> = (0..20_000u32).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::create_dir_all(folder_a.join("ingredients/audio")).unwrap();
    std::fs::write(folder_a.join(song), &bytes).unwrap();
    blocking(|| a.focus().wait().unwrap());
    a.wait_idle();
    connect(&a, &door43, "titus-audio");
    synced(&sync(&a, &door43).await);
    assert_eq!(on_door43(&door43, "titus-audio", song), Some(bytes.clone()));
    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/titus-audio", seeded::USER).parse().unwrap();
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Titus",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(std::fs::read(folder_b.join(song)).unwrap(), bytes);
    a.close().unwrap();
    b.close().unwrap();
}

/// An Open Bible Stories project on `computer`, made as a new one is: its details and each
/// story's template base.
fn stories(computer: &Computer) -> PathBuf {
    let mut records = vec![
        Record::ProjectMeta {
            field: MetaField::Name,
            value: Some(json(r#"{"en":"Stories"}"#)),
        },
        Record::ProjectMeta {
            field: MetaField::Languages,
            value: Some(json(
                r#"[{"name":{"en":"English"},"scriptDirection":"ltr","tag":"en"}]"#,
            )),
        },
    ];
    for story in tc_obs::ids::StoryNo::all() {
        records.push(Record::StoryBase {
            story: tc_journal::StoryNo::new(story.get()).unwrap(),
            value: tc_obs::story::seed_story(tc_obs::template::template_story(story)).unwrap(),
        });
    }
    computer
        .store
        .create(&NewProject {
            name: "Stories".into(),
            kind: ProjectKind::Stories,
            records,
            books: Vec::new(),
            texts: Vec::new(),
            stories: Vec::new(),
            carried: Vec::new(),
        })
        .unwrap()
}

fn frame_key(story: u8, frame: u16) -> RecordKey {
    RecordKey::Frame(
        tc_journal::StoryNo::new(story).unwrap(),
        tc_journal::FrameNo::new(frame),
    )
}

fn save_frame(handle: &ProjectHandle, story: u8, frame: u16, text: &str) {
    let shown = handle.mint(&frame_key(story, frame), None).unwrap();
    handle
        .submit(Command::SaveFrame {
            shown,
            text: text.to_owned(),
        })
        .wait()
        .unwrap();
}

fn frame_text(handle: &ProjectHandle, story: u8, frame: u16) -> Option<String> {
    match handle.snapshot().fold().projected(&frame_key(story, frame)) {
        Some(Record::Frame { value, .. }) => Some(format!("{value:?}")),
        _ => None,
    }
}

/// L32 (sync-design §9.1): an Open Bible Stories project shares, joins and syncs both ways
/// as a Bible project does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_sync_obs_project() {
    let door43 = door43("en_obs").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = stories(&ana);
    let a = open(&ana, &folder_a);
    save_frame(&a, 1, 1, "This is how God made everything, as Ana has it.");
    connect(&a, &door43, "en_obs");
    synced(&sync(&a, &door43).await);
    let juan = computer(dir.path(), "juan");
    let repo: tc_door43::RepoRef = format!("{}/en_obs", seeded::USER).parse().unwrap();
    let folder_b = tc_sync::join(
        &juan.store,
        &door43.client,
        Some(&door43.session),
        &repo,
        "Stories",
        through,
    )
    .await
    .unwrap()
    .folder;
    let b = open(&juan, &folder_b);
    assert_eq!(b.facts().kind, ProjectKind::Stories);
    assert_eq!(frame_text(&b, 1, 1), frame_text(&a, 1, 1));
    assert!(
        frame_text(&b, 1, 1).unwrap().contains("as Ana has it"),
        "{:?}",
        frame_text(&b, 1, 1)
    );
    save_frame(
        &b,
        1,
        2,
        "God created the world in six days, as Juan has it.",
    );
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    assert!(
        frame_text(&a, 1, 2)
            .unwrap_or_default()
            .contains("as Juan has it")
    );
    a.close().unwrap();
    b.close().unwrap();
    let story = "ingredients/content/01.md";
    let ours = std::fs::read(folder_a.join(story)).unwrap();
    assert!(String::from_utf8_lossy(&ours).contains("as Juan has it"));
    assert_eq!(ours, std::fs::read(folder_b.join(story)).unwrap());
}

/// The packs on Door43's tip, by path.
fn packs_on_door43(door43: &Door43, name: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    let tree = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let mut out = std::collections::BTreeMap::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        let path = format!("{dir}{}", entry.name().unwrap_or_default());
        if path.starts_with("ingredients/tc/changes/")
            && entry.kind() == Some(git2::ObjectType::Blob)
        {
            out.insert(path, bare.find_blob(entry.id()).unwrap().content().to_vec());
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    out
}

/// L22 (G2) and L45: a teammate's pack reaches Door43 damaged. Each file is checked alone, so
/// the sync goes on: the pack's readable changes are taken, the rest of the team's work
/// with them, and the damaged pack stays on Door43's tip for its owner to repair.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loss_bad_pack_from_teammate_sync_continues() {
    let door43 = door43("titus-bad").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-bad");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let before = packs_on_door43(&door43, "titus-bad");
    save(&b, 1, 2, "in hope, as Juan has it");
    save(&b, 1, 3, "in his time, as Juan has it");
    synced(&sync(&b, &door43).await);
    let juans: Vec<(String, Vec<u8>)> = packs_on_door43(&door43, "titus-bad")
        .into_iter()
        .filter(|(path, _)| !before.contains_key(path))
        .collect();
    assert_eq!(juans.len(), 1, "{juans:?}");
    let (path, bytes) = &juans[0];
    // Door43's copy loses its last bytes: the last change in it no longer reads.
    let damaged = bytes[..bytes.len() - 7].to_vec();
    door43_commit(&door43, "titus-bad", path, Some(&damaged));
    let a = open(&ana, &folder_a);
    save(&a, 1, 1, "Paul, as Ana has it");
    let report = sync(&a, &door43).await;
    synced(&report);
    assert!(report.received.salvaged >= 1, "{report:?}");
    assert_eq!(words(&a, 1, 2).as_deref(), Some("in hope, as Juan has it"));
    assert_eq!(
        on_door43(&door43, "titus-bad", path),
        Some(damaged),
        "the damaged pack stays on the tip"
    );
    // Its owner's sync repairs it from the copy only Juan's computer holds whole.
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    assert_eq!(
        words(&a, 1, 3).as_deref(),
        Some("in his time, as Juan has it")
    );
    a.close().unwrap();
    b.close().unwrap();
}

/// L26 (sync-design §9.3): three computers sync at once. One that loses the race to another's
/// push fetches what is new and pushes again, within its attempts, and all three converge.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_contention_three_devices_converge() {
    let door43 = door43("titus-busy").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-busy");
    synced(&sync(&a, &door43).await);
    let repo: tc_door43::RepoRef = format!("{}/titus-busy", seeded::USER).parse().unwrap();
    let mut others = Vec::new();
    for name in ["juan", "maria"] {
        let computer = computer(dir.path(), name);
        let folder = tc_sync::join(
            &computer.store,
            &door43.client,
            Some(&door43.session),
            &repo,
            "Titus",
            through,
        )
        .await
        .unwrap()
        .folder;
        others.push((computer, folder));
    }
    let b = open(&others[0].0, &others[0].1);
    let c = open(&others[1].0, &others[1].1);
    save(&a, 1, 1, "Paul, as Ana has it");
    save(&b, 1, 2, "in hope, as Juan has it");
    save(&c, 1, 3, "in his time, as Maria has it");
    synced(&sync(&b, &door43).await);
    // Ana's work is committed already, so the only commit her sync makes is its merge of
    // Juan's work, after the fetch. It waits there while Maria pushes, so Ana's push loses
    // the race.
    a.checkpoint(tc_store::CheckpointReason::Other("before the sync".into()))
        .await
        .unwrap();
    let hooks = ana.store.hooks();
    let point = tc_store::Point::BeforeHeadUpdate;
    hooks.hold(point);
    let maria = async {
        held_at(hooks, point, 1).await;
        let report = sync(&c, &door43).await;
        hooks.release(point);
        report
    };
    let (ana_report, maria_report) = tokio::join!(sync(&a, &door43), maria);
    synced(&ana_report);
    synced(&maria_report);
    assert!(ana_report.raced >= 1, "{ana_report:?}");
    for handle in [&b, &c] {
        synced(&sync(handle, &door43).await);
    }
    for handle in [&a, &b, &c] {
        assert_eq!(words(handle, 1, 1).as_deref(), Some("Paul, as Ana has it"));
        assert_eq!(
            words(handle, 1, 2).as_deref(),
            Some("in hope, as Juan has it")
        );
        assert_eq!(
            words(handle, 1, 3).as_deref(),
            Some("in his time, as Maria has it")
        );
    }
    a.close().unwrap();
    b.close().unwrap();
    c.close().unwrap();
}

/// Every file under the project's `ingredients/`, by path relative to the folder.
fn ingredient_paths(folder: &Path) -> Vec<String> {
    project_files(folder)
        .into_keys()
        .filter(|p| p.starts_with("ingredients/") && !p.starts_with("ingredients/tc/"))
        .collect()
}

/// The files of the tip on Door43 under `ingredients/audio/`, whatever the folder's letter
/// case, by path.
fn audio_on_tip(door43: &Door43, name: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    files_on_tip(door43, name, "ingredients/audio/")
}

/// The files of the tip on Door43 whose path, in lower case, starts with `prefix`.
fn files_on_tip(
    door43: &Door43,
    name: &str,
    prefix: &str,
) -> std::collections::BTreeMap<String, Vec<u8>> {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    let tree = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let mut out = std::collections::BTreeMap::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        let path = format!("{dir}{}", entry.name().unwrap_or_default());
        if entry.kind() == Some(git2::ObjectType::Blob) && path.to_lowercase().starts_with(prefix) {
            out.insert(path, bare.find_blob(entry.id()).unwrap().content().to_vec());
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    out
}

/// L79 (§3.3, §7.7): two teammates add a recording whose paths differ only in letter case.
/// Both are kept: on Door43 and on each computer one of them is at a `.case-` path, so on
/// Windows or macOS neither file is written over the other, and the look at the folder
/// records neither as an edit of the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loss_door43_case_alias_never_recorded() {
    let door43 = door43("titus-case").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-case");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    let add = put_outside;
    add(&a, &folder_a, "ingredients/audio/Intro.mp3", b"Ana's intro");
    add(
        &b,
        &folder_b,
        "ingredients/audio/intro.mp3",
        b"Juan's intro",
    );
    synced(&sync(&a, &door43).await);
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    let on_tip = audio_on_tip(&door43, "titus-case");
    let folded: std::collections::BTreeSet<String> =
        on_tip.keys().map(|p| p.to_lowercase()).collect();
    assert_eq!(
        folded.len(),
        on_tip.len(),
        "two paths alias on Door43: {on_tip:?}"
    );
    assert!(on_tip.values().any(|b| b == b"Ana's intro"), "{on_tip:?}");
    assert!(on_tip.values().any(|b| b == b"Juan's intro"), "{on_tip:?}");
    for (handle, folder) in [(&a, &folder_a), (&b, &folder_b)] {
        handle.wait_idle();
        let before: Vec<_> = handle.snapshot().fold().carried_files();
        // Neither recording is a version of the other's path: the project places the two
        // files Door43 holds, and the folder holds them before any look at it.
        let placed: Vec<&str> = before.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(
            placed,
            on_tip.keys().map(String::as_str).collect::<Vec<_>>(),
            "the project places what Door43 holds"
        );
        let paths = ingredient_paths(folder);
        let audio: std::collections::BTreeMap<String, Vec<u8>> = project_files(folder)
            .into_iter()
            .filter(|(p, _)| p.starts_with("ingredients/audio/"))
            .collect();
        assert_eq!(
            audio, on_tip,
            "the folder holds the files Door43 holds, each with its bytes, and no other"
        );
        let folded: std::collections::BTreeSet<String> =
            paths.iter().map(|p| p.to_lowercase()).collect();
        assert_eq!(folded.len(), paths.len(), "two paths alias: {paths:?}");
        let bytes: Vec<Vec<u8>> = paths
            .iter()
            .filter(|p| p.to_lowercase().contains("intro"))
            .map(|p| std::fs::read(folder.join(p)).unwrap())
            .collect();
        assert!(bytes.contains(&b"Ana's intro".to_vec()), "{paths:?}");
        assert!(bytes.contains(&b"Juan's intro".to_vec()), "{paths:?}");
        blocking(|| handle.focus().wait().unwrap());
        handle.wait_idle();
        assert_eq!(
            handle.snapshot().fold().carried_files(),
            before,
            "the look at the folder recorded nothing"
        );
    }
    a.close().unwrap();
    b.close().unwrap();
}

/// §3.3: a teammate's recording under `Audio/` arrives on a computer whose folder is `audio/`.
/// The project keeps two paths, and so does Door43. On Windows or macOS the disk holds both
/// files in one folder: each is still its own path's file, takes its next version, gives its
/// edits to its own record, and `metadata.json` in the folder lists it where the disk holds it
/// (the burrito probe of each computer checks that).
///
/// No computer joins here: a join refuses a tree whose folders differ only in letter case
/// (`JoinError::CollidingPaths`, the "carry, skip on disk" ruling), which is the gap the rule
/// for such folders has to close (#994).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn carried_files_in_folders_that_differ_only_in_case_stay_two_paths() {
    let name = "titus-folder-case";
    let door43 = door43(name).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, name);
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    let put = put_outside;
    let read = |folder: &Path, rel: &str| std::fs::read(folder.join(rel)).unwrap();
    let placed = |handle: &ProjectHandle| -> Vec<String> {
        handle
            .snapshot()
            .fold()
            .carried_files()
            .into_iter()
            .map(|p| p.path)
            .collect()
    };
    let intro = "ingredients/Audio/Intro.mp3";
    let notes = "ingredients/audio/notes.mp3";
    put(&b, &folder_b, notes, b"Juan's notes");
    put(&a, &folder_a, intro, b"Ana's intro");
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    synced(&sync(&b, &door43).await);
    b.wait_idle();
    assert_eq!(read(&folder_b, intro), b"Ana's intro");

    // The teammate's next version reaches the folder.
    put(&a, &folder_a, intro, b"Ana's second take");
    synced(&sync(&a, &door43).await);
    synced(&sync(&b, &door43).await);
    b.wait_idle();
    assert_eq!(read(&folder_b, intro), b"Ana's second take");
    assert_eq!(read(&folder_b, notes), b"Juan's notes");

    // An edit of the file on this computer is a version of the same record.
    put(&b, &folder_b, intro, b"Juan's retake");
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    a.wait_idle();
    assert_eq!(read(&folder_a, intro), b"Juan's retake");
    assert_eq!(read(&folder_a, notes), b"Juan's notes");
    for handle in [&a, &b] {
        assert_eq!(
            placed(handle),
            [intro, notes],
            "two files, each at its path"
        );
    }

    // Door43 holds the project's two paths, whatever the disks of the computers do.
    let on_tip = audio_on_tip(&door43, name);
    assert_eq!(
        on_tip,
        std::collections::BTreeMap::from([
            (intro.to_owned(), b"Juan's retake".to_vec()),
            (notes.to_owned(), b"Juan's notes".to_vec()),
        ])
    );

    // Settled: once every computer has what the others sent, a look at the folders and a
    // sync record nothing, so `metadata.json` as each folder lists it is no outside edit.
    for handle in [&b, &a, &b] {
        synced(&sync(handle, &door43).await);
    }
    let packs = files_on_tip(&door43, name, "ingredients/tc/changes/");
    let settled = |handle: &ProjectHandle| {
        let look = blocking(|| handle.focus().wait().unwrap());
        handle.wait_idle();
        assert_eq!((look.found, look.moved), (Vec::new(), Vec::new()));
        assert_eq!(placed(handle), [intro, notes]);
    };
    for handle in [&a, &b] {
        settled(handle);
        synced(&sync(handle, &door43).await);
    }

    // A build that does not know the ledger's `spelled` field rewrites the ledger without
    // it (`.tc/materialized.json` is outside the format). The next look still takes the file
    // the disk spells otherwise for the one the app placed, not for a new one.
    b.close().unwrap();
    let ledger = folder_b.join(".tc/materialized.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&ledger).unwrap()).unwrap();
    for entry in doc["paths"].as_object_mut().unwrap().values_mut() {
        entry.as_object_mut().unwrap().remove("spelled");
    }
    std::fs::write(&ledger, serde_json::to_vec(&doc).unwrap()).unwrap();
    let b = open(&juan, &folder_b);
    settled(&b);
    synced(&sync(&b, &door43).await);

    // A person changes the folder's letter case by hand, to the other spelling and back. A
    // disk that keeps both folders has nothing to rename. After each look the folder's list
    // names every recording as the disk now holds it, and nothing is recorded.
    let audio = |paths: Vec<String>| -> std::collections::BTreeSet<String> {
        paths
            .into_iter()
            .filter(|p| p.to_lowercase().starts_with("ingredients/audio/"))
            .collect()
    };
    let listed = |folder: &Path| {
        let bytes = std::fs::read(folder.join("metadata.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        audio(
            doc["ingredients"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect(),
        )
    };
    let one_folder = std::fs::canonicalize(folder_b.join("ingredients/Audio")).unwrap()
        == std::fs::canonicalize(folder_b.join("ingredients/audio")).unwrap();
    if one_folder {
        let spelled = std::fs::read_dir(folder_b.join("ingredients"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .find(|name| name.to_lowercase() == "audio")
            .unwrap();
        let other = if spelled == "audio" { "Audio" } else { "audio" };
        let did = |rename: &str, stage: Stage| {
            let rename = rename.to_owned();
            by_hand().insert(folder_b.clone(), HandRename { rename, stage })
        };
        for (from, to) in [(spelled.as_str(), other), (other, spelled.as_str())] {
            let rename = format!("ingredients/{from} to {to}");
            did(&rename, Stage::Begun);
            let renamed = std::fs::rename(
                folder_b.join("ingredients").join(from),
                folder_b.join("ingredients").join(to),
            );
            // Windows may refuse to rename a folder of an open project; a person then cannot
            // make this state either.
            if cfg!(windows) && renamed.is_err() {
                did(&rename, Stage::Refused);
                break;
            }
            renamed.unwrap();
            // A look at the folder now, before the app's look, is one the probe sets aside:
            // read from the real list and ledger, it is the rename the app has not seen.
            let found = tc_burrito::validate_dir(&folder_b);
            assert!(
                found.is_empty() || unseen_rename(&found, &Respelled::read(&folder_b, &found)),
                "{found:?}"
            );
            settled(&b);
            did(&rename, Stage::Looked);
            let on_disk = audio(ingredient_paths(&folder_b));
            assert_eq!(on_disk.len(), 2, "{on_disk:?}");
            assert!(
                on_disk
                    .iter()
                    .all(|p| p.starts_with(&format!("ingredients/{to}/")))
            );
            assert_eq!(
                listed(&folder_b),
                on_disk,
                "the list names the files as the disk does"
            );
        }
        synced(&sync(&b, &door43).await);
    }

    assert_eq!(
        files_on_tip(&door43, name, "ingredients/tc/changes/"),
        packs,
        "no change was recorded"
    );
    assert_eq!(audio_on_tip(&door43, name), on_tip);
    a.close().unwrap();
    b.close().unwrap();
}

/// Days of work made without a connection, one commit a day, on top of what Door43 holds.
async fn offline_days(handle: &ProjectHandle, days: u16) {
    for day in 1..=days {
        save(handle, 1, day, &format!("day {day}"));
        handle
            .checkpoint(tc_store::CheckpointReason::Other(format!("day {day}")))
            .await
            .unwrap();
    }
}

/// The pushes Door43 received for repository `name`.
fn receive_packs(door43: &Door43, name: &str) -> usize {
    let path = format!("/{}/{name}.git/git-receive-pack", seeded::USER);
    door43
        .fake
        .requests()
        .iter()
        .filter(|r| r.method == "POST" && r.path == path)
        .count()
}

/// §9.5, §15 L96: a large push is a chain of commits, each pushed and read back on its own.
/// The connection drops in the second link's reply: the first link stays confirmed, the
/// report names it, and the next sync goes on from what Door43 holds instead of sending
/// everything again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_large_push_chain_resumes() {
    let door43 = door43("titus-chain").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-chain");
    synced(&sync(&a, &door43).await);
    let shared = head(&a).unwrap();
    // Every day's commit passes the bound, so each is a link.
    ana.store.hooks().chain_after(1);
    offline_days(&a, 3).await;
    let tip = head(&a).unwrap();
    let repo = git2::Repository::open(a.facts().git_dir.unwrap()).unwrap();
    // The commits after what Door43 holds, oldest first.
    let mut made = Vec::new();
    let mut at = tip;
    while at != shared {
        made.push(at);
        at = repo.find_commit(at).unwrap().parent_id(0).unwrap();
    }
    made.reverse();
    assert!(made.len() >= 3, "{made:?}");
    let first_link = made[0];

    door43.fake.inject(tc_door43_fake::FaultRule::nth(
        "POST",
        &format!("/{}/titus-chain.git/git-receive-pack", seeded::USER),
        2,
        tc_door43_fake::Fault::BreakOff { after: 0 },
    ));
    let before = receive_packs(&door43, "titus-chain");
    let report = sync(&a, &door43).await;
    assert!(
        matches!(
            report.ended,
            Ended::Failed(tc_api::refusal::SyncFailure::BeforeIntake(
                tc_api::refusal::SyncRefusal::Unreachable
            ))
        ),
        "the second link's answer never came: {report:?}"
    );
    assert_eq!(
        report.confirmed,
        Some(first_link.to_string()),
        "the last link read back"
    );
    assert!(!report.offer_exchange);
    assert_eq!(receive_packs(&door43, "titus-chain") - before, 2);
    assert_eq!(
        branch_on_door43(&door43, "titus-chain"),
        Some(made[1]),
        "the second link landed before its answer was cut"
    );

    let before = receive_packs(&door43, "titus-chain");
    let again = sync(&a, &door43).await;
    synced(&again);
    assert_eq!(again.confirmed, Some(tip.to_string()));
    assert_eq!(
        receive_packs(&door43, "titus-chain") - before,
        made.len() - 2,
        "only the commits Door43 lacked are sent, one push each"
    );
    assert_eq!(branch_on_door43(&door43, "titus-chain"), Some(tip));
    a.close().unwrap();
}

/// §9.5: after three failures of a large push for want of a connection, the report offers the
/// exchange file, though the translator saved between the tries; a sync that gets through
/// forgets them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_large_push_that_keeps_breaking_offers_the_exchange_file() {
    let door43 = door43("titus-weak").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-weak");
    synced(&sync(&a, &door43).await);
    ana.store.hooks().chain_after(1);
    offline_days(&a, 5).await;
    door43.fake.inject(tc_door43_fake::FaultRule {
        times: Some(3),
        ..tc_door43_fake::FaultRule::always(
            "POST",
            &format!("/{}/titus-weak.git/git-receive-pack", seeded::USER),
            tc_door43_fake::Fault::BreakOff { after: 0 },
        )
    });
    let offers: Vec<bool> = {
        let mut offers = Vec::new();
        for n in 1..=3 {
            // The translator keeps working between the tries: each sync's checkpoint makes a
            // new tip, and the push is still the same one.
            save(&a, 2, n, &format!("try {n}"));
            let report = sync(&a, &door43).await;
            assert!(matches!(report.ended, Ended::Failed(_)), "{report:?}");
            offers.push(report.offer_exchange);
        }
        offers
    };
    assert_eq!(offers, [false, false, true]);
    synced(&sync(&a, &door43).await);
    let file = a.sync_file().await.unwrap().unwrap();
    assert_eq!(file.chain_failures, None);
    a.close().unwrap();
}

/// §9.7 `restored`: Door43's branch moved back behind a teammate's push (tC4's
/// sync-ok-restored), so the next sync sends the teammate's change again and says so; a
/// device's profile record is bookkeeping and never counts as received work (Q7).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_sends_again_what_door43_lost_and_never_counts_a_profile() {
    let door43 = door43("titus-restored").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-restored");
    synced(&sync(&a, &door43).await);
    tc_sync::record_username(&a, &door43.session).await.unwrap();
    synced(&sync(&a, &door43).await);
    let before_juan = on_door43_tip(&door43, "titus-restored");
    a.close().unwrap();

    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    save(&b, 1, 2, "in hope, as Juan has it");
    let report = sync(&b, &door43).await;
    synced(&report);
    assert_eq!(
        report.received_by.values().sum::<u32>(),
        0,
        "Ana's profile record is not received work: {report:?}"
    );
    let a = open(&ana, &folder_a);
    let report = sync(&a, &door43).await;
    synced(&report);
    assert_eq!(report.received_by.values().sum::<u32>(), 1, "{report:?}");
    assert_eq!(report.restored, 0, "{report:?}");
    // Door43 loses Juan's push.
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, "titus-restored")).unwrap();
    bare.reference("refs/heads/main", before_juan, true, "moved back")
        .unwrap();
    save(&a, 1, 3, "in his time, as Ana has it");
    let report = sync(&a, &door43).await;
    synced(&report);
    assert_eq!(
        report.restored, 1,
        "Juan's change was sent again: {report:?}"
    );
    assert_eq!(report.received_by.values().sum::<u32>(), 0, "{report:?}");
    let again = sync(&a, &door43).await;
    assert_eq!(again.restored, 0, "{again:?}");
    a.close().unwrap();
    b.close().unwrap();
}

/// §9.5 and owner ruling H5: the branch was deleted on Door43, and the large push that makes
/// it again breaks after its first link. The failed sync cannot say "The project was missing
/// from Door43, so tC4 put your copy back"; the next sync, which finds the branch there, says
/// it once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_branch_put_back_by_a_broken_chain_is_said_by_the_next_sync() {
    let door43 = door43("titus-back").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-back");
    synced(&sync(&a, &door43).await);
    ana.store.hooks().chain_after(1);
    offline_days(&a, 2).await;
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, "titus-back")).unwrap();
    bare.find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
    door43.fake.inject(tc_door43_fake::FaultRule::nth(
        "POST",
        &format!("/{}/titus-back.git/git-receive-pack", seeded::USER),
        2,
        tc_door43_fake::Fault::BreakOff { after: 0 },
    ));
    let report = sync(&a, &door43).await;
    assert!(matches!(report.ended, Ended::Failed(_)), "{report:?}");
    assert!(
        report.confirmed.is_some(),
        "a link made the branch again: {report:?}"
    );
    let again = sync(&a, &door43).await;
    synced(&again);
    assert!(again.recreated, "{again:?}");
    assert!(!sync(&a, &door43).await.recreated, "said once");
    a.close().unwrap();
}

/// The branch on Door43 for `name` is deleted, as its owner does.
fn delete_branch(door43: &Door43, name: &str) {
    let bare = git2::Repository::open(door43.fake.git_dir(seeded::USER, name)).unwrap();
    bare.find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
}

/// INV-RECREATED-IS-THIS-SYNC-S (#983): a broken chain put the branch back and left its mark.
/// The branch is deleted again, and the next sync makes it again and says so. That sync takes
/// the mark with it: the one after has put nothing back and says nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_put_back_mark_does_not_outlive_the_sync_that_says_it() {
    let door43 = door43("titus-twice").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, "titus-twice");
    synced(&sync(&a, &door43).await);
    ana.store.hooks().chain_after(1);
    offline_days(&a, 2).await;
    delete_branch(&door43, "titus-twice");
    door43.fake.inject(tc_door43_fake::FaultRule::nth(
        "POST",
        &format!("/{}/titus-twice.git/git-receive-pack", seeded::USER),
        2,
        tc_door43_fake::Fault::BreakOff { after: 0 },
    ));
    let report = sync(&a, &door43).await;
    assert!(matches!(report.ended, Ended::Failed(_)), "{report:?}");
    assert!(report.confirmed.is_some(), "{report:?}");
    delete_branch(&door43, "titus-twice");
    let again = sync(&a, &door43).await;
    synced(&again);
    assert!(again.recreated, "{again:?}");
    assert!(
        !sync(&a, &door43).await.recreated,
        "INV-RECREATED-IS-THIS-SYNC-S: the mark was left behind"
    );
    a.close().unwrap();
}

/// INV-RECREATED-IS-THIS-SYNC-S (#983), the true case across rounds: the first link of Ana's
/// large push makes the deleted branch again, and Juan pushes before her next link, so her
/// push loses the race. Her next read finds the branch, and her report still says her copy
/// put it back, because it did. Juan's does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_branch_our_first_link_recreated_is_reported_after_a_race() {
    let door43 = door43("titus-link").await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, "titus-link");
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    save(&b, 2, 1, "sound doctrine, as Juan has it");
    ana.store.hooks().chain_after(1);
    offline_days(&a, 2).await;
    delete_branch(&door43, "titus-link");
    // Door43 holds Ana's second push: her first link is on Door43 by then.
    door43.fake.inject(tc_door43_fake::FaultRule::nth(
        "POST",
        &format!("/{}/titus-link.git/git-receive-pack", seeded::USER),
        2,
        tc_door43_fake::Fault::Hold,
    ));
    let teammate = async {
        let start = std::time::Instant::now();
        while door43.fake.held() == 0 {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(60),
                "Ana's second push never reached Door43"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let report = sync(&b, &door43).await;
        door43.fake.release_held();
        report
    };
    let (ana_report, juan_report) = tokio::join!(sync(&a, &door43), teammate);
    synced(&juan_report);
    assert!(!juan_report.recreated, "{juan_report:?}");
    synced(&ana_report);
    assert!(ana_report.raced >= 1, "{ana_report:?}");
    assert!(
        ana_report.recreated,
        "INV-RECREATED-IS-THIS-SYNC-S: {ana_report:?}"
    );
    assert_eq!(
        words(&a, 2, 1).as_deref(),
        Some("sound doctrine, as Juan has it")
    );
    assert!(!sync(&a, &door43).await.recreated, "said once");
    a.close().unwrap();
    b.close().unwrap();
}

/// Ana syncs once, a teammate's newer app then commits `format` as the project's format on
/// Door43, and Ana saves and syncs again. Returns the report, whether Door43's tip moved,
/// and whether Ana's own `format.json` changed.
async fn sync_after_a_teammate_writes_format(
    repo: &str,
    format: &[u8],
) -> (SyncReport, bool, bool) {
    let door43 = door43(repo).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder = titus(&ana);
    let a = open(&ana, &folder);
    connect(&a, &door43, repo);
    synced(&sync(&a, &door43).await);
    door43_commit(&door43, repo, "ingredients/tc/format.json", Some(format));
    let tip = on_door43_tip(&door43, repo);
    let before = std::fs::read(folder.join("ingredients/tc/format.json")).unwrap();
    save(&a, 1, 1, "Paul");
    let report = sync(&a, &door43).await;
    let sent = on_door43_tip(&door43, repo) != tip;
    a.close().unwrap();
    let changed = std::fs::read(folder.join("ingredients/tc/format.json")).unwrap() != before;
    (report, sent, changed)
}

fn blocked_by(report: &SyncReport, format: tc_api::refusal::NewerFormat) -> bool {
    report.ended
        == Ended::Failed(tc_api::refusal::SyncFailure::Blocked(
            tc_api::refusal::SyncBlock::NeedsNewerApp(format),
        ))
}

const MAJOR_2: tc_api::refusal::NewerFormat = tc_api::refusal::NewerFormat::Major { major: 2 };

/// INV-NEWER-MAJOR-REFUSED (§9.2 N1): a teammate on a newer major blocks the sync, and
/// nothing is taken or sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teammate_on_a_newer_major_blocks_the_sync_and_nothing_changes() {
    let format_2 = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/journal/format-2.0.json"),
    )
    .unwrap();
    let (report, sent, changed) =
        sync_after_a_teammate_writes_format("titus-major", &format_2).await;
    assert!(blocked_by(&report, MAJOR_2), "{:?}", report.ended);
    assert!(!sent, "nothing sent");
    assert!(!changed, "nothing taken");
}

/// INV-FORMAT-HEADER-FROZEN: the same when a field this app reads has a shape it cannot
/// parse (§9.2 N1 would otherwise call it damaged and restore this app's format.json over it).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teammate_on_a_newer_major_with_fields_this_app_cannot_parse_blocks_the_sync() {
    let reshaped = br#"{"format":"tc-project","major":2,"minor":0,"minReaderMinor":0,"derivations":"moved","derivedPaths":{}}"#;
    let (report, sent, changed) =
        sync_after_a_teammate_writes_format("titus-reshaped", reshaped).await;
    assert!(
        blocked_by(&report, MAJOR_2),
        "{:?}; sent {sent}; local format.json changed {changed}",
        report.ended
    );
    assert!(!sent, "nothing sent");
    assert!(!changed, "nothing taken");
}

/// §9.2 N1: a teammate whose `minReaderMinor` is above this app's minor blocks the sync too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teammate_on_a_newer_minor_this_app_cannot_write_blocks_the_sync() {
    let format_1_4 = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/journal/format-1.4-read-only.json"),
    )
    .unwrap();
    let (report, sent, changed) =
        sync_after_a_teammate_writes_format("titus-minor", &format_1_4).await;
    let format_1_4 = tc_api::refusal::NewerFormat::ReaderMinor {
        major: 1,
        min_reader_minor: 4,
    };
    assert!(
        blocked_by(&report, format_1_4),
        "{:?}; sent {sent}; local format.json changed {changed}",
        report.ended
    );
    assert!(!sent, "nothing sent");
}

const FORMAT_JSON: &str = "ingredients/tc/format.json";

/// INV-FORMAT-RESTORED-AND-SAID (§9.2 N1): Ana and Juan share a project; when `saves`, Juan
/// saves a verse and syncs. Then a hand edit on Door43 sets `format.json` to `lost` (`None`
/// deletes it); when `saves`, Ana saves a verse; and Ana syncs. Checks that the sync ends
/// synced, that Door43's `format.json` is Ana's byte for byte, and that both computers hold
/// both verses after Juan syncs. Returns Ana's report.
async fn sync_after_format_lost_on_door43(
    repo: &str,
    lost: Option<&[u8]>,
    saves: bool,
) -> SyncReport {
    let door43 = door43(repo).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, repo);
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    if saves {
        save(&b, 1, 2, "in hope, as Juan has it");
        synced(&sync(&b, &door43).await);
    }
    door43_commit(&door43, repo, FORMAT_JSON, lost);
    if saves {
        save(&a, 1, 1, "Paul, as Ana has it");
    }
    let report = sync(&a, &door43).await;
    synced(&report);
    let ours = std::fs::read(folder_a.join(FORMAT_JSON)).unwrap();
    assert_eq!(
        on_door43(&door43, repo, FORMAT_JSON),
        Some(ours),
        "restored"
    );
    let juans = sync(&b, &door43).await;
    synced(&juans);
    assert!(!juans.format_restored, "said once: {juans:?}");
    if saves {
        for handle in [&a, &b] {
            assert_eq!(words(handle, 1, 1).as_deref(), Some("Paul, as Ana has it"));
            assert_eq!(
                words(handle, 1, 2).as_deref(),
                Some("in hope, as Juan has it")
            );
        }
    }
    a.close().unwrap();
    b.close().unwrap();
    report
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_format_json_deleted_on_door43_is_restored_and_said() {
    let report = sync_after_format_lost_on_door43("titus-fmt-gone", None, true).await;
    assert!(report.format_restored, "{report:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_format_json_damaged_on_door43_is_restored_and_said() {
    let not_json: &[u8] = b"{\"format\": \"tc-pro";
    let no_header: &[u8] = br#"{"format":"tc-project","major":"one","minReaderMinor":0}"#;
    for (repo, damaged) in [("titus-fmt-text", not_json), ("titus-fmt-head", no_header)] {
        let report = sync_after_format_lost_on_door43(repo, Some(damaged), true).await;
        assert!(report.format_restored, "{repo}: {report:?}");
    }
}

/// The same when losing `format.json` is Door43's only change, and Ana has nothing new: the
/// merge takes in no pack and changes no verse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_format_json_lost_on_door43_alone_is_restored() {
    for (repo, lost) in [
        ("titus-fmt-gone-alone", None),
        ("titus-fmt-text-alone", Some(&b"not json"[..])),
    ] {
        let report = sync_after_format_lost_on_door43(repo, lost, false).await;
        assert!(report.format_restored, "{repo}: {report:?}");
    }
}

/// V5 (a change's parents are in id order, each once), P1, P2 (#1010): Ana and Juan each add
/// the same recording, byte for byte, at one path before they sync, so its record has two
/// heads of one blob. An edit of the file then starts from both, and it is recorded and
/// reaches the teammate. Change ids are random and History lists the two heads by time, so
/// the test uses eight recordings: History's order is not id order for at least one of them
/// in 255 runs of 256.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_of_a_recording_two_teammates_added_alike_is_recorded() {
    let name = "titus-same-bytes";
    let door43 = door43(name).await;
    let dir = tempfile::tempdir().unwrap();
    let ana = computer(dir.path(), "ana");
    let folder_a = titus(&ana);
    let a = open(&ana, &folder_a);
    connect(&a, &door43, name);
    synced(&sync(&a, &door43).await);
    a.close().unwrap();
    let juan = computer(dir.path(), "juan");
    let folder_b = copy_to(&folder_a, &juan);
    let b = open(&juan, &folder_b);
    let a = open(&ana, &folder_a);
    let songs: Vec<String> = (1..=8)
        .map(|n| format!("ingredients/audio/intro-{n}.mp3"))
        .collect();
    for song in &songs {
        put_outside(&a, &folder_a, song, b"the intro");
        put_outside(&b, &folder_b, song, b"the intro");
    }
    synced(&sync(&a, &door43).await);
    synced(&sync(&b, &door43).await);
    synced(&sync(&a, &door43).await);
    let heads = |handle: &ProjectHandle, song: &str| {
        let key = RecordKey::CarriedFile(tc_journal::RepoPath::parse(song).unwrap());
        handle.snapshot().fold().heads(&key)
    };
    for song in &songs {
        assert_eq!(
            heads(&a, song).len(),
            2,
            "{song}: one head from each teammate"
        );
    }
    // The edit is made where the project places the recording, whatever that path is.
    let placed = a.snapshot().fold().carried_files();
    for song in &songs {
        let at = placed.iter().find(|p| p.record.as_str() == song).unwrap();
        put_outside(&a, &folder_a, &at.path, b"the intro, recorded again");
    }
    let again = tc_journal::Md5::of(b"the intro, recorded again");
    for song in &songs {
        assert_eq!(
            heads(&a, song).len(),
            1,
            "{song}: the edit replaced both heads"
        );
        let placed = a.snapshot().fold().carried_files();
        let at: Vec<_> = placed.iter().filter(|p| &p.path == song).collect();
        assert_eq!(at.len(), 1, "{song}: {placed:?}");
        assert_eq!(at[0].md5, again, "{song}: the project holds the edit");
    }
    synced(&sync(&a, &door43).await);
    synced(&sync(&b, &door43).await);
    b.wait_idle();
    for song in &songs {
        assert_eq!(
            std::fs::read(folder_b.join(song)).unwrap(),
            b"the intro, recorded again",
            "{song}: the edit reached the teammate"
        );
    }
    a.close().unwrap();
    b.close().unwrap();
}
