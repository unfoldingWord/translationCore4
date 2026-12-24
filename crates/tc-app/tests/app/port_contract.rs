//! What every sync port must do (UI-2, INV-ONE-PORT-PER-JOB), driven through the app's public
//! API: post `door43/sync` or `door43/open`, follow the job, read the project list and the
//! project's card. The scripted port runs it here; E1a adds the real port's invocation.

use tc_api::ApiError;
use tc_api::account::WebUrl;
use tc_api::door43::{
    OpenDoor43, ProjectName, RepoName, RepoSource, ShareOnDoor43, ShareOwner, SharedRepo,
    SyncProject,
};
use tc_api::editor::SaveVerse;
use tc_api::endpoint::NetKind;
use tc_api::error::Flow;
use tc_api::exchange::{ExchangeFile, Export, HandEditOutcome, HandEdited, Receive, ReceiveNew};
use tc_api::home::{HomeView, List};
use tc_api::ids::RequestId;
use tc_api::ids::{JobId, ProjectRef};
use tc_api::jobs::{JobOutcome, JobState};
use tc_api::refusal::{
    ExchangeRefusal, OpenDoor43Refusal, PinFailure, Refusal, SyncFailure, SyncRefusal,
};
use tc_api::session::Close;
use tc_api::test::ScriptedSync;
use tc_api::write::Stored;
use tc_app::App;
use tc_app::ports::scripted::ScriptedReceive;
use tc_app::wire::token::shown;
use tc_door43_fake::seeded::PARITY_USER;
use tc_journal::Record;
use tc_journal::record::VerseValue;

use super::common::{folder, open_progress, post, rid, tit, until};
use super::sync::{
    World, card_where, card_with_counts, internet_on, script, shared, shared_with, sign_in, synced,
    world_of,
};
use std::sync::Arc;
use tc_door43_fake::{Fault, FaultRule, RepoSeed};

const SAMPLE: &str = "sample_burrito";

/// A port under the contract: how a world is made, and how each case's outcome is arranged.
pub(super) trait SyncPortFixture {
    /// The shared project's world, the internet off and nobody signed in.
    async fn world() -> World;
    /// Whether a successful open writes the project it answers. The scripted port answers a
    /// project the scenario already holds; a real port writes a new one, which the contract
    /// then checks was not listed before.
    const OPEN_WRITES: bool;
    /// The next sync of the sample fails before anything is taken in; the job's error.
    async fn sync_fails_before_intake(w: &World) -> ApiError;
    /// The next open from Door43 succeeds; the project it adds.
    /// The computer that opens from Door43: this one for the scripted port; for a real port a
    /// second one, since a computer that has the project opens no second copy (ruling H14).
    async fn opener(w: &World) -> Opener;
    async fn open_succeeds(w: &World) -> ProjectRef;
    /// The next open from Door43 is refused; the job's error.
    async fn open_refused(w: &World) -> ApiError;
    /// How many syncs and opens reached the port.
    fn calls(w: &World) -> usize;
    /// The next sync of `project` succeeds; `n` makes the arrangement's request id.
    async fn sync_succeeds(w: &World, project: &ProjectRef, n: u8);
    /// The next sync waits, once it reached the port, until [`Self::release_sync`].
    async fn hold_next_sync(w: &World);
    fn release_sync(w: &World);
    /// Whether Door43's copy of the sample holds `words` at Titus 1:1; `None` for a port with
    /// no Door43 behind it.
    async fn door43_holds(w: &World, words: &str) -> Option<bool>;
    /// A world whose sample is not on Door43 yet, for a first share.
    async fn share_world() -> World;
    /// The next share of `project` as `name` succeeds; the repository it ends with.
    async fn share_succeeds(w: &World, project: &ProjectRef, name: &str) -> SharedRepo;
    /// Whether Door43's `name`, opened on this computer as a new project, holds `words` at
    /// Titus 1:1; `None` for a port with no Door43 behind it.
    async fn shared_holds(w: &World, name: &str, words: &str) -> Option<bool>;
}

/// A project of the `shared` scenario that tells stories (#761).
const STORIES: &str = "sample_burrito_obs";

async fn script_synced(w: &World, n: u8, project: &ProjectRef) {
    post(
        &w.t.app,
        &tc_api::test::Script {
            request: rid(n),
            next: tc_api::test::Scripted::Sync {
                project: project.clone(),
                outcome: ScriptedSync::Synced {
                    teammates: None,
                    joined: None,
                    restored: 0,
                    format_restored: false,
                    kinds: Vec::new(),
                },
            },
        },
    )
    .await
    .unwrap();
}

/// Titus 1:1 of `project`, opened for the screens, saved as `words`; then closed.
async fn save_titus_1_1(app: &App, project: &ProjectRef, n: u8, words: &str) {
    save_titus(app, project, 1, n, words).await;
}

/// Titus 1:`verse` of `project`, opened for the screens, saved as `words`; then closed.
async fn save_titus(app: &App, project: &ProjectRef, verse: u16, n: u8, words: &str) {
    let at = save_titus_open(app, project, verse, n, words).await;
    post(
        app,
        &Close {
            at,
            request: rid(n.wrapping_add(1)),
        },
    )
    .await
    .unwrap();
}

/// Titus 1:`verse` of `project` saved as `words`, the project left open for the screens: the
/// save is in its journal and not yet in a commit.
async fn save_titus_open(
    app: &App,
    project: &ProjectRef,
    verse: u16,
    n: u8,
    words: &str,
) -> tc_api::ids::Scope {
    let at = app
        .sessions()
        .open_screen(project, open_progress())
        .await
        .unwrap()
        .at;
    let minted = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .mint(&tit(1, verse), None)
        .unwrap();
    let ack = post(
        app,
        &SaveVerse {
            at: at.clone(),
            request: rid(n),
            shown: shown(&minted).unwrap(),
            words: words.to_owned(),
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    at
}

/// Titus 1:1's words in `project`, as the project holds them now.
async fn titus_1_1(app: &App, project: &ProjectRef) -> Option<String> {
    titus_verse(app, project, 1).await
}

/// Titus 1:`verse`'s words in `project`, read through an open of its own.
async fn titus_verse(app: &App, project: &ProjectRef, verse: u16) -> Option<String> {
    let at = app
        .sessions()
        .open_screen(project, open_progress())
        .await
        .unwrap()
        .at;
    let record = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .projected(&tit(1, verse));
    post(
        app,
        &Close {
            at,
            request: RequestId::from_bytes([0xC7; 16]),
        },
    )
    .await
    .unwrap();
    match record {
        Some(Record::Verse {
            value: VerseValue::Text { words, .. },
            ..
        }) => Some(words),
        _ => None,
    }
}

pub(super) struct Scripted;

impl SyncPortFixture for Scripted {
    const OPEN_WRITES: bool = false;

    async fn world() -> World {
        shared().await
    }

    async fn sync_fails_before_intake(w: &World) -> ApiError {
        let failure = SyncFailure::BeforeIntake(SyncRefusal::Unreachable);
        script(&w.t.app, 90, ScriptedSync::Failed(failure.clone())).await;
        ApiError::Refused(Refusal::Sync(failure))
    }

    async fn opener(w: &World) -> Opener {
        Opener {
            app: w.t.app.clone(),
            _computer: None,
        }
    }

    async fn open_succeeds(w: &World) -> ProjectRef {
        let project = folder(SAMPLE);
        w.t.app.script_open_door43(Ok(project.clone()));
        project
    }

    async fn open_refused(w: &World) -> ApiError {
        let refused = ApiError::Refused(Refusal::OpenDoor43(OpenDoor43Refusal::NoJournal));
        w.t.app.script_open_door43(Err(refused.clone()));
        refused
    }

    fn calls(w: &World) -> usize {
        w.t.app
            .scripted_sync_port()
            .expect("the scripted port")
            .calls()
    }

    async fn sync_succeeds(w: &World, project: &ProjectRef, n: u8) {
        script_synced(w, n, project).await;
    }

    async fn hold_next_sync(w: &World) {
        w.t.app
            .scripted_sync_port()
            .expect("the scripted port")
            .hold_next();
    }

    fn release_sync(w: &World) {
        w.t.app
            .scripted_sync_port()
            .expect("the scripted port")
            .release();
    }

    async fn door43_holds(_w: &World, _words: &str) -> Option<bool> {
        None
    }

    async fn share_world() -> World {
        world_of("sample", None).await
    }

    async fn share_succeeds(w: &World, _project: &ProjectRef, name: &str) -> SharedRepo {
        let repo = SharedRepo {
            repo: RepoSource::new(PARITY_USER, name).unwrap(),
            url: WebUrl::parse(&format!("https://git.door43.org/{PARITY_USER}/{name}")).unwrap(),
        };
        w.t.app.script_share(Ok(repo.clone()));
        repo
    }

    async fn shared_holds(_w: &World, _name: &str, _words: &str) -> Option<bool> {
        None
    }
}

pub(super) fn share(n: u8, project: &ProjectRef, name: &str) -> ShareOnDoor43 {
    ShareOnDoor43 {
        request: rid(n),
        project: project.clone(),
        owner: ShareOwner::Mine,
        name: RepoName::parse(name).unwrap(),
    }
}

/// Door43's `repo` of the parity user opened here as a new project.
async fn open_shared(app: &App, n: u8, repo: &str) -> JobState {
    let job = post(
        app,
        &OpenDoor43 {
            request: rid(n),
            repo: RepoSource::new(PARITY_USER, repo).unwrap(),
        },
    )
    .await
    .unwrap();
    ended(app, job).await
}

pub(super) fn sync(n: u8) -> SyncProject {
    SyncProject {
        request: rid(n),
        project: folder(SAMPLE),
    }
}

pub(super) fn open(n: u8) -> OpenDoor43 {
    OpenDoor43 {
        request: rid(n),
        repo: RepoSource::new(PARITY_USER, "es-419_tit_equipo").unwrap(),
    }
}

pub(super) async fn ended(app: &App, job: JobId) -> JobState {
    let mut state = None;
    until("the job ends", || {
        state = app.jobs().view(job).map(|v| v.state);
        matches!(
            state,
            Some(JobState::Done(_) | JobState::Failed(_) | JobState::Cancelled)
        )
    })
    .await;
    state.unwrap()
}

pub(super) async fn listed(app: &App) -> Vec<ProjectRef> {
    let view: HomeView = post(app, &List {}).await.unwrap();
    view.cards.into_iter().map(|c| c.project).collect()
}

macro_rules! sync_port_contract {
    ($name:ident, $fixture:ty) => {
        mod $name {
            use super::*;

            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_sync_that_fails_before_intake_changes_nothing() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let before = card_with_counts(app).await;
                let error = <$fixture>::sync_fails_before_intake(&w).await;
                let job = post(app, &sync(1)).await.unwrap();
                assert_eq!(ended(app, job).await, JobState::Failed(error));
                assert_eq!(
                    card_with_counts(app).await,
                    before,
                    "the project is as it was"
                );
            }

            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn an_open_from_door43_answers_a_project_the_list_holds() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let project = <$fixture>::open_succeeds(&w).await;
                let opener = <$fixture>::opener(&w).await;
                let other = &opener.app;
                let before = listed(other).await;
                if <$fixture>::OPEN_WRITES {
                    assert!(!before.contains(&project), "{project:?} is new");
                }
                let job = post(other, &open(2)).await.unwrap();
                match ended(other, job).await {
                    JobState::Done(tc_api::jobs::JobOutcome::Created { project: added }) => {
                        assert_eq!(added, project);
                        assert!(listed(other).await.contains(&added), "{added:?} is listed");
                    }
                    other => panic!("{other:?}"),
                }
            }

            /// #677: a project opened from Door43 on another computer holds what Door43's main
            /// holds, the last sync's text included.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn open_from_door43_equals_main() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let words = "Pablo, siervo, como Door43 lo tiene";
                save_titus_1_1(app, &folder(SAMPLE), 50, words).await;
                <$fixture>::sync_succeeds(&w, &folder(SAMPLE), 51).await;
                let job = post(app, &sync(52)).await.unwrap();
                assert!(
                    matches!(ended(app, job).await, JobState::Done(_)),
                    "the sync took the text to Door43"
                );
                if let Some(holds) = <$fixture>::door43_holds(&w, words).await {
                    assert!(holds, "the project opened from Door43 holds main's text");
                }
            }

            /// INV-SHARE-PUSHES-WHAT-THE-TRANSLATOR-SAW: a save made just before Share is in
            /// the main Door43 holds after it.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn share_pushes_the_checkpointed_main() {
                let w = <$fixture>::share_world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let project = folder(SAMPLE);
                // The translator shares from Home with the project still open in the screens.
                let at =
                    save_titus_open(app, &project, 1, 30, "Pablo, siervo, antes de compartir")
                        .await;
                let expected = <$fixture>::share_succeeds(&w, &project, "contract-share").await;
                let job = post(app, &share(31, &project, "contract-share")).await.unwrap();
                assert_eq!(
                    ended(app, job).await,
                    JobState::Done(tc_api::jobs::JobOutcome::Shared(expected))
                );
                post(app, &Close { at, request: rid(33) }).await.unwrap();
                if let Some(holds) = <$fixture>::shared_holds(
                    &w,
                    "contract-share",
                    "Pablo, siervo, antes de compartir",
                )
                .await
                {
                    assert!(
                        holds,
                        "INV-SHARE-PUSHES-WHAT-THE-TRANSLATOR-SAW: Door43's main lacks the save made before Share"
                    );
                }
            }

            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_refused_open_from_door43_adds_no_project() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let opener = <$fixture>::opener(&w).await;
                let other = &opener.app;
                let before = listed(other).await;
                let error = <$fixture>::open_refused(&w).await;
                let job = post(other, &open(4)).await.unwrap();
                assert_eq!(ended(other, job).await, JobState::Failed(error));
                assert_eq!(listed(other).await, before, "no project was added");
            }

            /// INV-A-SYNC-NEVER-LOSES-A-SAVE: a save made while a sync runs is on disk after
            /// the sync, and the next sync takes it to Door43.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_save_during_a_sync_is_kept_and_pushed_next() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let sample = folder(SAMPLE);
                <$fixture>::sync_succeeds(&w, &sample, 92).await;
                <$fixture>::hold_next_sync(&w).await;
                let calls = <$fixture>::calls(&w);
                let job = post(app, &sync(10)).await.unwrap();
                until("the sync reached the port", || {
                    <$fixture>::calls(&w) > calls
                })
                .await;
                const DURING: &str = "Pablo, siervo de Dios, escrito mientras se sincroniza";
                save_titus_1_1(app, &sample, 11, DURING).await;
                <$fixture>::release_sync(&w);
                let state = ended(app, job).await;
                assert!(
                    matches!(state, JobState::Done(_)),
                    "the sync ends: {state:?}"
                );
                assert_eq!(
                    titus_1_1(app, &sample).await.as_deref(),
                    Some(DURING),
                    "INV-A-SYNC-NEVER-LOSES-A-SAVE: the save made during the sync is kept"
                );
                <$fixture>::sync_succeeds(&w, &sample, 93).await;
                let next = post(app, &sync(13)).await.unwrap();
                assert!(matches!(ended(app, next).await, JobState::Done(_)));
                if let Some(held) = <$fixture>::door43_holds(&w, DURING).await {
                    assert!(
                        held,
                        "INV-A-SYNC-NEVER-LOSES-A-SAVE: the next sync took the save to Door43"
                    );
                }
            }

            /// #761: a story project syncs as a Bible does.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_story_project_syncs_like_a_bible() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                internet_on(app).await;
                app.catalog().wait_idle().await;
                sign_in(app).await;
                let stories = folder(STORIES);
                <$fixture>::sync_succeeds(&w, &stories, 94).await;
                let job = post(
                    app,
                    &SyncProject {
                        request: rid(14),
                        project: stories,
                    },
                )
                .await
                .unwrap();
                assert!(
                    matches!(
                        ended(app, job).await,
                        JobState::Done(tc_api::jobs::JobOutcome::Synced(_))
                    ),
                    "the story project synced"
                );
            }

            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn with_the_internet_off_the_port_is_never_called() {
                let w = <$fixture>::world().await;
                let app = &w.t.app;
                <$fixture>::sync_fails_before_intake(&w).await;
                <$fixture>::open_refused(&w).await;
                assert_eq!(
                    post(app, &sync(5)).await,
                    Err(ApiError::NeedsInternet(NetKind::Sync))
                );
                assert_eq!(
                    post(app, &open(6)).await,
                    Err(ApiError::NeedsInternet(NetKind::Open))
                );
                assert_eq!(<$fixture>::calls(&w), 0, "nothing reached the port");
            }
        }
    };
}

