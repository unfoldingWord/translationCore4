//! BT Servant application service contract tests (J33, #1116):
//! - `INV-BTS-TOLD-BEFORE-FIRST-SEND`
//! - `INV-BTS-SENDS-NO-PROJECT-TEXT`
//! - `INV-BTS-STORIES-WAIT-FOR-THE-GATE`
//! - `INV-BTS-ONE-ASK-AT-A-TIME`
//! - `INV-BTS-LEAVES-THE-PROJECT-ALONE`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tc_api::ApiError;
use tc_api::app::{Hello, HelloView};
use tc_api::bts::{
    Ask, AskStarted, BtsEvent, BtsFailureKind, BtsPlace, BtsQuestion, BtsScope, BtsTurnOutcome,
    BtsUnfinishedReason, Clear, ClearView, Stop, StopView, ThreadNotice, ThreadQuery, ThreadView,
};
use tc_api::event::Event;
use tc_api::ids::{ProjectId, ProjectRef, Scope, StoryNo};
use tc_api::net::Set as NetSet;
use tc_api::refusal::{BtsRefusal, Refusal};
use tc_api::session::Close;
use tc_api::test::Reset;
use tc_app::backend::ProjectStore;
use tc_app::backend::memory::MemoryProject;
use tc_app::config::ProjectsFolder;
use tc_app::events::Next;
use tc_app::prefs::{AppDataFiles, AppDataPath};
use tc_app::{App, BtsOverride, BtsSource, StoreChoice};
use tc_bts::BtsUserId;
use tc_bts_fake::{FAKE_KEY, FakeBts, Reply, Step, frame};
use tc_core::BookId;

use super::common::{Parts, TestApp, open_kr_ulb, post, rid, until};
use super::store::make_project;

const OBS_ID: &str = "22222222-2222-4222-8222-222222222222";

fn tit() -> BookId {
    "TIT".parse().unwrap()
}

fn titus_1_3() -> BtsPlace {
    BtsPlace::verse(tit(), 1, 3).unwrap()
}

fn titus_scope() -> BtsScope {
    BtsScope::Book { book: tit() }
}

fn obs_12_3() -> BtsPlace {
    BtsPlace::Frame {
        story: StoryNo::new(12).unwrap(),
        frame: 3,
    }
}

fn bts_override(fake: &FakeBts) -> BtsSource {
    BtsSource::Override(BtsOverride::parse_loopback(fake.url(), FAKE_KEY).unwrap())
}

async fn start_with_bts(dir: &Path, parts: &Parts, fake: &FakeBts, stories: bool) -> TestApp {
    let source = bts_override(fake);
    TestApp::start_with(dir, parts, move |_, deps| {
        deps.bts = source;
        deps.bts_stories = stories;
    })
    .await
}

async fn set_internet(app: &App, on: bool) {
    static NEXT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    post(
        app,
        &NetSet {
            request: rid(n),
            on,
        },
    )
    .await
    .unwrap();
}

async fn hello(app: &App) -> HelloView {
    post(
        app,
        &Hello {
            languages: Vec::new(),
        },
    )
    .await
    .unwrap()
}

async fn drain_bts_until<F>(sub: &mut tc_app::events::Subscription, mut stop: F) -> Vec<BtsEvent>
where
    F: FnMut(&BtsEvent) -> bool,
{
    let mut events = Vec::new();
    for _ in 0..200 {
        let next = tokio::time::timeout(Duration::from_secs(5), sub.next())
            .await
            .expect("event arrived in time");
        if let Next::Frame(frame) = next
            && let Event::Bts(ev) = frame.event
        {
            let done = stop(&ev);
            events.push(ev);
            if done {
                return events;
            }
        }
    }
    panic!("did not observe expected BT Servant terminal event; saw {events:?}");
}