/// The real port on the fake Door43: the sample is connected to an empty repository of the
/// parity user's, which a first sync fills.
pub(super) struct Door43;

const REPO: &str = "es-419_tit_equipo";
const STORY_REPO: &str = "es-419_obs_equipo";

fn story_repo() -> RepoSeed {
    RepoSeed {
        owner: PARITY_USER.to_owned(),
        name: STORY_REPO.to_owned(),
        subject: "Open Bible Stories".to_owned(),
        language: "es-419".to_owned(),
        topics: Vec::new(),
        private: false,
        commits: Vec::new(),
    }
}

fn repo_lookup_fails(w: &World) -> ApiError {
    w.fake.inject(FaultRule::once(
        "GET",
        &format!("/api/v1/repos/{PARITY_USER}/{REPO}"),
        Fault::Status {
            status: 404,
            message: "Not Found".to_owned(),
        },
    ));
    ApiError::Refused(Refusal::Sync(SyncFailure::BeforeIntake(
        SyncRefusal::RemoteMissing,
    )))
}

impl SyncPortFixture for Door43 {
    const OPEN_WRITES: bool = true;

    async fn world() -> World {
        let w = shared_with(Some(Arc::new(tc_app::ports::door43::Door43Sync))).await;
        w.fake
            .add_repo(RepoSeed {
                owner: PARITY_USER.to_owned(),
                name: REPO.to_owned(),
                subject: "Bible".to_owned(),
                language: "es-419".to_owned(),
                topics: Vec::new(),
                private: false,
                commits: Vec::new(),
            })
            .await
            .unwrap();
        w.t.app
            // The fake's seeded repositories' default branch.
            .connect_door43(&folder(SAMPLE), PARITY_USER, REPO, "master")
            .await
            .unwrap();
        w.fake.add_repo(story_repo()).await.unwrap();
        w.t.app
            .connect_door43(&folder(STORIES), PARITY_USER, STORY_REPO, "master")
            .await
            .unwrap();
        // A second computer opens the samples here: Door43 gives the versions they pin (#1013).
        tc_door43_fake::seeded::sample_pins(&w.fake).await.unwrap();
        w.fake.clear_requests();
        w
    }

    async fn sync_fails_before_intake(w: &World) -> ApiError {
        repo_lookup_fails(w)
    }

    async fn opener(w: &World) -> Opener {
        let b = computer_b(w).await;
        Opener {
            app: b.0.app.clone(),
            _computer: Some(b),
        }
    }

    async fn open_succeeds(w: &World) -> ProjectRef {
        // The repository holds the sample once a first sync pushed it.
        synced(&w.t.app, 91).await;
        folder(REPO)
    }

    async fn open_refused(w: &World) -> ApiError {
        repo_lookup_fails(w)
    }

    fn calls(w: &World) -> usize {
        w.fake.requests().len()
    }

    async fn sync_succeeds(_w: &World, _project: &ProjectRef, _n: u8) {}

    async fn hold_next_sync(w: &World) {
        w.fake.inject(FaultRule::once(
            "GET",
            &format!("/api/v1/repos/{PARITY_USER}/{REPO}"),
            Fault::Hold,
        ));
    }

    fn release_sync(w: &World) {
        w.fake.release_held();
    }

    async fn door43_holds(w: &World, words: &str) -> Option<bool> {
        // Door43's copy, opened as a new project, as a teammate's computer gets it.
        let (b, _dir) = computer_b(w).await;
        let app = &b.app;
        let job = post(app, &open(20)).await.unwrap();
        let JobState::Done(tc_api::jobs::JobOutcome::Created { project }) = ended(app, job).await
        else {
            return Some(false);
        };
        Some(titus_1_1(app, &project).await.as_deref() == Some(words))
    }

    async fn share_world() -> World {
        let w = world_of("sample", Some(Arc::new(tc_app::ports::door43::Door43Sync))).await;
        // The shared project is opened from Door43 here: Door43 gives the versions it pins.
        tc_door43_fake::seeded::sample_pins(&w.fake).await.unwrap();
        w.fake.clear_requests();
        w
    }

    async fn share_succeeds(w: &World, _project: &ProjectRef, name: &str) -> SharedRepo {
        SharedRepo {
            repo: RepoSource::new(PARITY_USER, name).unwrap(),
            url: WebUrl::parse(&format!("{}/{PARITY_USER}/{name}", w.fake.url())).unwrap(),
        }
    }

    async fn shared_holds(w: &World, name: &str, words: &str) -> Option<bool> {
        let (b, _dir) = computer_b(w).await;
        let app = &b.app;
        let JobState::Done(tc_api::jobs::JobOutcome::Created { project }) =
            open_shared(app, 32, name).await
        else {
            return Some(false);
        };
        Some(titus_1_1(app, &project).await.as_deref() == Some(words))
    }
}

sync_port_contract!(scripted, Scripted);
sync_port_contract!(door43, Door43);

/// An exchange port under the contract (E2): how each case's outcome is arranged. A real
/// port writes and reads files on this computer; the scripted one answers what it was told.
pub(super) trait ExchangePortFixture {
    type World;
    async fn world() -> Self::World;
    fn app(w: &Self::World) -> &App;
    /// Whether the port writes a real exchange file the contract can look at.
    const WRITES_FILES: bool;
    /// The changes the hand-edit case's file carries, and the verse conflicts they make.
    const RECEIVED: u32;
    const VERSE_CONFLICTS: u32;
    /// The next export of the sample fails and leaves no file; the job's error when the
    /// fixture knows it exactly.
    async fn export_fails(w: &Self::World) -> Option<ApiError>;
    /// The next export of the sample ends verified; the folder it writes into.
    async fn export_succeeds(w: &Self::World) -> String;
    /// A receive of this file into the sample fails before anything is taken in; the job's
    /// error when the fixture knows it exactly.
    async fn receive_fails(w: &Self::World) -> (ExchangeFile, Option<ApiError>);
    /// A receive of this file brings `RECEIVED` changes and a book file someone edited by
    /// hand inside the zip; the path of that file inside the zip.
    async fn receive_with_a_hand_edit(w: &Self::World) -> (ExchangeFile, String);
    /// The next receive into the sample waits until `release_receive`.
    async fn hold_receive(w: &Self::World);
    async fn release_receive(w: &Self::World);
    /// A receive of this file as the new project `name` succeeds; the project it adds.
    async fn receive_new_succeeds(w: &Self::World, name: &str) -> (ExchangeFile, ProjectRef);
}

pub(super) struct ScriptedExchange;

impl ExchangePortFixture for ScriptedExchange {
    type World = World;
    const WRITES_FILES: bool = false;
    const RECEIVED: u32 = 2;
    const VERSE_CONFLICTS: u32 = 1;

    async fn world() -> World {
        shared().await
    }

    fn app(w: &World) -> &App {
        &w.t.app
    }

    async fn export_fails(w: &World) -> Option<ApiError> {
        exchange_port(w).script_export(folder(SAMPLE), Err(ExchangeRefusal::VerifyFailed));
        Some(ApiError::Refused(Refusal::Exchange(
            ExchangeRefusal::VerifyFailed,
        )))
    }

    async fn export_succeeds(w: &World) -> String {
        exchange_port(w).script_export(
            folder(SAMPLE),
            Ok("/media/stick/tit-2026-10-25-ana.zip".to_owned()),
        );
        "/media/stick".to_owned()
    }

    async fn receive_fails(w: &World) -> (ExchangeFile, Option<ApiError>) {
        exchange_port(w).script_receive(
            folder(SAMPLE),
            ScriptedReceive::Failed(ExchangeRefusal::Damaged),
        );
        (
            ExchangeFile::Path("/media/stick/damaged.zip".into()),
            Some(ApiError::Refused(Refusal::Exchange(
                ExchangeRefusal::Damaged,
            ))),
        )
    }

    async fn receive_with_a_hand_edit(w: &World) -> (ExchangeFile, String) {
        let path = "ingredients/TIT.usfm".to_owned();
        exchange_port(w).script_receive(
            folder(SAMPLE),
            ScriptedReceive::Received {
                changes: super::sync::TWO_TEAMMATES(),
                hand_edited: vec![HandEdited {
                    path: path.clone(),
                    outcome: HandEditOutcome::NotTakenIn,
                }],
            },
        );
        (
            ExchangeFile::Path("/media/stick/tit-2026-10-25-maria.zip".into()),
            path,
        )
    }

    async fn hold_receive(w: &World) {
        exchange_port(w).hold_receive(folder(SAMPLE));
    }