fn ask_req(scope: Scope, req_n: u8, place: BtsPlace, q: &str, told: bool) -> Ask {
    Ask {
        at: scope,
        request: rid(req_n),
        place,
        question: BtsQuestion::parse(q).unwrap(),
        told,
    }
}

fn is_terminal(ev: &BtsEvent) -> bool {
    matches!(
        ev,
        BtsEvent::Done { .. } | BtsEvent::Stopped { .. } | BtsEvent::Failed { .. }
    )
}

fn hash_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_owned();
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

#[tokio::test]
async fn inv_bts_told_before_first_send() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session = open_kr_ulb(&t.app).await;
    let scope = session.at;

    // 1. Internet off + told=false -> NeedsInternet(BtServant), nothing sent, no notice file.
    let err = post(
        &t.app,
        &ask_req(scope.clone(), 1, titus_1_3(), "Who is speaking?", false),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::NeedsInternet(tc_api::NetKind::BtServant),
        "INV-BTS-TOLD-BEFORE-FIRST-SEND: offline asks internet question"
    );
    assert!(fake.heard().is_empty());
    assert!(t.files.read(&AppDataPath::bts_notice()).unwrap().is_none());

    // 2. Internet on + told=false -> Refused(NeedsNotice), nothing sent.
    set_internet(&t.app, true).await;
    let err = post(
        &t.app,
        &ask_req(scope.clone(), 2, titus_1_3(), "Who is speaking?", false),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::Refused(Refusal::Bts(BtsRefusal::NeedsNotice)),
        "INV-BTS-TOLD-BEFORE-FIRST-SEND: first online ask without told=true is refused"
    );
    assert!(fake.heard().is_empty());

    // 3. Internet on + told=true -> writes notice.json, sends, emits NoticeAccepted + Done.
    fake.reply(Reply::answer("Paul writes."));
    let mut sub = t.app.events().subscribe(0);
    let started: AskStarted = post(
        &t.app,
        &ask_req(scope.clone(), 3, titus_1_3(), "Who is speaking?", true),
    )
    .await
    .unwrap();
    assert!(started.kept);
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(e, BtsEvent::NoticeAccepted)));
    assert!(events.iter().any(|e| matches!(
        e,
        BtsEvent::Done { answer, kept: true, .. } if answer == "Paul writes."
    )));
    assert!(t.files.read(&AppDataPath::bts_notice()).unwrap().is_some());
    assert!(hello(&t.app).await.bts.told);

    // 4. Second ask with told=false succeeds without notice.
    fake.reply(Reply::answer("Yes."));
    let _started2 = post(
        &t.app,
        &ask_req(scope.clone(), 4, titus_1_3(), "Again?", false),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub, is_terminal).await;
    assert_eq!(fake.heard().len(), 2);

    // 5. Restart over the same app_data -> HelloView.bts.told == true, ask with told=false works.
    t.app.quit().await;
    let t2 = start_with_bts(dir.path(), &parts, &fake, false).await;
    assert!(hello(&t2.app).await.bts.told);
    let s2 = open_kr_ulb(&t2.app).await;
    set_internet(&t2.app, true).await;
    fake.reply(Reply::answer("Still told."));
    let mut sub2 = t2.app.events().subscribe(0);
    post(
        &t2.app,
        &ask_req(s2.at, 5, titus_1_3(), "After restart?", false),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub2, is_terminal).await;
    assert_eq!(fake.heard().len(), 3);
    t2.app.quit().await;

    // 6. Corrupt notice.json -> restart treats as told=false and refuses told=false.
    parts
        .files
        .write(&AppDataPath::bts_notice(), b"{corrupt")
        .unwrap();
    let t3 = start_with_bts(dir.path(), &parts, &fake, false).await;
    assert!(!hello(&t3.app).await.bts.told);
    let s3 = open_kr_ulb(&t3.app).await;
    set_internet(&t3.app, true).await;
    let err = post(
        &t3.app,
        &ask_req(s3.at, 6, titus_1_3(), "Corrupt notice?", false),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::Refused(Refusal::Bts(BtsRefusal::NeedsNotice))
    );
    assert_eq!(fake.heard().len(), 3);
}

#[tokio::test]
async fn inv_bts_sends_no_project_text() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session = open_kr_ulb(&t.app).await;
    set_internet(&t.app, true).await;

    // First ask completes; second ask is stopped so it stays unfinished.
    fake.reply(Reply::answer("Paul is the author."));
    let mut sub = t.app.events().subscribe(0);
    post(
        &t.app,
        &ask_req(session.at.clone(), 1, titus_1_3(), "Who wrote this?", true),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    // Check exact 6-field JSON body of first request.
    let heard = fake.heard();
    assert_eq!(heard.len(), 1);
    let body: Value = serde_json::from_str(&heard[0].body).unwrap();
    let obj = body.as_object().unwrap();
    let keys: BTreeSet<&str> = obj.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "user_id",
            "message",
            "message_type",
            "history",
            "suppress_memory",
            "suppress_welcome",
        ]),
        "INV-BTS-SENDS-NO-PROJECT-TEXT: exact 6 fields only"
    );
    let expected_uid = BtsUserId::from_installation_secret(&parts.store.installation_secret());
    assert_eq!(obj["user_id"], json!(expected_uid.as_str()));
    assert_eq!(obj["message"], json!("Titus 1:3\n\nWho wrote this?"));
    assert_eq!(obj["message_type"], json!("text"));
    assert_eq!(obj["history"], json!([]));
    assert_eq!(obj["suppress_memory"], json!(true));
    assert_eq!(obj["suppress_welcome"], json!(true));

    // Second ask stopped mid-stream (unfinished turn must NOT enter history of third ask).
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Partial")),
        Step::Wait(Duration::from_secs(60)),
    ]));
    let started2: AskStarted = post(
        &t.app,
        &ask_req(session.at.clone(), 2, titus_1_3(), "Will stop?", false),
    )
    .await
    .unwrap();
    drain_bts_until(&mut sub, |e| matches!(e, BtsEvent::Piece { .. })).await;
    let stopped: StopView = post(
        &t.app,
        &Stop {
            request: rid(3),
            ask: Some(started2.ask),
        },
    )
    .await
    .unwrap();
    assert!(stopped.stopped);
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    // Third ask should carry only the first (answered) turn in history.
    fake.reply(Reply::answer("Follow-up."));
    post(
        &t.app,
        &ask_req(session.at.clone(), 4, titus_1_3(), "Follow up?", false),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    let heard3 = fake.heard();
    assert_eq!(heard3.len(), 3);
    let body3: Value = serde_json::from_str(&heard3[2].body).unwrap();
    let hist = body3["history"].as_array().unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(
        hist[0]["user_message"],
        json!("Titus 1:3\n\nWho wrote this?")
    );
    assert_eq!(hist[0]["assistant_response"], json!("Paul is the author."));
}