    async fn release_receive(w: &World) {
        exchange_port(w).release_receive(&folder(SAMPLE));
    }

    async fn receive_new_succeeds(w: &World, _name: &str) -> (ExchangeFile, ProjectRef) {
        // The scripted port writes nothing: it answers a project the scenario holds.
        let project = folder(SAMPLE);
        exchange_port(w).script_receive_new(Ok(project.clone()));
        (
            ExchangeFile::Path("/media/stick/tit-2026-10-25-maria.zip".into()),
            project,
        )
    }
}

fn exchange_port(w: &World) -> &tc_app::ports::scripted::ScriptedExchangePort {
    w.t.app
        .scripted_exchange_port()
        .expect("the scripted exchange port")
}

pub(super) fn export(n: u8, destination: &str) -> Export {
    Export {
        request: rid(n),
        project: folder(SAMPLE),
        destination: destination.to_owned(),
    }
}

pub(super) fn receive_new(n: u8, file: ExchangeFile, name: &str) -> ReceiveNew {
    ReceiveNew {
        request: rid(n),
        file,
        name: ProjectName::parse(name).unwrap(),
    }
}

pub(super) fn receive(n: u8, file: ExchangeFile) -> Receive {
    Receive {
        request: rid(n),
        project: folder(SAMPLE),
        file,
    }
}

macro_rules! exchange_port_contract {
    ($name:ident, $fixture:ty) => {
        mod $name {
            use super::*;

            /// INV-REMOVE-THE-STICK-ONLY-AFTER-VERIFY: the job ends verified, naming the file,
            /// or fails with no file left; the project is as it was either way.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn an_export_ends_verified_or_deleted() {
                let w = <$fixture>::world().await;
                let app = <$fixture>::app(&w);
                let before = card_with_counts(app).await;
                let error = <$fixture>::export_fails(&w).await;
                let job = post(app, &export(1, "/nowhere/stick")).await.unwrap();
                match ended(app, job).await {
                    JobState::Failed(got) => {
                        assert!(
                            matches!(got, ApiError::Refused(Refusal::Exchange(_))),
                            "{got:?}"
                        );
                        if let Some(error) = error {
                            assert_eq!(got, error);
                        }
                    }
                    other => panic!("{other:?}"),
                }
                assert_eq!(
                    card_with_counts(app).await,
                    before,
                    "the project is as it was"
                );
                let destination = <$fixture>::export_succeeds(&w).await;
                let job = post(app, &export(2, &destination)).await.unwrap();
                match ended(app, job).await {
                    JobState::Done(JobOutcome::Exported(view)) => {
                        assert!(view.path.starts_with(&destination), "{view:?}");
                        if <$fixture>::WRITES_FILES {
                            assert!(std::path::Path::new(&view.path).is_file(), "{view:?}");
                        }
                    }
                    other => panic!("{other:?}"),
                }
            }

            /// INV-RECEIVE-IS-WHOLE-OR-ABSENT: a receive that fails leaves the project as it
            /// was; one that completes shows what it brought.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_receive_is_whole_or_absent() {
                let w = <$fixture>::world().await;
                let app = <$fixture>::app(&w);
                let before = card_with_counts(app).await;
                let (file, error) = <$fixture>::receive_fails(&w).await;
                let job = post(app, &receive(3, file)).await.unwrap();
                match ended(app, job).await {
                    JobState::Failed(got) => {
                        assert!(
                            matches!(got, ApiError::Refused(Refusal::Exchange(_))),
                            "{got:?}"
                        );
                        if let Some(error) = error {
                            assert_eq!(got, error);
                        }
                    }
                    other => panic!("{other:?}"),
                }
                assert_eq!(card_with_counts(app).await, before, "nothing was taken in");
                let (file, _) = <$fixture>::receive_with_a_hand_edit(&w).await;
                let job = post(app, &receive(4, file)).await.unwrap();
                match ended(app, job).await {
                    JobState::Done(JobOutcome::Received(view)) => {
                        assert_eq!(view.received, <$fixture>::RECEIVED, "{view:?}");
                        assert_eq!(
                            view.verse_conflicts,
                            <$fixture>::VERSE_CONFLICTS,
                            "{view:?}"
                        );
                    }
                    other => panic!("{other:?}"),
                }
            }

            /// INV-NEVER-BESIDE-A-SYNC: while a receive of a project runs, its sync and a
            /// second exchange of it are refused as busy.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_receive_waits_for_a_sync_of_its_project() {
                let w = <$fixture>::world().await;
                let app = <$fixture>::app(&w);
                internet_on(app).await;
                sign_in(app).await;
                <$fixture>::hold_receive(&w).await;
                let (file, _) = <$fixture>::receive_with_a_hand_edit(&w).await;
                let job = post(app, &receive(5, file)).await.unwrap();
                assert_eq!(
                    post(app, &sync(6)).await,
                    Err(ApiError::Busy(Flow::ExchangeReceive)),
                    "INV-NEVER-BESIDE-A-SYNC"
                );
                assert_eq!(
                    post(app, &export(7, "/nowhere/stick")).await,
                    Err(ApiError::Busy(Flow::ExchangeReceive))
                );
                <$fixture>::release_receive(&w).await;
                assert!(matches!(ended(app, job).await, JobState::Done(_)));
                // The flow is free again once the job ended.
                let destination = <$fixture>::export_succeeds(&w).await;
                let job = post(app, &export(8, &destination)).await.unwrap();
                assert!(matches!(ended(app, job).await, JobState::Done(_)));
            }

            /// E2 step 4b: a file for a project this computer lacks becomes that project, and a
            /// name in use is refused before anything is written.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_newcomers_receive_creates_the_project() {
                let w = <$fixture>::world().await;
                let app = <$fixture>::app(&w);
                let name = "tito_de_juan";
                let (file, project) = <$fixture>::receive_new_succeeds(&w, name).await;
                let taken = post(app, &receive_new(10, file.clone(), SAMPLE)).await;
                assert_eq!(
                    taken,
                    Err(ApiError::Refused(Refusal::Exchange(
                        ExchangeRefusal::NameExists
                    ))),
                    "the sample's name is in use"
                );
                let job = post(app, &receive_new(11, file, name)).await.unwrap();
                match ended(app, job).await {
                    JobState::Done(JobOutcome::Created { project: added }) => {
                        assert_eq!(added, project);
                        assert!(listed(app).await.contains(&added), "{added:?} is listed");
                    }
                    other => panic!("{other:?}"),
                }
            }

            /// INV-RECEIVE-TAKES-ONLY-PACKS: a file edited by hand inside the zip is listed as
            /// not taken in, and its text reaches no verse.
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
            async fn a_receive_takes_in_only_the_files_packs() {
                let w = <$fixture>::world().await;
                let app = <$fixture>::app(&w);
                let (file, path) = <$fixture>::receive_with_a_hand_edit(&w).await;
                let job = post(app, &receive(9, file)).await.unwrap();
                match ended(app, job).await {
                    JobState::Done(JobOutcome::Received(view)) => {
                        assert_eq!(
                            view.hand_edited,
                            vec![HandEdited {
                                path,
                                outcome: HandEditOutcome::NotTakenIn
                            }]
                        );
                        assert_eq!(
                            view.received,
                            <$fixture>::RECEIVED,
                            "only the packs' changes: {view:?}"
                        );
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    };
}

exchange_port_contract!(scripted_exchange, ScriptedExchange);
exchange_port_contract!(usb, crate::app::exchange::Usb);

/// A script sent to an app whose sync port is not the scripted one is refused, so a test can
/// never pass on a script that went nowhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scripting_a_port_that_is_not_scripted_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let t = super::common::TestApp::start_in(dir.path(), |_, deps| {
        deps.sync = std::sync::Arc::new(tc_app::ports::door43::Door43Sync);
    })
    .await;
    let answer = post(
        &t.app,
        &tc_api::test::Script {
            request: rid(7),
            next: tc_api::test::Scripted::Sync {
                project: folder(SAMPLE),
                outcome: ScriptedSync::Failed(SyncFailure::BeforeIntake(SyncRefusal::Unreachable)),
            },
        },
    )
    .await;
    assert!(
        matches!(answer, Err(ApiError::BadRequest { .. })),
        "{answer:?}"
    );
}

/// INV-NO-REQUEST-WITHOUT-CONSENT: on the real port, nothing reaches Door43 at launch or in a
/// minute of idle, even with the internet question answered.
#[tokio::test(start_paused = true)]
async fn no_door43_request_at_launch_or_60_s_idle() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let app = &w.t.app;
    assert!(
        w.fake.requests().is_empty(),
        "INV-NO-REQUEST-WITHOUT-CONSENT: launch while offline sent {:?}",
        w.fake.requests()
    );
    internet_on(app).await;
    // Paused time: a minute passes at once, and every timer due in it fires; then real time,
    // so a request one of them started reaches the fake.
    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    tokio::time::resume();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    app.catalog().wait_idle().await;
    let heard = w.fake.requests();
    for r in &heard {
        let q = r.query.as_deref().unwrap_or_default();
        assert!(
            r.method == "GET"
                && r.path == "/api/v1/catalog/search"
                && r.authorization == tc_door43_fake::AuthSeen::None
                && q.contains("stage=prod")
                && !q.contains("includeHistory=true"),
            "INV-NO-REQUEST-WITHOUT-CONSENT: unexpected request on switch-on: {r:?}"
        );
    }
    w.fake.clear_requests();
    tokio::time::pause();
    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    tokio::time::resume();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let after = w.fake.requests();
    assert!(
        after.is_empty(),
        "INV-NO-REQUEST-WITHOUT-CONSENT: Door43 heard during 60s idle after switch-on: {after:?}"
    );
}

/// #724: a sync whose branch lookup fails is a failed sync, with nothing changed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_branch_lookup_is_a_failed_sync() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    let before = card_with_counts(app).await;
    w.fake.inject(FaultRule::once(
        "GET",
        &format!("/api/v1/repos/{PARITY_USER}/{REPO}"),
        Fault::Status {
            status: 500,
            message: "Internal Server Error".to_owned(),
        },
    ));
    let job = post(app, &sync(30)).await.unwrap();
    match ended(app, job).await {
        JobState::Failed(ApiError::Refused(Refusal::Sync(SyncFailure::BeforeIntake(_)))) => {}
        other => panic!("a failed lookup is a failed sync: {other:?}"),
    }
    assert_eq!(card_with_counts(app).await, before, "nothing changed");
}

/// A second computer (B) on the same fake Door43: its own app data and device, the parity
/// user signed in, the sample opened from Door43 as `titus-b`.
struct Teammate {
    t: super::common::TestApp,
    project: ProjectRef,
    _dir: tempfile::TempDir,
}

/// The computer that opens from Door43 in the contract, kept while its app is used.
pub(super) struct Opener {
    app: tc_app::App,
    _computer: Option<(super::common::TestApp, tempfile::TempDir)>,
}

/// A second computer (B) on the same fake Door43: its own app data, device and empty projects
/// folder, the internet on and the parity user signed in.
async fn computer_b(w: &World) -> (super::common::TestApp, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let t = computer_on(w, &tc_store::fault::FaultFs::new(), dir.path()).await;
    (t, dir)
}

/// Computer B over `fs` and `dir`: a second call with the same two is the same computer
/// started again, which finds what the first run left.
async fn computer_on(
    w: &World,
    fs: &tc_store::fault::FaultFs,
    dir: &std::path::Path,
) -> super::common::TestApp {
    use tc_app::StoreChoice;
    use tc_app::config::ProjectsFolder;
    let projects = dir.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let (backend, watch) = crate::store_world::backend_over(
        fs,
        crate::store_world::APP,
        tc_store::FakePlatform {
            host: "computer-b".to_owned(),
            machine: "machine-of-b".to_owned(),
            ..tc_store::FakePlatform::default()
        },
        Arc::default(),
    );
    let url = w.fake.url().to_owned();
    let t =
        super::common::TestApp::start_with(dir, &super::common::Parts::new(), |config, deps| {
            config.projects = ProjectsFolder::Given(projects.clone());
            config.door43 = url.parse().unwrap();
            deps.store = StoreChoice::Given(Arc::new(backend));
            deps.sync = Arc::new(tc_app::ports::door43::Door43Sync);
        })
        .await;
    let mut t = t;
    t.watch = Some(watch);
    internet_on(&t.app).await;
    sign_in(&t.app).await;
    t
}

async fn teammate_b(w: &World) -> Teammate {
    let (t, dir) = computer_b(w).await;
    let job = post(&t.app, &open(40)).await.unwrap();
    let JobState::Done(tc_api::jobs::JobOutcome::Created { project }) = ended(&t.app, job).await
    else {
        panic!("B opens the sample from Door43");
    };
    Teammate {
        t,
        project,
        _dir: dir,
    }
}