#[tokio::test]
async fn inv_bts_leaves_the_project_alone() {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    let app_data = dir.path().join("app-data");
    std::fs::create_dir_all(&projects).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();
    let project_dir = make_project(&app_data, &projects, "titus");

    let fake = FakeBts::start().await.unwrap();
    let source = bts_override(&fake);
    // Warm one open+quit cycle so first-open cache files exist before the BT Servant baseline.
    {
        let p = projects.clone();
        let a = app_data.clone();
        let s = source.clone();
        let warm_app = super::common::try_start(dir.path(), &Parts::new(), move |cfg, deps| {
            cfg.app_data = a;
            cfg.projects = ProjectsFolder::Given(p);
            deps.files = tc_app::FilesChoice::OnDisk;
            deps.store = StoreChoice::OnDisk;
            deps.bts = s;
        })
        .await
        .unwrap();
        let warm = warm_app
            .sessions()
            .open_screen(
                &ProjectRef::parse("titus").unwrap(),
                super::common::open_progress(),
            )
            .await
            .unwrap();
        post(
            &warm_app,
            &Close {
                at: warm.at,
                request: rid(90),
            },
        )
        .await
        .unwrap();
        warm_app.quit().await;
    }
    let before = hash_tree(&project_dir);

    let app = super::common::try_start(dir.path(), &Parts::new(), move |cfg, deps| {
        cfg.app_data = app_data.clone();
        cfg.projects = ProjectsFolder::Given(projects.clone());
        deps.files = tc_app::FilesChoice::OnDisk;
        deps.store = StoreChoice::OnDisk;
        deps.bts = source;
    })
    .await
    .unwrap();

    let session = app
        .sessions()
        .open_screen(
            &ProjectRef::parse("titus").unwrap(),
            super::common::open_progress(),
        )
        .await
        .unwrap();

    set_internet(&app, true).await;
    fake.reply(Reply::answer("Paul writes."));
    let mut sub = app.events().subscribe(0);
    post(
        &app,
        &ask_req(session.at.clone(), 1, titus_1_3(), "Who?", true),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    post(
        &app,
        &Clear {
            at: session.at.clone(),
            request: rid(2),
            scope: titus_scope(),
        },
    )
    .await
    .unwrap();
    post(
        &app,
        &Close {
            at: session.at,
            request: rid(3),
        },
    )
    .await
    .unwrap();
    app.quit().await;

    let after = hash_tree(&project_dir);
    assert_eq!(
        before, after,
        "INV-BTS-LEAVES-THE-PROJECT-ALONE: project files must be byte-for-byte identical"
    );
}

#[tokio::test]
async fn inv_bts_stories_wait_for_the_gate() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    parts
        .store
        .add(
            ProjectRef::parse("my_obs").unwrap(),
            MemoryProject::empty(
                tc_journal::ProjectId::parse(OBS_ID).unwrap(),
                tc_journal::fold::ProjectKind::Stories,
            ),
        )
        .unwrap();

    // 1. Gate off (default).
    let t_off = start_with_bts(dir.path(), &parts, &fake, false).await;
    assert!(!hello(&t_off.app).await.bts.stories_enabled);
    let obs_session = t_off
        .app
        .sessions()
        .open_screen(
            &ProjectRef::parse("my_obs").unwrap(),
            super::common::open_progress(),
        )
        .await
        .unwrap();
    set_internet(&t_off.app, true).await;
    let err = post(
        &t_off.app,
        &ThreadQuery {
            at: obs_session.at.clone(),
            scope: BtsScope::Stories,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::Refused(Refusal::Bts(BtsRefusal::StoriesDisabled)),
        "INV-BTS-STORIES-WAIT-FOR-THE-GATE"
    );
    let err = post(
        &t_off.app,
        &ask_req(obs_session.at.clone(), 1, obs_12_3(), "What happens?", true),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::Refused(Refusal::Bts(BtsRefusal::StoriesDisabled)),
        "INV-BTS-STORIES-WAIT-FOR-THE-GATE"
    );
    assert!(fake.heard().is_empty());
    t_off.app.quit().await;

    // 2. Gate on.
    let t_on = start_with_bts(dir.path(), &parts, &fake, true).await;
    assert!(hello(&t_on.app).await.bts.stories_enabled);
    let obs_session2 = t_on
        .app
        .sessions()
        .open_screen(
            &ProjectRef::parse("my_obs").unwrap(),
            super::common::open_progress(),
        )
        .await
        .unwrap();
    set_internet(&t_on.app, true).await;
    fake.reply(Reply::answer("David repented."));
    let mut sub = t_on.app.events().subscribe(0);
    post(
        &t_on.app,
        &ask_req(
            obs_session2.at.clone(),
            2,
            obs_12_3(),
            "What happens?",
            true,
        ),
    )
    .await
    .unwrap();
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    let heard = fake.heard();
    assert_eq!(heard.len(), 1);
    let body: Value = serde_json::from_str(&heard[0].body).unwrap();
    assert_eq!(
        body["message"],
        json!("Open Bible Stories 12:3\n\nWhat happens?")
    );

    let view: ThreadView = post(
        &t_on.app,
        &ThreadQuery {
            at: obs_session2.at,
            scope: BtsScope::Stories,
        },
    )
    .await
    .unwrap();
    assert_eq!(view.turns.len(), 1);
    assert_eq!(view.turns[0].place, obs_12_3());
    assert_eq!(
        view.turns[0].outcome,
        BtsTurnOutcome::Answered {
            text: "David repented.".to_owned()
        }
    );
}

#[tokio::test]
async fn inv_bts_one_ask_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session = open_kr_ulb(&t.app).await;
    set_internet(&t.app, true).await;

    fake.reply(Reply::Silent);
    let mut sub = t.app.events().subscribe(0);
    let started: AskStarted = post(
        &t.app,
        &ask_req(session.at.clone(), 1, titus_1_3(), "First?", true),
    )
    .await
    .unwrap();
    until("fake received first request", || fake.heard().len() == 1).await;

    // Second ask is refused with Busy while first is in flight.
    let err = post(
        &t.app,
        &ask_req(session.at.clone(), 2, titus_1_3(), "Second?", false),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        ApiError::Refused(Refusal::Bts(BtsRefusal::Busy)),
        "INV-BTS-ONE-ASK-AT-A-TIME"
    );
    assert_eq!(fake.heard().len(), 1);

    // Stop frees the slot for the next ask.
    let stopped: StopView = post(
        &t.app,
        &Stop {
            request: rid(3),
            ask: Some(started.ask),
        },
    )
    .await
    .unwrap();
    assert!(stopped.stopped);
    let _ = drain_bts_until(&mut sub, is_terminal).await;

    fake.reply(Reply::answer("Now free."));
    post(
        &t.app,
        &ask_req(session.at, 4, titus_1_3(), "Third?", false),
    )
    .await
    .unwrap();
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(e, BtsEvent::Done { .. })));
}