fn identity(pin: &tc_resources::ResourcePin) -> String {
    format!("{} {}", pin.repo, pin.sha.to_hex())
}

/// The versions the sample pins that a download installs, each once, by repository and
/// commit (`missing_versions` on a computer that has none: lexicons are left out).
fn sample_versions() -> Vec<String> {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/tc4/sample-burrito/ingredients/checking/resources.json");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let pins = tc_resources::ProjectPins::from_resources_json(&json).unwrap();
    let mut versions: Vec<String> = tc_resources::resolve::missing_versions(&pins, &|_| false)
        .into_iter()
        .map(identity)
        .collect();
    versions.sort();
    versions
}

/// The Door43 versions installed on the computer whose folder is `dir`.
fn installed_on(dir: &std::path::Path) -> Vec<String> {
    let store =
        tc_resources::ResourceStore::open(dir.join("app-data").join(tc_app::RESOURCES_FOLDER))
            .unwrap();
    let mut versions: Vec<String> = store
        .installed_dcs_pins()
        .unwrap()
        .iter()
        .map(identity)
        .collect();
    versions.sort();
    versions
}

/// The resource downloads Door43 heard: burrito exports and archives.
fn resource_requests(fake: &tc_door43_fake::FakeDoor43) -> Vec<String> {
    fake.requests()
        .into_iter()
        .filter(|r| r.path.contains("/sb/") || r.path.contains("/archive/"))
        .map(|r| r.path)
        .collect()
}

async fn opened(app: &App, n: u8) -> JobState {
    let job = post(app, &open(n)).await.unwrap();
    ended(app, job).await
}

async fn home(app: &App) -> HomeView {
    post(app, &List {}).await.unwrap()
}

/// INV-OPEN-FROM-DOOR43-LEAVES-NO-PIN-MISSING (#1013): a project opened from Door43 pins no
/// version that this computer lacks, as the sync result counts them from the fold. The open
/// installed exactly the pinned commits (J3), each asked for once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_from_door43_leaves_no_pinned_version_missing() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    w.fake.clear_requests();
    let b = teammate_b(&w).await;
    assert_eq!(
        installed_on(b._dir.path()),
        sample_versions(),
        "J3: exactly the commits the project pins are installed, and nothing else"
    );
    let asked = resource_requests(&w.fake);
    assert_eq!(
        asked.len(),
        sample_versions().len(),
        "each missing version is asked for once: {asked:?}"
    );
    sign_in_again(&b.t.app, 42).await;
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(43),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    let JobState::Done(JobOutcome::Synced(view)) = ended(&b.t.app, job).await else {
        panic!("B syncs");
    };
    assert_eq!(
        view.missing_pins, 0,
        "INV-OPEN-FROM-DOOR43-LEAVES-NO-PIN-MISSING: the fold counts a missing version"
    );
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// INV-OPEN-DOWNLOADS-ONLY-WHAT-IS-MISSING (#1013): on a computer that has every version the
/// project pins, the open asks Door43 for no resource, and ends as it always did.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_with_every_pinned_version_here_asks_door43_for_no_resource() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    // Computer C holds what B downloaded: the resource store is the computer's, not the project's.
    let (c, c_dir) = computer_b(&w).await;
    let resources = std::path::Path::new("app-data").join(tc_app::RESOURCES_FOLDER);
    copy_tree(
        &b._dir.path().join(&resources),
        &c_dir.path().join(&resources),
    );
    assert_eq!(installed_on(c_dir.path()), sample_versions());
    w.fake.clear_requests();
    assert!(
        matches!(
            opened(&c.app, 50).await,
            JobState::Done(JobOutcome::Created { .. })
        ),
        "C opens the sample from Door43"
    );
    assert_eq!(
        resource_requests(&w.fake),
        Vec::<String>::new(),
        "INV-OPEN-DOWNLOADS-ONLY-WHAT-IS-MISSING"
    );
}

/// INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING (#1013, owner ruling of 2026-11-12): a cancel while
/// a pinned version downloads ends the open. No project is added, no part copy is left for the
/// next start to report, and the next open of the same repository makes the one project.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_during_the_download_adds_no_project_and_leaves_no_part_copy() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let fs = tc_store::fault::FaultFs::new();
    let dir = tempfile::tempdir().unwrap();
    let b = computer_on(&w, &fs, dir.path()).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    let job = post(&b.app, &open(60)).await.unwrap();
    until("the download of en_tn waits", || w.fake.held() == 1).await;
    // The job says which version it downloads and how many follow it. Reports go out on
    // the job's own beat, so the one for this version is waited for.
    let mut reported = None;
    for () in crate::store_world::for_a_minute() {
        let view = post(&b.app, &tc_api::jobs::Get { job }).await.unwrap();
        if let Some(JobState::Running(progress)) = view.map(|view| view.state)
            && let tc_api::jobs::Phase::PinnedVersion { pin, left } = progress.phase
            && pin.name() == "en_tn v91"
        {
            reported = Some(left);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        reported.is_some_and(|left| left > 0),
        "the job reports en_tn v91 and the versions that follow it: {reported:?}"
    );
    post(
        &b.app,
        &tc_api::jobs::Cancel {
            request: rid(61),
            job,
        },
    )
    .await
    .unwrap();
    assert_eq!(ended(&b.app, job).await, JobState::Cancelled);
    w.fake.release_held();
    assert!(
        listed(&b.app).await.is_empty(),
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: a cancelled open added a project"
    );
    assert!(
        !installed_on(dir.path())
            .iter()
            .any(|v| v.contains("/en_tn ")),
        "nothing of the version that was cancelled is installed"
    );
    drop(b);
    let again = computer_on(&w, &fs, dir.path()).await;
    let view = home(&again.app).await;
    assert_eq!(
        view.notices,
        Vec::new(),
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: the cancel left a part copy for this start"
    );
    assert!(view.cards.is_empty(), "no project");
    assert!(
        matches!(
            opened(&again.app, 62).await,
            JobState::Done(JobOutcome::Created { .. })
        ),
        "the next open makes the project"
    );
    assert_eq!(listed(&again.app).await.len(), 1, "one project");
}

/// INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING (#1013, owner ruling of 2026-11-12: "a failed
/// download means no project"): Door43 does not have a pinned version, or sends a file that is
/// not the pinned commit, or the connection breaks. The open names the version and the reason,
/// adds no project, installs nothing of that version (J3) and leaves no part copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_download_adds_no_project_and_names_the_version() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    // A rule stays for the whole test, and the versions download in the pin file's order: each
    // case fails a version that comes before the ones the earlier cases fail.
    let cases = [
        (
            "Door43 does not have the version",
            PinFailure::NotOnDoor43,
            "en_ult",
            Fault::Status {
                status: 404,
                message: "Not Found".to_owned(),
            },
        ),
        (
            "the file is not the pinned commit",
            PinFailure::NotThePinnedVersion,
            "hbo_uhb",
            Fault::SbRevision("ab".repeat(20)),
        ),
        (
            "the connection breaks",
            PinFailure::Unreachable,
            "el-x-koine_ugnt",
            Fault::BreakOff { after: 16 },
        ),
    ];
    for (n, (case, kind, repo, fault)) in (0u8..).zip(cases) {
        let fs = tc_store::fault::FaultFs::new();
        let dir = tempfile::tempdir().unwrap();
        let b = computer_on(&w, &fs, dir.path()).await;
        w.fake.inject(FaultRule::always(
            "GET",
            &format!("/unfoldingWord/{repo}/sb/"),
            fault,
        ));
        match opened(&b.app, 70 + n).await {
            JobState::Failed(ApiError::Refused(Refusal::OpenDoor43(
                OpenDoor43Refusal::PinNotDownloaded { pin, why, detail },
            ))) => {
                assert!(
                    pin.name().starts_with(repo),
                    "{case}: the refusal names {repo}, not {pin:?}"
                );
                assert_eq!(why, kind, "{case}: the refusal says why ({detail})");
            }
            other => panic!("{case}: {other:?}"),
        }
        assert!(
            listed(&b.app).await.is_empty(),
            "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: {case}: the open added a project"
        );
        assert!(
            !installed_on(dir.path())
                .iter()
                .any(|v| v.contains(&format!("/{repo} "))),
            "J3: {case}: something of {repo} is installed"
        );
        drop(b);
        let again = computer_on(&w, &fs, dir.path()).await;
        let view = home(&again.app).await;
        assert_eq!(
            view.notices,
            Vec::new(),
            "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: {case}: a part copy was left"
        );
        assert!(view.cards.is_empty(), "{case}: no project");
    }
}

/// INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING (#1013): a cancel at any moment before the project
/// is placed adds no project, also on a computer that has every version and so downloads
/// nothing. Here it comes while the open still asks Door43 for the repository.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_with_nothing_left_to_download_adds_no_project() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    // Computer C holds what B downloaded.
    let fs = tc_store::fault::FaultFs::new();
    let dir = tempfile::tempdir().unwrap();
    let c = computer_on(&w, &fs, dir.path()).await;
    let resources = std::path::Path::new("app-data").join(tc_app::RESOURCES_FOLDER);
    copy_tree(
        &b._dir.path().join(&resources),
        &dir.path().join(&resources),
    );
    w.fake.clear_requests();
    <Door43 as SyncPortFixture>::hold_next_sync(&w).await;
    let job = post(&c.app, &open(64)).await.unwrap();
    until("the repository lookup waits", || w.fake.held() == 1).await;
    post(
        &c.app,
        &tc_api::jobs::Cancel {
            request: rid(65),
            job,
        },
    )
    .await
    .unwrap();
    w.fake.release_held();
    assert_eq!(
        ended(&c.app, job).await,
        JobState::Cancelled,
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: a cancelled open ended another way"
    );
    assert!(listed(&c.app).await.is_empty(), "no project");
    assert_eq!(
        resource_requests(&w.fake),
        Vec::<String>::new(),
        "nothing was left to download"
    );
    drop(c);
    let again = computer_on(&w, &fs, dir.path()).await;
    assert_eq!(
        home(&again.app).await.notices,
        Vec::new(),
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: the cancel left a part copy for this start"
    );
}

/// INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING (#1013): this computer cannot write the download, as
/// when its disk is full. The open names the version, adds no project and leaves no part copy.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_this_computer_cannot_write_adds_no_project() {
    use std::os::unix::fs::PermissionsExt;
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let fs = tc_store::fault::FaultFs::new();
    let dir = tempfile::tempdir().unwrap();
    let b = computer_on(&w, &fs, dir.path()).await;
    let resources = dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER);
    std::fs::create_dir_all(&resources).unwrap();
    let writable = std::fs::metadata(&resources).unwrap().permissions();
    std::fs::set_permissions(&resources, std::fs::Permissions::from_mode(0o555)).unwrap();
    let ended = opened(&b.app, 66).await;
    std::fs::set_permissions(&resources, writable).unwrap();
    match ended {
        JobState::Failed(ApiError::Refused(Refusal::OpenDoor43(
            OpenDoor43Refusal::PinNotDownloaded { pin, why, detail },
        ))) => {
            assert_eq!(
                pin.name(),
                "es-419_tn v66",
                "the first version it could not write"
            );
            assert_eq!(why, PinFailure::NotSaved, "{detail}");
        }
        other => panic!("{other:?}"),
    }
    assert!(listed(&b.app).await.is_empty(), "no project");
    assert_eq!(
        installed_on(dir.path()),
        Vec::<String>::new(),
        "nothing is installed"
    );
    drop(b);
    let again = computer_on(&w, &fs, dir.path()).await;
    assert_eq!(
        home(&again.app).await.notices,
        Vec::new(),
        "INV-OPEN-FROM-DOOR43-IS-ALL-OR-NOTHING: a part copy was left"
    );
}

/// The internet turned off while the open downloads: the open asks for it again, as the guided
/// fix's download does, and adds no project.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_internet_turned_off_during_the_download_adds_no_project() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let (b, _dir) = computer_b(&w).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    let job = post(&b.app, &open(80)).await.unwrap();
    until("the download of en_tn waits", || w.fake.held() == 1).await;
    post(
        &b.app,
        &tc_api::net::Set {
            request: rid(81),
            on: false,
        },
    )
    .await
    .unwrap();
    w.fake.release_held();
    assert_eq!(
        ended(&b.app, job).await,
        JobState::Failed(ApiError::NeedsInternet(NetKind::Open))
    );
    assert!(listed(&b.app).await.is_empty(), "no project");
}

/// The app stopped while a pinned version downloaded: the next start removes the part copy
/// and says so, as for any open that did not finish (STORAGE §6.4 N1), and a new open works.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_stopped_during_the_download_is_removed_at_the_next_start() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let fs = tc_store::fault::FaultFs::new();
    let dir = tempfile::tempdir().unwrap();
    let b = computer_on(&w, &fs, dir.path()).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    post(&b.app, &open(90)).await.unwrap();
    until("the download of en_tn waits", || w.fake.held() == 1).await;
    // The app stops here: its open never ends. The next start is the same computer.
    let again = computer_on(&w, &fs, dir.path()).await;
    let view = home(&again.app).await;
    assert_eq!(
        view.notices,
        vec![tc_api::home::StartNotice::OpenDoor43Removed],
        "Home says that the open did not finish"
    );
    assert!(view.cards.is_empty(), "no project was added");
    assert!(
        matches!(
            opened(&again.app, 91).await,
            JobState::Done(JobOutcome::Created { .. })
        ),
        "a new open works"
    );
    assert_eq!(listed(&again.app).await.len(), 1, "one project");
    w.fake.release_held();
    drop(b);
}

/// Door43's copy of `path` in the sample's repository, as another tool leaves it: gone, or
/// holding `bytes`.
/// INV-A-SYNC-LEAVES-NO-PIN-MISSING (#1013, owner ruling of 2026-11-12: a sync downloads the
/// versions the project pins and this computer lacks, with no question): after a sync the
/// result counts none missing, and every version the project pins is installed. The scenario
/// computer starts without some of them, and its next sync asks Door43 for none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_downloads_the_pinned_versions_this_computer_lacks() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    let first = synced(a, 41).await;
    assert_eq!(
        first.missing_pins, 0,
        "INV-A-SYNC-LEAVES-NO-PIN-MISSING: the result counts a missing version"
    );
    let installed = installed_on(w.t.app_data.parent().unwrap());
    for version in sample_versions() {
        assert!(installed.contains(&version), "J3: {version} is installed");
    }
    w.fake.clear_requests();
    let second = synced(a, 42).await;
    assert_eq!(second.missing_pins, 0);
    assert_eq!(
        resource_requests(&w.fake),
        Vec::<String>::new(),
        "INV-OPEN-DOWNLOADS-ONLY-WHAT-IS-MISSING: a sync asks for no version that is here"
    );
}

/// The sample's pin of `slot` in `group`, moved by computer `app` to `tag` at `sha`: what a
/// teammate's release upgrade does. Door43 then gives that version as `files` (#1013).
async fn move_pin(
    w: &World,
    app: &App,
    n: u8,
    (group, slot): (tc_journal::PinGroup, Option<tc_resources::SetSlot>),
    (repo, tag, sha): (&str, &str, &str),
    served: bool,
) {
    let at = app
        .sessions()
        .open_screen(&folder(SAMPLE), open_progress())
        .await
        .unwrap()
        .at;
    {
        let reader = app.sessions().reader(&at).unwrap();
        let handle = reader.handle();
        let key = tc_journal::RecordKey::Pins(group);
        let snapshot = handle.snapshot();
        let Some(Record::Pins { value, .. }) = snapshot.fold().projected(&key) else {
            panic!("the sample pins {group:?}");
        };
        let mut pins = tc_resources::ProjectPins::default();
        pins.set_group_value(group, &value).unwrap();
        let pin = match slot {
            Some(slot) => pins.fallback.as_mut().unwrap().pins.get_mut(&slot).unwrap(),
            None => &mut pins.extra_scripture[0].pin,
        };
        assert!(pin.repo.to_string().ends_with(repo), "{pin:?}");
        pin.version = Some(tag.parse().unwrap());
        pin.sha = sha.parse().unwrap();
        let change = tc_journal::command::PlannedChange::new(
            Record::Pins {
                group,
                value: pins.group_value(group).unwrap(),
            },
            snapshot.fold().heads(&key),
            tc_journal::Cause::Edit,
        );
        handle
            .submit(tc_app::backend::StoreCommand::apply_upgrade(
                tc_journal::command::UpgradePlan {
                    changes: vec![change],
                    guards: Vec::new(),
                },
            ))
            .await
            .unwrap();
    }
    post(
        app,
        &Close {
            at,
            request: rid(n),
        },
    )
    .await
    .unwrap();
    if served {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/tc4/test-fixtures/resources/en_tn@v86");
        let file = |name: &str| std::fs::read(dir.join(name)).unwrap();
        w.fake.pin_export(tc_door43_fake::PinnedExport {
            owner: "unfoldingWord".to_owned(),
            name: repo.to_owned(),
            tag: tag.to_owned(),
            revision: sha.to_owned(),
            files: vec![
                tc_door43_fake::SeedFile::regular("metadata.json", file("metadata.json")),
                tc_door43_fake::SeedFile::regular("ingredients/TIT.tsv", file("TIT.tsv")),
            ],
        });
    }
}

const NOTES: (tc_journal::PinGroup, Option<tc_resources::SetSlot>) = (
    tc_journal::PinGroup::Fallback,
    Some(tc_resources::SetSlot::TranslationNotes),
);
const LITERAL: (tc_journal::PinGroup, Option<tc_resources::SetSlot>) =
    (tc_journal::PinGroup::ExtraScripture, None);
const NEW_NOTES: (&str, &str, &str) = ("en_tn", "v92", "9292929292929292929292929292929292929292");

/// B's sync of its project; the result.
async fn b_synced(b: &Teammate, n: u8) -> tc_api::jobs::SyncResultView {
    sign_in_again(&b.t.app, n).await;
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(n + 1),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    match ended(&b.t.app, job).await {
        JobState::Done(JobOutcome::Synced(view)) => view,
        other => panic!("B syncs: {other:?}"),
    }
}

/// The project's pin file as B's project holds it, and as Door43's main holds it.
async fn pin_files(w: &World, b: &Teammate) -> (Vec<u8>, Vec<u8>) {
    const PINS: &str = "ingredients/checking/resources.json";
    let app = &b.t.app;
    let at = app
        .sessions()
        .open_screen(&b.project, open_progress())
        .await
        .unwrap()
        .at;
    let on_b = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .render(&tc_journal::fold::DerivedFile::Resources)
        .unwrap();
    post(
        app,
        &Close {
            at,
            request: rid(99),
        },
    )
    .await
    .unwrap();
    let bare = git2::Repository::open(w.fake.git_dir(PARITY_USER, REPO)).unwrap();
    let tree = bare
        .find_reference("refs/heads/master")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let blob = tree
        .get_path(std::path::Path::new(PINS))
        .unwrap()
        .to_object(&bare)
        .unwrap();
    (on_b, blob.as_blob().unwrap().content().to_vec())
}

/// INV-A-SYNC-LEAVES-NO-PIN-MISSING (#1013): a teammate moved a pin to a version this computer
/// lacks; the next sync installs exactly that commit before its result shows, asks Door43 for
/// nothing else, keeps the pin file as Door43 has it, and counts none missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_teammates_new_pin_is_downloaded_by_the_next_sync() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    move_pin(&w, a, 42, NOTES, NEW_NOTES, true).await;
    sign_in_again(a, 43).await;
    synced(a, 44).await;
    w.fake.clear_requests();
    let view = b_synced(&b, 50).await;
    assert_eq!(view.missing_pins, 0, "INV-A-SYNC-LEAVES-NO-PIN-MISSING");
    assert!(view.not_downloaded.is_empty(), "{:?}", view.not_downloaded);
    assert_eq!(view.download_stopped, None);
    assert!(
        installed_on(b._dir.path()).contains(&format!(
            "git.door43.org/unfoldingWord/en_tn {}",
            NEW_NOTES.2
        )),
        "J3: the pinned commit is installed"
    );
    assert_eq!(
        resource_requests(&w.fake),
        ["/unfoldingWord/en_tn/sb/v92.zip"],
        "INV-OPEN-DOWNLOADS-ONLY-WHAT-IS-MISSING: one request, for the new version"
    );
    let (on_b, on_door43) = pin_files(&w, &b).await;
    assert_eq!(
        on_b, on_door43,
        "the pins do not change: B's file is Door43's"
    );
}

/// Owner ruling of 2026-11-12 ("Yes, sync stands"): a cancel during the sync's download
/// leaves the sync in place. The teammate's change is in the project, B's own change reached
/// Door43, nothing of the cancelled version is installed, and the result says why the
/// version is still missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_during_the_syncs_download_leaves_the_sync_in_place() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    const FROM_A: &str = "Pablo, siervo de Dios, como A lo escribio";
    const FROM_B: &str = "Lo que B escribio en el versiculo dos";
    save_titus_1_1(a, &folder(SAMPLE), 42, FROM_A).await;
    move_pin(&w, a, 43, NOTES, NEW_NOTES, true).await;
    sign_in_again(a, 44).await;
    synced(a, 45).await;
    save_titus(&b.t.app, &b.project, 2, 46, FROM_B).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    sign_in_again(&b.t.app, 47).await;
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(48),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    until("B's download of en_tn waits", || w.fake.held() == 1).await;
    // The card's bar: the job reports the bytes received so far and the size Door43
    // announced for this version.
    let mut bar = None;
    for () in crate::store_world::for_a_minute() {
        let view = post(&b.t.app, &tc_api::jobs::Get { job }).await.unwrap();
        if let Some(JobState::Running(progress)) = view.map(|view| view.state)
            && let tc_api::jobs::Phase::PinnedVersion { pin, .. } = &progress.phase
            && pin.name() == "en_tn v92"
            && progress.done > 0
        {
            bar = Some((progress.done, progress.total));
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let (done, total) = bar.expect("the job reports the bytes of en_tn v92");
    assert!(
        total.is_some_and(|total| total > done),
        "the bar has an end: {done} of {total:?}"
    );
    post(
        &b.t.app,
        &tc_api::jobs::Cancel {
            request: rid(49),
            job,
        },
    )
    .await
    .unwrap();
    let view = match ended(&b.t.app, job).await {
        JobState::Done(JobOutcome::Synced(view)) => view,
        other => panic!("the sync stands after a cancel: {other:?}"),
    };
    w.fake.release_held();
    assert_eq!(
        view.download_stopped,
        Some(tc_api::jobs::DownloadStopped::Cancelled)
    );
    assert_eq!(
        view.missing_pins, 1,
        "the cancelled version is still missing"
    );
    assert_eq!(
        titus_1_1(&b.t.app, &b.project).await.as_deref(),
        Some(FROM_A),
        "the teammate's change is in B's project"
    );
    assert!(
        !installed_on(b._dir.path())
            .iter()
            .any(|v| v.ends_with(NEW_NOTES.2)),
        "nothing of the cancelled version is installed"
    );
    sign_in_again(a, 50).await;
    synced(a, 51).await;
    let at = a
        .sessions()
        .open_screen(&folder(SAMPLE), open_progress())
        .await
        .unwrap()
        .at;
    post(
        a,
        &Close {
            at,
            request: rid(52),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        titus_verse(a, &folder(SAMPLE), 2).await.as_deref(),
        Some(FROM_B),
        "B's own change reached Door43"
    );
}

/// Owner ruling of 2026-11-12 ("Yes, sync stands"): a version Door43 cannot give is passed
/// over. The sync stands, the versions after it are downloaded, and the result names it and
/// why.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_version_door43_cannot_give_is_named_and_the_rest_are_downloaded() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    const GONE: (&str, &str, &str) = ("en_tn", "v93", "9393939393939393939393939393939393939393");
    const NEW_LITERAL: (&str, &str, &str) =
        ("en_ult", "v92", "9292929292929292929292929292929292929292");
    // The notes come first in the download's order, so the literal text comes after the gap.
    move_pin(&w, a, 42, NOTES, GONE, false).await;
    move_pin(&w, a, 43, LITERAL, NEW_LITERAL, true).await;
    sign_in_again(a, 44).await;
    synced(a, 45).await;
    let view = b_synced(&b, 50).await;
    assert_eq!(view.download_stopped, None);
    assert_eq!(
        *view.not_downloaded,
        [tc_api::jobs::NotDownloadedView {
            pin: tc_api::resources::PinLabel {
                repo_path: "git.door43.org/unfoldingWord/en_tn".into(),
                version: Some("v93".into()),
                sha: GONE.2.into(),
            },
            why: PinFailure::NotOnDoor43,
        }]
    );
    assert_eq!(view.missing_pins, 1, "only the version Door43 cannot give");
    assert!(
        installed_on(b._dir.path()).contains(&format!(
            "git.door43.org/unfoldingWord/en_ult {}",
            NEW_LITERAL.2
        )),
        "the version after the gap is installed"
    );
}

/// Door43 does not answer for a version: the sync's download ends there, asks for no further
/// version and names only that one; the sync stands, and the next sync tries again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sync_ends_its_download_when_door43_does_not_answer() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    const NEW_LITERAL: (&str, &str, &str) =
        ("en_ult", "v92", "9292929292929292929292929292929292929292");
    move_pin(&w, a, 42, NOTES, NEW_NOTES, true).await;
    move_pin(&w, a, 43, LITERAL, NEW_LITERAL, true).await;
    sign_in_again(a, 44).await;
    synced(a, 45).await;
    // The notes come first in the download's order; their connection breaks.
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::BreakOff { after: 16 },
    ));
    w.fake.clear_requests();
    let view = b_synced(&b, 50).await;
    assert_eq!(view.download_stopped, None);
    assert_eq!(
        view.not_downloaded
            .iter()
            .map(|failed| (failed.pin.name(), failed.why))
            .collect::<Vec<_>>(),
        [("en_tn v92".to_owned(), PinFailure::Unreachable)]
    );
    assert_eq!(view.missing_pins, 2, "both new versions are still missing");
    assert_eq!(
        resource_requests(&w.fake),
        ["/unfoldingWord/en_tn/sb/v92.zip"],
        "no further version is asked for"
    );
    let next = b_synced(&b, 52).await;
    assert_eq!(next.missing_pins, 0, "the next sync tries again");
}