#[tokio::test]
async fn bts_handles_not_set_up_and_api_errors_and_interruptions() {
    let dir = tempfile::tempdir().unwrap();
    let parts = Parts::new();

    // 1. NotSetUp build.
    let t_none = TestApp::start_with(dir.path(), &parts, |_, deps| {
        deps.bts = BtsSource::NotSetUp;
    })
    .await;
    assert!(!hello(&t_none.app).await.bts.available);
    let s_none = open_kr_ulb(&t_none.app).await;
    set_internet(&t_none.app, true).await;
    let err = post(
        &t_none.app,
        &ask_req(s_none.at, 1, titus_1_3(), "Any?", true),
    )
    .await
    .unwrap_err();
    assert_eq!(err, ApiError::Refused(Refusal::Bts(BtsRefusal::NotSetUp)));
    t_none.app.quit().await;

    // 2. Refusals and stream failures against FakeBts.
    let fake = FakeBts::start().await.unwrap();
    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session = open_kr_ulb(&t.app).await;
    set_internet(&t.app, true).await;
    let mut sub = t.app.events().subscribe(0);

    let error_cases = [
        (
            Reply::refuse(403, json!({"code": "invalid_api_key"})),
            BtsFailureKind::KeyRefused,
        ),
        (
            Reply::refuse(429, json!({"code": "RATE_LIMIT_EXCEEDED"})),
            BtsFailureKind::Busy,
        ),
        (
            Reply::refuse(500, json!({"error": "boom"})),
            BtsFailureKind::Failed,
        ),
        (
            Reply::Stream(vec![Step::Frame(frame::error())]),
            BtsFailureKind::Failed,
        ),
        (
            Reply::Stream(vec![Step::Frame(frame::progress("Cut"))]),
            BtsFailureKind::Dropped,
        ),
        (
            Reply::Stream(vec![Step::Line("data: {not json".to_owned())]),
            BtsFailureKind::Unreadable,
        ),
    ];
    for (idx, (reply, expected_reason)) in error_cases.into_iter().enumerate() {
        fake.reply(reply);
        post(
            &t.app,
            &ask_req(
                session.at.clone(),
                10 + u8::try_from(idx).unwrap(),
                titus_1_3(),
                &format!("Case {idx}?"),
                idx == 0,
            ),
        )
        .await
        .unwrap();
        let events = drain_bts_until(&mut sub, is_terminal).await;
        assert!(
            events.iter().any(|e| matches!(
                e,
                BtsEvent::Failed { reason, .. } if *reason == expected_reason
            )),
            "case {idx}: expected {expected_reason:?}, got {events:?}"
        );
    }

    // 3. status_queued emits BtsEvent::Queued.
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::status("status_queued")),
        Step::Frame(frame::status("status_processing")),
        Step::Frame(frame::complete("After queue.", true)),
    ]));
    post(
        &t.app,
        &ask_req(session.at.clone(), 20, titus_1_3(), "Queued?", false),
    )
    .await
    .unwrap();
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(e, BtsEvent::Queued { .. })));
    assert!(events.iter().any(|e| matches!(e, BtsEvent::Done { .. })));

    // 4. Internet turned off mid-stream ends immediately with Offline and keeps partial text.
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Halfway")),
        Step::Wait(Duration::from_secs(60)),
    ]));
    post(
        &t.app,
        &ask_req(session.at.clone(), 21, titus_1_3(), "Offline mid?", false),
    )
    .await
    .unwrap();
    drain_bts_until(&mut sub, |e| matches!(e, BtsEvent::Piece { .. })).await;
    set_internet(&t.app, false).await;
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(
        e,
        BtsEvent::Failed {
            reason: BtsFailureKind::Offline,
            so_far,
            ..
        } if so_far == "Halfway"
    )));

    // 5. bts/clear stops an active stream and clears the thread.
    set_internet(&t.app, true).await;
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Streaming")),
        Step::Wait(Duration::from_secs(60)),
    ]));
    post(
        &t.app,
        &ask_req(session.at.clone(), 22, titus_1_3(), "Clear mid?", false),
    )
    .await
    .unwrap();
    drain_bts_until(&mut sub, |e| matches!(e, BtsEvent::Piece { .. })).await;
    let cleared: ClearView = post(
        &t.app,
        &Clear {
            at: session.at.clone(),
            request: rid(23),
            scope: titus_scope(),
        },
    )
    .await
    .unwrap();
    assert!(cleared.cleared);
    let view: ThreadView = post(
        &t.app,
        &ThreadQuery {
            at: session.at.clone(),
            scope: titus_scope(),
        },
    )
    .await
    .unwrap();
    assert!(view.turns.is_empty());
    assert!(view.active.is_none());

    // 6. session/close cancels active stream and persists Stopped.
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Before close")),
        Step::Wait(Duration::from_secs(60)),
    ]));
    post(
        &t.app,
        &ask_req(session.at.clone(), 24, titus_1_3(), "Close mid?", false),
    )
    .await
    .unwrap();
    drain_bts_until(&mut sub, |e| matches!(e, BtsEvent::Piece { .. })).await;
    post(
        &t.app,
        &Close {
            at: session.at,
            request: rid(25),
        },
    )
    .await
    .unwrap();
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(
        e,
        BtsEvent::Stopped { so_far, .. } if so_far == "Before close"
    )));
    let s2 = open_kr_ulb(&t.app).await;
    let view2: ThreadView = post(
        &t.app,
        &ThreadQuery {
            at: s2.at,
            scope: titus_scope(),
        },
    )
    .await
    .unwrap();
    assert_eq!(view2.turns.len(), 1);
    assert_eq!(
        view2.turns[0].outcome,
        BtsTurnOutcome::Unfinished {
            text: "Before close".to_owned(),
            why: BtsUnfinishedReason::Stopped,
        }
    );
}