/// The internet turned off while the sync downloads: the sync stands, and the result says
/// that the download stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_internet_turned_off_during_the_syncs_download_leaves_the_sync_in_place() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    move_pin(&w, a, 42, NOTES, NEW_NOTES, true).await;
    sign_in_again(a, 43).await;
    synced(a, 44).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    sign_in_again(&b.t.app, 45).await;
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(46),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    until("B's download of en_tn waits", || w.fake.held() == 1).await;
    post(
        &b.t.app,
        &tc_api::net::Set {
            request: rid(47),
            on: false,
        },
    )
    .await
    .unwrap();
    w.fake.release_held();
    match ended(&b.t.app, job).await {
        JobState::Done(JobOutcome::Synced(view)) => {
            assert_eq!(
                view.download_stopped,
                Some(tc_api::jobs::DownloadStopped::InternetOff)
            );
            assert_eq!(view.missing_pins, 1);
        }
        other => panic!("the sync stands: {other:?}"),
    }
}

/// The app stopped during the sync's download: at the next start the sync's changes are in
/// the project and nothing of the version is installed; the next sync gets it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_app_stopped_during_the_syncs_download_keeps_the_sync() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let fs = tc_store::fault::FaultFs::new();
    let dir = tempfile::tempdir().unwrap();
    let b = computer_on(&w, &fs, dir.path()).await;
    let JobState::Done(JobOutcome::Created { project }) = opened(&b.app, 42).await else {
        panic!("B opens the sample from Door43");
    };
    const FROM_A: &str = "Pablo, siervo de Dios, como A lo escribio";
    save_titus_1_1(a, &folder(SAMPLE), 43, FROM_A).await;
    move_pin(&w, a, 44, NOTES, NEW_NOTES, true).await;
    sign_in_again(a, 45).await;
    synced(a, 46).await;
    w.fake.inject(FaultRule::once(
        "GET",
        "/unfoldingWord/en_tn/sb/",
        Fault::HoldBody { after: 16 },
    ));
    sign_in_again(&b.app, 47).await;
    post(
        &b.app,
        &SyncProject {
            request: rid(48),
            project: project.clone(),
        },
    )
    .await
    .unwrap();
    until("B's download of en_tn waits", || w.fake.held() == 1).await;
    // The app stops here: its sync never ends. The next start is the same computer.
    drop(b);
    let again = computer_on(&w, &fs, dir.path()).await;
    assert_eq!(
        titus_1_1(&again.app, &project).await.as_deref(),
        Some(FROM_A),
        "the sync's changes are in the project"
    );
    assert!(
        !installed_on(dir.path())
            .iter()
            .any(|v| v.ends_with(NEW_NOTES.2)),
        "nothing of the version is installed"
    );
    w.fake.release_held();
    sign_in_again(&again.app, 49).await;
    let job = post(
        &again.app,
        &SyncProject {
            request: rid(50),
            project,
        },
    )
    .await
    .unwrap();
    match ended(&again.app, job).await {
        JobState::Done(JobOutcome::Synced(view)) => assert_eq!(view.missing_pins, 0),
        other => panic!("the next sync: {other:?}"),
    }
}

fn web_edit(w: &World, path: &str, bytes: Option<&[u8]>) {
    let bare = git2::Repository::open(w.fake.git_dir(PARITY_USER, REPO)).unwrap();
    let head = bare
        .find_reference("refs/heads/master")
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
        Some("refs/heads/master"),
        &sig,
        &sig,
        "web edit",
        &tree,
        &[&head],
    )
    .unwrap();
}

/// INV-OPEN-FROM-DOOR43-LEAVES-NO-PIN-MISSING (#1013; the review of #1025): the pins a project
/// opens with are its journal's. Door43's own copy of the pin file can be gone, damaged, or
/// edited by another tool while the journal holds the pins; the open then still downloads
/// every version the journal pins, and the sync counts none missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_downloads_what_the_journal_pins_whatever_door43s_pin_file_holds() {
    const PINS: &str = "ingredients/checking/resources.json";
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/tc4/sample-burrito")
        .join(PINS);
    // Another tool's edit: the file no longer pins the translation questions.
    let mut edited: serde_json::Value =
        serde_json::from_slice(&std::fs::read(sample).unwrap()).unwrap();
    edited["languageSets"]["fallback"]
        .as_object_mut()
        .unwrap()
        .remove("translationQuestions")
        .expect("the sample pins translation questions");
    let edited = serde_json::to_vec_pretty(&edited).unwrap();
    let cases: [(&str, Option<&[u8]>); 3] = [
        ("the pin file is gone", None),
        ("the pin file is damaged", Some(b"{ not json")),
        ("the pin file lost a pin", Some(&edited)),
    ];
    for (n, (case, bytes)) in (0u8..).zip(cases) {
        let w = <Door43 as SyncPortFixture>::world().await;
        let a = &w.t.app;
        internet_on(a).await;
        sign_in(a).await;
        synced(a, 41).await;
        web_edit(&w, PINS, bytes);
        let (b, dir) = computer_b(&w).await;
        let JobState::Done(JobOutcome::Created { project }) = opened(&b.app, 50 + n).await else {
            panic!("{case}: B opens the sample from Door43");
        };
        assert_eq!(
            installed_on(dir.path()),
            sample_versions(),
            "{case}: every version the journal pins is installed"
        );
        sign_in_again(&b.app, 60 + n).await;
        let job = post(
            &b.app,
            &SyncProject {
                request: rid(70 + n),
                project,
            },
        )
        .await
        .unwrap();
        let JobState::Done(JobOutcome::Synced(view)) = ended(&b.app, job).await else {
            panic!("{case}: B syncs");
        };
        assert_eq!(
            view.missing_pins, 0,
            "INV-OPEN-FROM-DOOR43-LEAVES-NO-PIN-MISSING: {case}, and the fold counts a missing version"
        );
    }
}

fn git_path(service: &str) -> String {
    format!("/{PARITY_USER}/{REPO}.git/git-{service}")
}

/// R13, INV-A-SYNC-NEVER-LOSES-A-SAVE: a connection cut after the teammates' work came in keeps
/// that work and says so; one cut before it changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_connection_keeps_received_work_and_says_so() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 41).await;
    let b = teammate_b(&w).await;
    const FROM_A: &str = "Pablo, siervo de Dios, como A lo escribio";
    save_titus_1_1(a, &folder(SAMPLE), 42, FROM_A).await;
    // Both computers sign in as the parity user, and a sign-in replaces the user's token: each
    // signs in again before it syncs.
    sign_in_again(a, 43).await;
    synced(a, 44).await;
    save_titus(
        &b.t.app,
        &b.project,
        2,
        45,
        "Lo que B escribio en el versiculo dos",
    )
    .await;
    let before_b = titus_1_1(&b.t.app, &b.project).await;

    sign_in_again(&b.t.app, 46).await;
    // Cut before intake: the fetch's pack stops part way.
    w.fake.inject(FaultRule::once(
        "POST",
        &git_path("upload-pack"),
        Fault::BreakOff { after: 0 },
    ));
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(47),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    match ended(&b.t.app, job).await {
        JobState::Failed(ApiError::Refused(Refusal::Sync(SyncFailure::BeforeIntake(_)))) => {}
        other => panic!("a cut fetch fails before intake: {other:?}"),
    }
    assert_eq!(
        titus_1_1(&b.t.app, &b.project).await,
        before_b,
        "nothing changed"
    );

    // Cut after intake: the push's reply never arrives.
    w.fake.inject(FaultRule::once(
        "POST",
        &git_path("receive-pack"),
        Fault::BreakOff { after: 0 },
    ));
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(48),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    let ended_b = ended(&b.t.app, job).await;
    assert_eq!(
        titus_1_1(&b.t.app, &b.project).await.as_deref(),
        Some(FROM_A),
        "INV-A-SYNC-NEVER-LOSES-A-SAVE: A's work came in and stays ({ended_b:?})"
    );
    match ended_b {
        JobState::Failed(ApiError::Refused(Refusal::Sync(SyncFailure::AfterIntake(_)))) => {}
        other => panic!(
            "INV-A-SYNC-NEVER-LOSES-A-SAVE: a push cut after intake says the work came in: {other:?}"
        ),
    }
}

/// A sign-in with its own request id, so it is not the reply of an earlier one.
async fn sign_in_again(app: &App, n: u8) {
    post(
        app,
        &tc_api::account::SignIn {
            request: rid(n),
            login: PARITY_USER.to_owned(),
            password: tc_door43_fake::seeded::PARITY_PASSWORD.to_owned(),
            stay: false,
        },
    )
    .await
    .unwrap();
}

/// The aligner's save of Titus 1:1 in `project`: its placements as they are, marked done or
/// not, so two computers' saves differ.
async fn align_titus_1_1(app: &App, project: &ProjectRef, n: u8, done: bool) {
    use tc_journal::command::AlignmentEdit;
    let key = alignment_1_1();
    let at = app
        .sessions()
        .open_screen(project, open_progress())
        .await
        .unwrap()
        .at;
    let session = app.sessions().reader(&at).unwrap();
    let read = session.read();
    let (alignments, word_bank) = match read.projected(&key) {
        Some(Record::Alignment { value, .. }) => (value.alignments, value.word_bank),
        _ => (Vec::new(), Vec::new()),
    };
    let command = tc_app::backend::StoreCommand::save_alignment(
        read.mint(&key, None).unwrap(),
        read.mint(&tit(1, 1), None).unwrap(),
        AlignmentEdit {
            alignments,
            word_bank,
            done,
        },
    );
    session.handle().submit(command).await.unwrap();
    post(
        app,
        &Close {
            at,
            request: rid(n),
        },
    )
    .await
    .unwrap();
}

fn alignment_1_1() -> tc_journal::RecordKey {
    tc_journal::RecordKey::Alignment(
        tc_journal::BookId::Titus,
        tc_journal::ChapterNo::new(1).unwrap(),
        tc_journal::VerseNo::new(1).unwrap(),
    )
}

async fn synced_project(app: &App, project: &ProjectRef, n: u8) -> tc_api::jobs::SyncResultView {
    sign_in_again(app, n).await;
    let job = post(
        app,
        &SyncProject {
            request: rid(n.wrapping_add(1)),
            project: project.clone(),
        },
    )
    .await
    .unwrap();
    match ended(app, job).await {
        JobState::Done(JobOutcome::Synced(view)) => view,
        other => panic!("the sync ends synced: {other:?}"),
    }
}