#[tokio::test]
async fn bts_surfaces_set_aside_notice_and_full_disk_kept_false() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    let pid = ProjectId::parse(super::common::PROJECT_ID).unwrap();
    let thread_path = AppDataPath::bts_thread(&pid, "TIT.json");
    parts.files.write(&thread_path, b"not json").unwrap();

    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session = open_kr_ulb(&t.app).await;
    let view: ThreadView = post(
        &t.app,
        &ThreadQuery {
            at: session.at.clone(),
            scope: titus_scope(),
        },
    )
    .await
    .unwrap();
    assert_eq!(view.notice, Some(ThreadNotice::SetAside));
    assert!(view.turns.is_empty());

    // Full disk during answer save reports kept=false without dropping the Done event.
    set_internet(&t.app, true).await;
    fake.reply(Reply::Stream(vec![
        Step::Wait(Duration::from_millis(20)),
        Step::Frame(frame::complete("Full disk answer.", true)),
    ]));
    let mut sub = t.app.events().subscribe(0);
    post(
        &t.app,
        &ask_req(session.at.clone(), 1, titus_1_3(), "Disk full?", true),
    )
    .await
    .unwrap();
    t.files.fail_writes(true);
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(
        e,
        BtsEvent::Done { answer, kept: false, .. } if answer == "Full disk answer."
    )));

    // Reset clears notice.json and active ask.
    t.files.fail_writes(false);
    post(&t.app, &Reset { request: rid(2) }).await.unwrap();
    assert!(!hello(&t.app).await.bts.told);
}

#[tokio::test]
async fn session_open_of_another_project_cancels_active_bts_ask() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeBts::start().await.unwrap();
    let parts = Parts::new();
    let project_b_id =
        tc_journal::ProjectId::parse("33333333-3333-4333-8333-333333333333").unwrap();
    parts
        .store
        .add(
            ProjectRef::parse("project_b").unwrap(),
            MemoryProject::empty(project_b_id, tc_journal::fold::ProjectKind::Bible),
        )
        .unwrap();

    let t = start_with_bts(dir.path(), &parts, &fake, false).await;
    let session_a = open_kr_ulb(&t.app).await;
    set_internet(&t.app, true).await;

    fake.reply(Reply::Silent);
    let mut sub = t.app.events().subscribe(0);
    post(
        &t.app,
        &ask_req(session_a.at, 1, titus_1_3(), "Stalled on A?", true),
    )
    .await
    .unwrap();
    until("fake received project A request", || {
        fake.heard().len() == 1
    })
    .await;

    // Switching directly via session/open without session/close must cancel project A's ask.
    let job = post(
        &t.app,
        &tc_api::session::Open {
            request: tc_api::ids::RequestId::from_bytes([99; 16]),
            project: ProjectRef::parse("project_b").unwrap(),
            unit: None,
        },
    )
    .await
    .unwrap();
    let mut watch = t.app.jobs().watch(job).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(15), async {
        watch
            .wait_for(tc_app::jobs::JobRegistry::is_ended)
            .await
            .unwrap()
            .clone()
    })
    .await
    .expect("session/open ended");
    let session_b = match ended {
        tc_api::jobs::JobState::Done(tc_api::jobs::JobOutcome::Opened(opened)) => opened.session,
        other => panic!("unexpected session/open state: {other:?}"),
    };
    let events = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events.iter().any(|e| matches!(e, BtsEvent::Stopped { .. })));

    fake.reply(Reply::answer("Answer on B."));
    post(
        &t.app,
        &ask_req(session_b.at, 2, titus_1_3(), "Works on B?", false),
    )
    .await
    .unwrap();
    let events_b = drain_bts_until(&mut sub, is_terminal).await;
    assert!(events_b.iter().any(|e| matches!(e, BtsEvent::Done { .. })));
}