/// Owner ruling H5 (tC4 #791): two computers align Titus 1:1 differently between syncs. The
/// newest wins, and a real Door43 sync's Received sheet names the alignment it replaced, as an
/// exchange file's receive does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_door43_sync_names_the_alignment_it_replaced() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 60).await;
    let b = teammate_b(&w).await;
    align_titus_1_1(a, &folder(SAMPLE), 61, true).await;
    align_titus_1_1(&b.t.app, &b.project, 62, false).await;

    let first_b = synced_project(&b.t.app, &b.project, 63).await;
    let view_a = synced_project(a, &folder(SAMPLE), 65).await;
    let view_b = synced_project(&b.t.app, &b.project, 67).await;

    let at = a
        .sessions()
        .open_screen(&folder(SAMPLE), open_progress())
        .await
        .unwrap()
        .at;
    let heads = a
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .heads(&alignment_1_1());
    post(
        a,
        &Close {
            at,
            request: rid(69),
        },
    )
    .await
    .unwrap();
    assert_eq!(heads.len(), 2, "the two alignments of Titus 1:1 met at A");
    assert!(
        first_b.replaced.is_empty(),
        "B's first sync met nothing: {first_b:?}"
    );
    // Each computer that met the other's version is told, whichever won (H5: never silently).
    let titus_1_1 = tc_api::conflicts::ReviewPlace::Verse {
        book: tc_journal::BookId::Titus,
        chapter: 1,
        verse: 1,
    };
    for (who, view) in [("A", &view_a), ("B", &view_b)] {
        let rows: Vec<_> = view
            .replaced
            .iter()
            .filter(|row| row.kind == tc_api::jobs::ReplacedKind::Alignment)
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "INV-H5-RECEIVED-SAYS-WHAT-WAS-REPLACED: {who}'s sync names one alignment: {view:?}"
        );
        assert_eq!(
            rows[0].place, titus_1_1,
            "{who}'s row is Titus 1:1: {view:?}"
        );
        assert_eq!(view.kept_newest, 1, "{who}'s newest-kept count: {view:?}");
    }
}

/// Owner ruling of 2026-10-24: Door43's branch deleted by its owner; the next sync puts this
/// copy back and the toast says so, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deleted_branch_is_put_back_and_the_toast_says_so_once() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    synced(app, 50).await;
    let bare = git2::Repository::open(w.fake.git_dir(PARITY_USER, REPO)).unwrap();
    bare.find_reference("refs/heads/master")
        .unwrap()
        .delete()
        .unwrap();
    assert!(
        synced(app, 51).await.recreated,
        "the toast says the copy was put back"
    );
    assert!(
        bare.find_reference("refs/heads/master").is_ok(),
        "the branch is back"
    );
    assert!(!synced(app, 52).await.recreated, "said once");
}

/// Q7, D98: signing in is the consent, so the first confirmed sync writes the username and sends
/// it at once: right after that one sync, Door43's copy already names this computer's person.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_first_sync_sends_the_username_at_once() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    let device = {
        let at = app
            .sessions()
            .open_screen(&folder(SAMPLE), open_progress())
            .await
            .unwrap()
            .at;
        let device = app.sessions().reader(&at).unwrap().handle().facts().device;
        post(
            app,
            &Close {
                at,
                request: rid(60),
            },
        )
        .await
        .unwrap();
        device
    };
    synced(app, 61).await;
    // Door43's copy, opened as a teammate's computer gets it.
    let (b, _dir) = computer_b(&w).await;
    let app = &b.app;
    let job = post(app, &open(62)).await.unwrap();
    let JobState::Done(tc_api::jobs::JobOutcome::Created { project }) = ended(app, job).await
    else {
        panic!("Door43's copy opens");
    };
    let at = app
        .sessions()
        .open_screen(&project, open_progress())
        .await
        .unwrap()
        .at;
    let profile = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .projected(&tc_journal::RecordKey::DeviceProfile(device));
    let name = match profile {
        Some(Record::DeviceProfile { value, .. }) => {
            value.door43_username.map(|n| n.as_str().to_owned())
        }
        _ => None,
    };
    assert_eq!(
        name.as_deref(),
        Some(PARITY_USER),
        "Door43 has the name after one sync"
    );
}

/// tC4's sync-ok-restored: Door43 lost a teammate's change this computer already holds; the next
/// sync sends it again and the toast says so, counting the change once and no username record.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_door43_lost_is_sent_again_and_counted_once() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    synced(a, 70).await;
    let b = teammate_b(&w).await;
    let before = w.fake.resolve(PARITY_USER, REPO, "master").await.unwrap();
    save_titus(
        &b.t.app,
        &b.project,
        2,
        71,
        "Lo que B escribio, que Door43 perdera",
    )
    .await;
    sign_in_again(&b.t.app, 73).await;
    let job = post(
        &b.t.app,
        &SyncProject {
            request: rid(74),
            project: b.project.clone(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(ended(&b.t.app, job).await, JobState::Done(_)));
    sign_in_again(a, 75).await;
    let first = synced(a, 76).await;
    assert_eq!(
        first.received, 1,
        "B's verse, not B's username record: {first:?}"
    );
    w.fake
        .set_branch(PARITY_USER, REPO, "master", &before)
        .await
        .unwrap();
    let again = synced(a, 77).await;
    assert_eq!(
        again.restored, 1,
        "the lost change is sent again: {again:?}"
    );
}

/// Door43's requests that would write a repository: a create or a push.
fn writes(w: &World) -> Vec<String> {
    w.fake
        .requests()
        .into_iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .filter(|r| r.starts_with("POST /api/v1/user/repos") || r.contains("git-receive-pack"))
        .collect()
}

/// tC4 RISKS #7: a repository of that name on Door43 (a tC3-era one included) is never pushed
/// over; the share is refused before any push and the project stays unshared.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn share_name_taken_on_door43_is_refused_before_any_push() {
    let w = Door43::share_world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    w.fake
        .add_repo(RepoSeed {
            owner: PARITY_USER.to_owned(),
            name: "tc3-era".to_owned(),
            subject: "Bible".to_owned(),
            language: "es-419".to_owned(),
            topics: Vec::new(),
            private: false,
            commits: Vec::new(),
        })
        .await
        .unwrap();
    w.fake.clear_requests();
    let job = post(app, &share(40, &folder(SAMPLE), "tc3-era"))
        .await
        .unwrap();
    assert_eq!(
        ended(app, job).await,
        JobState::Failed(ApiError::Refused(Refusal::Share(
            tc_api::refusal::ShareRefusal::NameExists
        )))
    );
    assert!(
        !writes(&w).iter().any(|r| r.contains("git-receive-pack")),
        "nothing was pushed: {:?}",
        writes(&w)
    );
}

/// INV-PRIVATE-OPEN-ASKS-SIGN-IN-ONCE: an open of a private repository without a sign-in asks
/// it once, and the open after the sign-in gets the project; a 401 or 404 with a sign-in is
/// the refusal, never a second ask.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn open_private_repo_signs_in_and_retries() {
    let w = Door43::share_world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    // A private repository that holds the sample: made empty, then filled by a sync.
    w.fake
        .add_repo(RepoSeed {
            owner: PARITY_USER.to_owned(),
            name: "privado".to_owned(),
            subject: "Bible".to_owned(),
            language: "es-419".to_owned(),
            topics: Vec::new(),
            private: true,
            commits: Vec::new(),
        })
        .await
        .unwrap();
    app.connect_door43(&folder(SAMPLE), PARITY_USER, "privado", "master")
        .await
        .unwrap();
    synced(app, 41).await;
    // Another computer, signed out, opens it.
    let (b, _dir) = computer_b(&w).await;
    let app = &b.app;
    post(app, &tc_api::account::SignOut { request: rid(42) })
        .await
        .unwrap();
    w.fake.clear_requests();
    let job = post(
        app,
        &OpenDoor43 {
            request: rid(43),
            repo: RepoSource::new(PARITY_USER, "privado").unwrap(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ended(app, job).await,
        JobState::Failed(ApiError::NeedsSignIn(
            tc_api::error::SignInReason::NotSignedIn
        )),
        "without a sign-in Door43 hides the repository: the open asks for one"
    );
    assert!(
        w.fake
            .requests()
            .iter()
            .all(|r| r.authorization == tc_door43_fake::AuthSeen::None),
        "the first try carried no token"
    );
    sign_in_again(app, 47).await;
    let after = open_shared(app, 44, "privado").await;
    assert!(
        matches!(
            after,
            JobState::Done(tc_api::jobs::JobOutcome::Created { .. })
        ),
        "the open after the sign-in gets the project: {after:?}"
    );
    assert_eq!(
        open_shared(app, 45, "no-such-repo").await,
        JobState::Failed(ApiError::Refused(Refusal::Sync(SyncFailure::BeforeIntake(
            SyncRefusal::RemoteMissing
        )))),
        "INV-PRIVATE-OPEN-ASKS-SIGN-IN-ONCE: a 404 with a sign-in is the refusal, not a second ask"
    );
}

/// Ruling H14: a computer holds one copy of a project. An open of a repository this computer's
/// project syncs with makes no second copy and names that project, before Door43 is asked
/// anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_a_project_you_have_makes_no_copy_and_offers_yours() {
    let w = Door43::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    let before = listed(app).await;
    w.fake.clear_requests();
    assert_eq!(
        post(app, &open(46)).await,
        Err(ApiError::Refused(Refusal::OpenDoor43(
            OpenDoor43Refusal::AlreadyHere {
                project: folder(SAMPLE)
            }
        )))
    );
    assert_eq!(
        listed(app).await,
        before,
        "INV-ONE-COPY-PER-COMPUTER: no second copy"
    );
    assert_eq!(w.fake.requests(), Vec::new(), "Door43 was asked nothing");
}

/// Ruling H14: an open asks for no name. The project keeps the name it has on Door43, in a
/// folder named for the repository (`open_folder`; its `-2` is tc-api's and the store test's).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_asks_no_name_and_keeps_the_teams_name() {
    let w = Door43::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    synced(app, 47).await;
    let (b, _dir) = computer_b(&w).await;
    let JobState::Done(tc_api::jobs::JobOutcome::Created { project }) =
        ended(&b.app, post(&b.app, &open(48)).await.unwrap()).await
    else {
        panic!("Door43's copy opens");
    };
    assert_eq!(project, folder(REPO));
    let name_of = |home: &tc_api::home::HomeView, project: &ProjectRef| {
        home.cards
            .iter()
            .find(|c| &c.project == project)
            .map(|c| c.name.clone())
    };
    let here = post(app, &tc_api::home::List {}).await.unwrap();
    let there = post(&b.app, &tc_api::home::List {}).await.unwrap();
    assert!(name_of(&here, &folder(SAMPLE)).is_some());
    assert_eq!(
        name_of(&there, &project),
        name_of(&here, &folder(SAMPLE)),
        "INV-ONE-NAME-PER-PROJECT: one name for the whole team"
    );
}

/// A project already on Door43 is never shared again: a second tab's dialog, or a resend with
/// a changed name after a lost reply, would move it to another repository.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shared_project_is_never_shared_to_a_second_repository() {
    let w = Door43::world().await;
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    assert_eq!(
        post(app, &share(60, &folder(SAMPLE), "a-second-repository")).await,
        Err(ApiError::Refused(Refusal::Share(
            tc_api::refusal::ShareRefusal::AlreadyShared
        )))
    );
    assert_eq!(
        writes(&w),
        Vec::<String>::new(),
        "nothing was created or pushed"
    );
}

/// What every import port must do (F1), driven through the app's public API on a store world:
/// post `import/review`, `import/run` and `import/updateBook`, follow the jobs, read the project
/// list. The checks before a port is called are the app's own, so both ports meet them.
mod import_ports {
    use std::sync::Arc;

    use tc_api::ApiError;
    use tc_api::import::{
        FoundBook, ImportDetails, ImportFile, ImportFound, Review, UpdateReport, VersionSlot,
    };
    use tc_api::jobs::{JobOutcome, JobState};
    use tc_api::refusal::{ImportRefusal, Refusal};
    use tc_app::StoreChoice;
    use tc_app::ports::scripted::ScriptedImportPort;
    use tc_core::BookId;
    use tc_store::hooks::Point;

    use super::super::common::{Parts, TestApp, post};
    use super::super::import::{aligned_titus, open_sample, run, tc3_titus, update, upload};
    use super::{ended, listed};
    use crate::store_world::{StoreWorld, store_world};

    pub(super) struct ImportWorld {
        pub dir: tempfile::TempDir,
        pub t: TestApp,
        pub world: StoreWorld,
        pub scripted: Option<Arc<ScriptedImportPort>>,
        pub zip: ImportFile,
    }

    async fn world_with(scripted: Option<Arc<ScriptedImportPort>>) -> ImportWorld {
        let world = store_world();
        let store = world.store();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app-data/uploads")).unwrap();
        super::super::import::install_notes(dir.path());
        let port: Arc<dyn tc_app::ports::ImportPort> = match &scripted {
            Some(port) => port.clone(),
            None => Arc::new(tc_app::import::TcImport),
        };
        let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
            deps.store = StoreChoice::Given(store);
            deps.import = port;
        })
        .await;
        let zip = upload(dir.path(), 9, "cfm_fbt_tit_book.zip", &tc3_titus());
        ImportWorld {
            dir,
            t,
            world,
            scripted,
            zip,
        }
    }

    fn found() -> ImportFound {
        ImportFound {
            details: ImportDetails {
                name: "cfm_fbt".into(),
                code: "cfm".into(),
            },
            licenses: vec!["CC BY-SA 4.0".into()],
            contributors: Vec::new(),
            books: vec![FoundBook {
                book: BookId::Titus,
                chapters: 3,
                verses: 46,
                drafted: 46,
                aligned: 0,
                decisions: 5,
                not_kept: Vec::new(),
            }],
            slots: vec![
                VersionSlot::TranslationNotes,
                VersionSlot::OriginalNewTestament,
            ],
            versification: tc_api::import::SchemeGuess {
                scheme: "eng".into(),
                fit: tc_api::import::SchemeFit::Undecided,
                names: vec!["eng".into()],
            },
        }
    }

    fn details(name: &str) -> ImportDetails {
        ImportDetails {
            name: name.into(),
            code: "cfm".into(),
        }
    }

    /// A port under the contract: how a world is made, and how each case's outcome is arranged.
    pub(super) trait ImportPortFixture {
        /// Whether a successful run writes the project it answers. The scripted port answers a
        /// project the world holds already.
        const RUN_WRITES: bool;
        async fn world() -> ImportWorld;
        /// The next review reads the zip.
        fn review_reads(w: &ImportWorld);
        /// The next run makes a project named `name`; the project it answers.
        fn run_succeeds(w: &ImportWorld, name: &str) -> tc_api::ids::ProjectRef;
        /// The next run fails while it writes; the job's error. [`Self::heal`] ends it.
        fn run_fails(w: &ImportWorld) -> ApiError;
        fn heal(w: &ImportWorld);
        /// The next run stops before its end until [`Self::release`]; `held` waits for it.
        fn hold_run(w: &ImportWorld);
        async fn held(w: &ImportWorld);
        fn release(w: &ImportWorld);
        /// The next Update a book of Titus succeeds.
        fn update_succeeds(w: &ImportWorld);
    }

    pub(super) struct Scripted;

    impl Scripted {
        fn port(w: &ImportWorld) -> &ScriptedImportPort {
            w.scripted.as_deref().expect("the scripted port")
        }
    }

    impl ImportPortFixture for Scripted {
        const RUN_WRITES: bool = false;

        async fn world() -> ImportWorld {
            world_with(Some(Arc::new(ScriptedImportPort::default()))).await
        }

        fn review_reads(w: &ImportWorld) {
            Self::port(w).script_review(Ok(found()));
        }

        fn run_succeeds(w: &ImportWorld, _name: &str) -> tc_api::ids::ProjectRef {
            let project = w.world.bible.clone();
            Self::port(w).script_run(Ok(project.clone()));
            project
        }

        fn run_fails(w: &ImportWorld) -> ApiError {
            let error = ApiError::Refused(Refusal::Import(ImportRefusal::WriteFailed));
            Self::port(w).script_run(Err(error.clone()));
            error
        }

        fn heal(_w: &ImportWorld) {}

        fn hold_run(w: &ImportWorld) {
            Self::port(w).script_run_until_cancelled();
        }

        async fn held(_w: &ImportWorld) {}

        fn release(_w: &ImportWorld) {}

        fn update_succeeds(w: &ImportWorld) {
            Self::port(w).script_update(Ok(UpdateReport {
                book: BookId::Titus,
                imported: 41,
                to_review: 5,
                left_as_it_was: Vec::new(),
                markup_kept: Vec::new(),
                book_added: false,
            }));
        }
    }

    pub(super) struct Real;

    impl ImportPortFixture for Real {
        const RUN_WRITES: bool = true;

        async fn world() -> ImportWorld {
            world_with(None).await
        }

        fn review_reads(_w: &ImportWorld) {}

        fn run_succeeds(_w: &ImportWorld, name: &str) -> tc_api::ids::ProjectRef {
            tc_api::ids::ProjectRef::parse(name).unwrap()
        }

        fn run_fails(w: &ImportWorld) -> ApiError {
            w.world
                .fs
                .fail_writes(Some(std::io::ErrorKind::StorageFull));
            ApiError::Refused(Refusal::Import(ImportRefusal::WriteFailed))
        }

        fn heal(w: &ImportWorld) {
            w.world.fs.fail_writes(None);
        }

        fn hold_run(w: &ImportWorld) {
            w.world.hooks.hold(Point::BeforeStagingRename);
        }

        async fn held(w: &ImportWorld) {
            let hooks = w.world.hooks.clone();
            tokio::task::spawn_blocking(move || hooks.wait_reached(Point::BeforeStagingRename, 1))
                .await
                .unwrap();
        }

        fn release(w: &ImportWorld) {
            w.world.hooks.release(Point::BeforeStagingRename);
        }

        fn update_succeeds(_w: &ImportWorld) {}
    }

    macro_rules! import_port_contract {
        ($name:ident, $fixture:ty) => {
            mod $name {
                use super::*;

                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn an_import_makes_one_project_or_none() {
                    let w = <$fixture>::world().await;
                    let app = &w.t.app;
                    let before = listed(app).await;
                    let error = <$fixture>::run_fails(&w);
                    let job = post(app, &run(1, &w.zip, details("contract_one")))
                        .await
                        .unwrap();
                    assert_eq!(ended(app, job).await, JobState::Failed(error));
                    <$fixture>::heal(&w);
                    assert_eq!(listed(app).await, before, "a failed run adds no project");

                    let project = <$fixture>::run_succeeds(&w, "contract_one");
                    if <$fixture>::RUN_WRITES {
                        assert!(!before.contains(&project), "{project:?} is new");
                    }
                    let job = post(app, &run(2, &w.zip, details("contract_one")))
                        .await
                        .unwrap();
                    assert_eq!(
                        ended(app, job).await,
                        JobState::Done(JobOutcome::Created {
                            project: project.clone()
                        })
                    );
                    let after = listed(app).await;
                    assert!(after.contains(&project), "{project:?} is listed");
                    let added = after.iter().filter(|p| !before.contains(p)).count();
                    assert_eq!(
                        added,
                        usize::from(<$fixture>::RUN_WRITES),
                        "one project, or none"
                    );
                }

                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn a_cancel_leaves_nothing() {
                    let w = <$fixture>::world().await;
                    let app = &w.t.app;
                    let before = listed(app).await;
                    <$fixture>::hold_run(&w);
                    let job = post(app, &run(3, &w.zip, details("contract_cancel")))
                        .await
                        .unwrap();
                    <$fixture>::held(&w).await;
                    assert_eq!(listed(app).await, before, "nothing is listed while it runs");
                    app.jobs().cancel(job);
                    <$fixture>::release(&w);
                    match ended(app, job).await {
                        JobState::Cancelled => {
                            assert_eq!(listed(app).await, before, "a cancel leaves nothing")
                        }
                        // The real create was past its last check: it placed the whole project.
                        JobState::Done(JobOutcome::Created { project }) => {
                            assert!(<$fixture>::RUN_WRITES);
                            assert!(listed(app).await.contains(&project));
                        }
                        other => panic!("{other:?}"),
                    }
                }

                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn a_name_in_use_is_refused_on_review() {
                    let w = <$fixture>::world().await;
                    let app = &w.t.app;
                    <$fixture>::review_reads(&w);
                    let in_use = details(w.world.bible.as_str());
                    let review = post(
                        app,
                        &Review {
                            files: vec![w.zip.clone()],
                            details: Some(in_use.clone()),
                            use_installed: None,
                            versification: None,
                        },
                    )
                    .await
                    .unwrap();
                    assert_eq!(review.found.books[0].book, BookId::Titus);
                    assert_eq!(
                        review.refusal,
                        Some(Refusal::Import(ImportRefusal::NameExists))
                    );
                    let before = listed(app).await;
                    assert_eq!(
                        post(app, &run(4, &w.zip, in_use)).await,
                        Err(ApiError::Refused(Refusal::Import(
                            ImportRefusal::NameExists
                        )))
                    );
                    assert_eq!(listed(app).await, before);
                }

                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn update_a_book_reports_and_refuses_another_book() {
                    let w = <$fixture>::world().await;
                    let app = &w.t.app;
                    let at = open_sample(&w.t).await;
                    let other = aligned_titus().replacen("\\id TIT", "\\id PHM", 1);
                    let file = upload(w.dir.path(), 10, "PHM.usfm", other.as_bytes());
                    assert!(matches!(
                        post(app, &update(5, &at, BookId::Titus, &file)).await,
                        Err(ApiError::Refused(Refusal::Import(
                            ImportRefusal::UpdateOtherBook { .. }
                        )))
                    ));
                    <$fixture>::update_succeeds(&w);
                    let file = upload(w.dir.path(), 11, "TIT.usfm", aligned_titus().as_bytes());
                    let job = post(app, &update(6, &at, BookId::Titus, &file))
                        .await
                        .unwrap();
                    match ended(app, job).await {
                        JobState::Done(JobOutcome::BookUpdated(report)) => {
                            assert_eq!(report.book, BookId::Titus);
                            assert!(report.imported > 0 && report.to_review > 0, "{report:?}");
                        }
                        other => panic!("{other:?}"),
                    }
                }
            }
        };
    }

    import_port_contract!(scripted, Scripted);
    import_port_contract!(tc_import, Real);
}

/// Story 1, frame 1 of `project` saved as `text`; then closed.
async fn save_frame_1_1(app: &App, project: &ProjectRef, n: u8, text: &str) {
    let at = app
        .sessions()
        .open_screen(project, open_progress())
        .await
        .unwrap()
        .at;
    let minted = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .mint(&frame_1_1(), None)
        .unwrap();
    post(
        app,
        &tc_api::story::SaveFrame {
            at: at.clone(),
            request: rid(n),
            shown: shown(&minted).unwrap(),
            text: text.to_owned(),
        },
    )
    .await
    .unwrap();
    post(
        app,
        &Close {
            at,
            request: rid(n.wrapping_add(1)),
        },
    )
    .await
    .unwrap();
}

fn frame_1_1() -> tc_journal::RecordKey {
    let story = tc_journal::StoryNo::new(1).unwrap();
    tc_journal::RecordKey::Frame(story, tc_journal::FrameNo::new(1))
}

/// J18, G7 for frames (#761): two computers change the same frame of a shared story project
/// from the same version. A real Door43 sync keeps both and tells the person three ways: its
/// toast counts one frame conflict (never a verse conflict), Home's story card shows the
/// chip, and the story screen's Review counts it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_frame_two_teammates_changed_is_counted_on_the_toast_the_card_and_the_story_screen() {
    let w = <Door43 as SyncPortFixture>::world().await;
    let a = &w.t.app;
    internet_on(a).await;
    sign_in(a).await;
    let stories = folder(STORIES);
    let shared = synced_project(a, &stories, 70).await;
    assert_eq!(
        (shared.frame_conflicts, shared.verse_conflicts),
        (Some(0), 0)
    );
    let (b, _dir) = computer_b(&w).await;
    let job = post(
        &b.app,
        &OpenDoor43 {
            request: rid(72),
            repo: RepoSource::new(PARITY_USER, STORY_REPO).unwrap(),
        },
    )
    .await
    .unwrap();
    let JobState::Done(JobOutcome::Created { project: b_stories }) = ended(&b.app, job).await
    else {
        panic!("B opens the story project from Door43");
    };
    save_frame_1_1(
        &b.app,
        &b_stories,
        73,
        "Dios creó todo, como B lo escribió.",
    )
    .await;
    synced_project(&b.app, &b_stories, 75).await;
    save_frame_1_1(a, &stories, 77, "Dios creó todo, como A lo escribió.").await;

    let view = synced_project(a, &stories, 79).await;
    assert_eq!(
        (view.frame_conflicts, view.verse_conflicts),
        (Some(1), 0),
        "the toast counts one frame conflict: {view:?}"
    );
    let card = card_where(a, &stories, |card| {
        card.conflicts == tc_api::shown::Known::Known(1)
    })
    .await;
    assert_eq!(card.kind, tc_api::home::ProjectKind::Stories);
    let at = a
        .sessions()
        .open_screen(&stories, open_progress())
        .await
        .unwrap()
        .at;
    let story: tc_api::story::StoryView = post(
        a,
        &tc_api::story::Open {
            at: at.clone(),
            story: tc_api::ids::StoryNo::new(1).unwrap(),
        },
    )
    .await
    .unwrap();
    assert_eq!(story.conflicts, 1, "the story screen's Review counts it");
    post(
        a,
        &Close {
            at,
            request: rid(81),
        },
    )
    .await
    .unwrap();
}
