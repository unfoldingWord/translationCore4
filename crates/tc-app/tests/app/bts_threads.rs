//! BT Servant conversation threads on this computer (J33, issue #1117):
//! - `INV-BTS-THREADS-STAY-HERE`
//! - `INV-BTS-THREAD-SURVIVES-A-CRASH`
//! - `INV-BTS-HISTORY-IS-OURS`
//! - `INV-BTS-THREAD-COSTS-ITS-SIZE`
//! - `INV-BTS-THREAD-HAS-ONE-OWNER`

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tc_api::ids::ProjectId;
use tc_app::StoreChoice;
use tc_app::bts_threads::{
    AddError, ClearOutcome, FinalOutcome, KeepOutcome, LoadNotice, MAX_FILE_BYTES, Outcome,
    ThreadKey, ThreadStore, TurnTicket, UnfinishedReason,
};
use tc_app::config::ProjectsFolder;
use tc_app::prefs::{DiskFiles, MemoryFiles};
use tc_bts::{Ask, BtsClient, BtsKey, BtsUserId, Place, Question, StreamEvent};
use tc_bts_fake::{FAKE_KEY, FakeBts, Reply, Step, frame};
use tc_core::{BookId, ChapterNo, FrameNo, StoryNo, VerseNo};
use tc_door43::InternetSwitch;
use tc_store::Vfs;
use tc_store::fault::FaultFs;
use tc_store::vfs::{DirEntry, FileMeta, LockHandle, ReadHandle, WriteHandle};

use super::common::{Parts, TestApp};
use super::store::{OnDisk, files_on_disk, make_project};
use crate::store_world::assert_valid_burrito_files;

fn project(n: u8) -> ProjectId {
    ProjectId::parse(&format!("{n:08x}-0000-4000-8000-000000000000")).unwrap()
}

fn book(code: &str) -> BookId {
    code.parse().unwrap()
}

fn verse(b: &str, c: u16, v: u16) -> Place {
    Place::Verse {
        book: book(b),
        chapter: ChapterNo::new(c).unwrap(),
        verse: VerseNo::new(v).unwrap(),
    }
}

fn frame_place(s: u8, f: u16) -> Place {
    Place::Frame {
        story: StoryNo::new(s).unwrap(),
        frame: FrameNo::new(f),
    }
}

fn q(text: &str) -> Question {
    Question::new(text).unwrap()
}

fn disk_store(fs: &FaultFs, root: &Path) -> ThreadStore {
    let files = Arc::new(DiskFiles::open(Arc::new(fs.clone()), root));
    ThreadStore::open(files)
}

fn temporary(name: &str) -> bool {
    name.rsplit('/').next().unwrap().starts_with(".~")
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

#[tokio::test]
async fn inv_bts_threads_stay_here_no_file_under_any_project_folder() {
    let disk = OnDisk::new();
    let project_folder = make_project(&disk.dir.path().join("app-data"), &disk.projects, "titus");
    let before = files_on_disk(&disk.projects);

    let app_data = disk.dir.path().join("app-data");
    let projects = disk.projects.clone();
    let t = TestApp::start_with(disk.dir.path(), &Parts::new(), move |config, deps| {
        config.projects = ProjectsFolder::Given(projects);
        deps.store = StoreChoice::OnDisk;
        deps.files = tc_app::FilesChoice::OnDisk;
    })
    .await;

    let pid = project(1);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let added = t
        .app
        .bts_threads()
        .add(&key, verse("TIT", 1, 3), q("CANARY_STAY_HERE_Q"))
        .await
        .unwrap();
    assert!(added.kept.is_kept());
    let finished = t
        .app
        .bts_threads()
        .finish(
            added.ticket,
            FinalOutcome::Answered("CANARY_STAY_HERE_A".into()),
        )
        .await;
    assert!(finished.kept.is_kept());
    let loaded = t.app.bts_threads().load(&key).await;
    assert_eq!(loaded.thread.len(), 1);
    t.app.quit().await;

    let after = files_on_disk(&disk.projects);
    assert_eq!(
        before, after,
        "INV-BTS-THREADS-STAY-HERE: project folder changed after conversation"
    );
    let expected_file = app_data.join("bts").join(pid.as_str()).join("TIT.json");
    assert!(
        expected_file.exists(),
        "INV-BTS-THREADS-STAY-HERE: thread file missing at {}",
        expected_file.display()
    );
    assert!(project_folder.exists());
}

#[tokio::test]
async fn inv_bts_threads_stay_here_nothing_enters_an_exchange_file() {
    let disk = OnDisk::new();
    let app_data = disk.dir.path().join("app-data");
    let folder = make_project(&app_data, &disk.projects, "titus");
    let files = Arc::new(DiskFiles::open(Arc::new(tc_store::StdFs), &app_data));
    let threads = ThreadStore::open(files);

    let key = ThreadKey::book(project(7), book("TIT"));
    let added = threads
        .add(&key, verse("TIT", 1, 1), q("CANARY_EXCHANGE_QUESTION"))
        .await
        .unwrap();
    threads
        .finish(
            added.ticket,
            FinalOutcome::Answered("CANARY_EXCHANGE_ANSWER".into()),
        )
        .await;
    threads.flush().await;

    let store = tc_store::Store::start(tc_store::StoreConfig {
        app_data,
        projects: disk.projects.clone(),
        vfs: Arc::new(tc_store::StdFs),
        platform: Arc::new(tc_store::StdPlatform),
        clock: Arc::new(tc_store::SystemClock),
        threads: 2,
        watch_debounce: Duration::from_millis(20),
    })
    .unwrap();
    store.wait_cleanup();
    let handle = store
        .open(&folder, &tc_store::OpenOptions::default())
        .unwrap();
    handle.wait_idle();
    let stick = disk.dir.path().join("stick");
    std::fs::create_dir_all(&stick).unwrap();
    let exported = tc_sync::exchange::export(&handle, &stick, "elias")
        .await
        .unwrap()
        .path;
    handle.close().unwrap();
    assert_valid_burrito_files(&files_on_disk(&folder));

    let mut zip = zip::ZipArchive::new(std::fs::File::open(&exported).unwrap()).unwrap();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().to_owned();
        assert!(
            !name.contains("bts"),
            "INV-BTS-THREADS-STAY-HERE: exchange entry {name} mentions bts"
        );
        if !entry.is_dir() {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                !text.contains("CANARY_EXCHANGE_QUESTION")
                    && !text.contains("CANARY_EXCHANGE_ANSWER"),
                "INV-BTS-THREADS-STAY-HERE: exchange entry {name} leaked thread content"
            );
        }
    }
}

#[tokio::test]
async fn inv_bts_threads_stay_here_nothing_enters_a_sync_commit() {
    let disk = OnDisk::new();
    let app_data = disk.dir.path().join("app-data");
    let folder = make_project(&app_data, &disk.projects, "titus");
    let files = Arc::new(DiskFiles::open(Arc::new(tc_store::StdFs), &app_data));
    let threads = ThreadStore::open(files);

    let key = ThreadKey::book(project(8), book("TIT"));
    let added = threads
        .add(&key, verse("TIT", 1, 2), q("CANARY_SYNC_QUESTION"))
        .await
        .unwrap();
    threads
        .finish(
            added.ticket,
            FinalOutcome::Answered("CANARY_SYNC_ANSWER".into()),
        )
        .await;
    threads.flush().await;

    let store = tc_store::Store::start(tc_store::StoreConfig {
        app_data,
        projects: disk.projects.clone(),
        vfs: Arc::new(tc_store::StdFs),
        platform: Arc::new(tc_store::StdPlatform),
        clock: Arc::new(tc_store::SystemClock),
        threads: 2,
        watch_debounce: Duration::from_millis(20),
    })
    .unwrap();
    store.wait_cleanup();
    let handle = store
        .open(&folder, &tc_store::OpenOptions::default())
        .unwrap();
    handle.wait_idle();
    handle
        .checkpoint(tc_store::CheckpointReason::BeforeSync)
        .wait()
        .unwrap();
    handle.close().unwrap();
    assert_valid_burrito_files(&files_on_disk(&folder));

    let repo = git2::Repository::open(&folder).unwrap();
    let head_tree = repo.head().unwrap().peel_to_tree().unwrap();
    head_tree
        .walk(git2::TreeWalkMode::PreOrder, |root, entry| {
            let path = format!("{root}{}", entry.name().unwrap_or(""));
            assert!(
                !path.contains("bts"),
                "INV-BTS-THREADS-STAY-HERE: git tree path {path} mentions bts"
            );
            if let Ok(obj) = entry.to_object(&repo)
                && let Some(blob) = obj.as_blob()
            {
                let text = String::from_utf8_lossy(blob.content());
                assert!(
                    !text.contains("CANARY_SYNC_QUESTION") && !text.contains("CANARY_SYNC_ANSWER"),
                    "INV-BTS-THREADS-STAY-HERE: git blob {path} leaked thread content"
                );
            }
            git2::TreeWalkResult::Ok
        })
        .unwrap();
}

#[tokio::test]
async fn inv_bts_thread_survives_a_crash() {
    let root = PathBuf::from("/app-data");
    let pid = project(1);
    let key = ThreadKey::book(pid.clone(), book("TIT"));

    // Seed an initial 1-turn thread, then count write points of `add`, `finish`, and `clear`.
    let seed_bytes = {
        let fs = FaultFs::new();
        let store = disk_store(&fs, &root);
        let a = store.add(&key, verse("TIT", 1, 1), q("Q1")).await.unwrap();
        store
            .finish(a.ticket, FinalOutcome::Answered("A1".into()))
            .await;
        fs.peek(&root.join(format!("bts/{}/TIT.json", pid.as_str())))
            .unwrap()
    };

    let add_points = {
        let fs = FaultFs::new();
        fs.put(
            &root.join(format!("bts/{}/TIT.json", pid.as_str())),
            &seed_bytes,
            None,
        );
        let store = disk_store(&fs, &root);
        let before = fs.ops();
        store.add(&key, verse("TIT", 1, 2), q("Q2")).await.unwrap();
        fs.ops() - before
    };
    assert!(
        add_points >= 4,
        "create, write, flush, rename, flush: {add_points}"
    );

    let mut seen_add = std::collections::BTreeSet::new();
    for n in 0..=add_points {
        for torn in [false, true] {
            for power_cut in [false, true] {
                let fs = FaultFs::new();
                fs.put(
                    &root.join(format!("bts/{}/TIT.json", pid.as_str())),
                    &seed_bytes,
                    None,
                );
                let store = disk_store(&fs, &root);
                fs.kill_before(n, torn);
                let _ = store.add(&key, verse("TIT", 1, 2), q("Q2")).await;
                drop(store);
                let next = fs.crash(power_cut);
                let again = disk_store(&next, &root);
                let loaded = again.load(&key).await;
                assert_eq!(
                    loaded.notice, None,
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: point {n}, torn {torn}, power_cut {power_cut}"
                );
                assert!(
                    [1usize, 2usize].contains(&loaded.thread.len()),
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: unexpected len {}",
                    loaded.thread.len()
                );
                seen_add.insert(loaded.thread.len());
                assert!(
                    files_of(&next, &root).iter().all(|f| !temporary(f)),
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: leftover temp files {:?}",
                    files_of(&next, &root)
                );
            }
        }
    }
    assert_eq!(
        seen_add.len(),
        2,
        "both old and new states happen: {seen_add:?}"
    );

    // Now test crash during `finish` over an `Asked` turn.
    let mut seen_finish = std::collections::BTreeSet::new();
    let finish_points = {
        let fs = FaultFs::new();
        let store = disk_store(&fs, &root);
        let a = store.add(&key, verse("TIT", 1, 1), q("Q1")).await.unwrap();
        let before = fs.ops();
        store
            .finish(a.ticket, FinalOutcome::Answered("A1".into()))
            .await;
        fs.ops() - before
    };
    for n in 0..=finish_points {
        for torn in [false, true] {
            for power_cut in [false, true] {
                let fs = FaultFs::new();
                let store = disk_store(&fs, &root);
                let a = store.add(&key, verse("TIT", 1, 1), q("Q1")).await.unwrap();
                fs.kill_before(n, torn);
                let _ = store
                    .finish(a.ticket, FinalOutcome::Answered("A1".into()))
                    .await;
                drop(store);
                let next = fs.crash(power_cut);
                let again = disk_store(&next, &root);
                let loaded = again.load(&key).await;
                assert_eq!(loaded.notice, None);
                assert_eq!(loaded.thread.len(), 1);
                let outcome = loaded.thread.turns()[0].outcome();
                assert!(
                    matches!(outcome, Outcome::Asked | Outcome::Answered(_)),
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: unexpected outcome {outcome:?}"
                );
                seen_finish.insert(matches!(outcome, Outcome::Answered(_)));
            }
        }
    }
    assert_eq!(seen_finish.len(), 2, "both Asked and Answered happen");

    // Crash sweep during `clear` over an existing saved thread.
    let clear_points = {
        let fs = FaultFs::new();
        fs.put(
            &root.join(format!("bts/{}/TIT.json", pid.as_str())),
            &seed_bytes,
            None,
        );
        let store = disk_store(&fs, &root);
        let before = fs.ops();
        store.clear(&key).await.unwrap();
        fs.ops() - before
    };
    assert!(
        clear_points >= 2,
        "clear has remove + sync_dir: {clear_points}"
    );
    let mut seen_clear = std::collections::BTreeSet::new();
    for n in 0..=clear_points {
        for torn in [false, true] {
            for power_cut in [false, true] {
                let fs = FaultFs::new();
                fs.put(
                    &root.join(format!("bts/{}/TIT.json", pid.as_str())),
                    &seed_bytes,
                    None,
                );
                let store = disk_store(&fs, &root);
                fs.kill_before(n, torn);
                let _ = store.clear(&key).await;
                drop(store);
                let next = fs.crash(power_cut);
                let again = disk_store(&next, &root);
                let loaded = again.load(&key).await;
                assert_eq!(
                    loaded.notice, None,
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: clear point {n}"
                );
                assert!(
                    [0usize, 1usize].contains(&loaded.thread.len()),
                    "INV-BTS-THREAD-SURVIVES-A-CRASH: unexpected len after clear {}",
                    loaded.thread.len()
                );
                seen_clear.insert(loaded.thread.len());
            }
        }
    }
    assert_eq!(
        seen_clear.len(),
        2,
        "both intact and cleared happen: {seen_clear:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn inv_bts_history_is_ours_the_body_has_the_kept_answered_pairs() {
    let fake = FakeBts::start().await.unwrap();
    let internet = InternetSwitch::new();
    internet.turn_on();
    let client = BtsClient::new(
        fake.url().parse().unwrap(),
        BtsKey::new(FAKE_KEY).unwrap(),
        BtsUserId::from_installation_secret(&[4; 32]),
        internet,
    )
    .unwrap();

    let files = Arc::new(MemoryFiles::new());
    let store = ThreadStore::open(files);
    let key = ThreadKey::book(project(2), book("TIT"));

    // Empty thread sends history: [].
    let initial = store.load(&key).await;
    fake.reply(Reply::answer("First answer."));
    let mut stream = client
        .ask(Ask {
            place: verse("TIT", 1, 1),
            question: q("Empty check?"),
            history: initial.thread.history(),
        })
        .await
        .unwrap();
    while let Some(ev) = stream.next().await {
        ev.unwrap();
    }
    let first_body: Value = serde_json::from_str(&fake.heard()[0].body).unwrap();
    assert_eq!(
        first_body["history"],
        json!([]),
        "INV-BTS-HISTORY-IS-OURS: empty thread must send []"
    );

    // Populate 12 answered pairs interleaved with Asked and all 5 UnfinishedReason variants.
    for i in 1..=12u16 {
        let a = store
            .add(&key, verse("TIT", 1, i), q(&format!("Answered Q{i}")))
            .await
            .unwrap();
        store
            .finish(a.ticket, FinalOutcome::Answered(format!("Answered A{i}")))
            .await;

        if i == 5 {
            let _asked = store
                .add(&key, verse("TIT", 1, 20), q("Still asked"))
                .await
                .unwrap();
        }
        if i >= 7 {
            let reasons = [
                UnfinishedReason::Stopped,
                UnfinishedReason::Dropped,
                UnfinishedReason::Offline,
                UnfinishedReason::Refused,
                UnfinishedReason::Failed,
            ];
            let reason = reasons[usize::from(i - 7) % reasons.len()];
            let u = store
                .add(&key, verse("TIT", 1, 30 + i), q(&format!("Unfinished {i}")))
                .await
                .unwrap();
            store
                .finish(
                    u.ticket,
                    FinalOutcome::Unfinished {
                        text: format!("Partial {i}"),
                        why: reason,
                    },
                )
                .await;
        }
    }

    let loaded = store.load(&key).await;
    assert_eq!(loaded.notice, None);

    // Stream an answer where progress differs from history_entry.assistant_response;
    // verify the kept answer uses Complete's assistant_response and request body has newest 10.
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Streamed chunk")),
        Step::Frame(frame::complete("Canonical stored answer.", true)),
    ]));
    let added = store
        .add(&key, verse("TIT", 2, 1), q("Next question?"))
        .await
        .unwrap();
    let mut stream = client
        .ask(Ask {
            place: verse("TIT", 2, 1),
            question: q("Next question?"),
            history: loaded.thread.history(),
        })
        .await
        .unwrap();
    let mut complete_text = None;
    while let Some(ev) = stream.next().await {
        if let StreamEvent::Complete(text) = ev.unwrap() {
            complete_text = Some(text);
        }
    }
    let answer = complete_text.unwrap();
    assert_eq!(answer, "Canonical stored answer.");
    store
        .finish(added.ticket, FinalOutcome::Answered(answer))
        .await;

    let body: Value = serde_json::from_str(&fake.heard()[1].body).unwrap();
    let expected: Vec<Value> = (3..=12)
        .map(|i| {
            json!({
                "user_message": format!("Titus 1:{i}\n\nAnswered Q{i}"),
                "assistant_response": format!("Answered A{i}"),
            })
        })
        .collect();
    assert_eq!(
        body["history"],
        Value::Array(expected),
        "INV-BTS-HISTORY-IS-OURS: request body must hold only the newest 10 answered pairs"
    );
}

#[tokio::test]
async fn inv_bts_thread_has_one_owner() {
    let files = Arc::new(MemoryFiles::new());
    let store = ThreadStore::open(files.clone());

    let p1 = project(1);
    let p2 = project(2);
    let p3 = project(3);
    let k_p1_tit = ThreadKey::book(p1.clone(), book("TIT"));
    let k_p1_gen = ThreadKey::book(p1.clone(), book("GEN"));
    let k_p2_tit = ThreadKey::book(p2.clone(), book("TIT"));
    let k_p3_obs = ThreadKey::stories(p3.clone());

    // Wrong scope for place is refused before touching disk.
    let err = store
        .add(&k_p1_tit, verse("GEN", 1, 1), q("Wrong book"))
        .await
        .unwrap_err();
    assert!(matches!(err, AddError::PlaceMismatch { .. }));

    // Add to each of the 4 threads independently.
    let t1 = store
        .add(&k_p1_tit, verse("TIT", 1, 1), q("P1 TIT"))
        .await
        .unwrap();
    let t2 = store
        .add(&k_p1_gen, verse("GEN", 1, 1), q("P1 GEN"))
        .await
        .unwrap();
    let t3 = store
        .add(&k_p2_tit, verse("TIT", 1, 1), q("P2 TIT"))
        .await
        .unwrap();
    let t4 = store
        .add(&k_p3_obs, frame_place(12, 3), q("P3 OBS"))
        .await
        .unwrap();

    // Even if user switches project/book mid-stream, finishing t1 records under (p1, TIT).
    store
        .finish(
            t1.ticket,
            FinalOutcome::Unfinished {
                text: "partial".into(),
                why: UnfinishedReason::Stopped,
            },
        )
        .await;
    store
        .finish(t2.ticket, FinalOutcome::Answered("A_GEN".into()))
        .await;
    store
        .finish(t3.ticket, FinalOutcome::Answered("A_P2_TIT".into()))
        .await;
    store
        .finish(t4.ticket, FinalOutcome::Answered("A_OBS".into()))
        .await;

    // Restart over the same backing files.
    let restarted = ThreadStore::open(files.clone());
    assert_eq!(
        restarted.load(&k_p1_tit).await.thread.turns()[0]
            .question()
            .as_str(),
        "P1 TIT",
        "INV-BTS-THREAD-HAS-ONE-OWNER: p1 TIT mismatch"
    );
    assert_eq!(
        restarted.load(&k_p1_gen).await.thread.turns()[0]
            .question()
            .as_str(),
        "P1 GEN",
        "INV-BTS-THREAD-HAS-ONE-OWNER: p1 GEN mismatch"
    );
    assert_eq!(
        restarted.load(&k_p2_tit).await.thread.turns()[0]
            .question()
            .as_str(),
        "P2 TIT",
        "INV-BTS-THREAD-HAS-ONE-OWNER: p2 TIT mismatch"
    );
    assert_eq!(
        restarted.load(&k_p3_obs).await.thread.turns()[0]
            .question()
            .as_str(),
        "P3 OBS",
        "INV-BTS-THREAD-HAS-ONE-OWNER: p3 OBS mismatch"
    );

    // Clearing one leaves the others untouched.
    restarted.clear(&k_p1_tit).await.unwrap();
    assert!(
        restarted.load(&k_p1_tit).await.thread.is_empty(),
        "INV-BTS-THREAD-HAS-ONE-OWNER: cleared thread not empty"
    );
    assert_eq!(
        restarted.load(&k_p1_gen).await.thread.len(),
        1,
        "INV-BTS-THREAD-HAS-ONE-OWNER: clearing TIT touched GEN"
    );
    assert_eq!(
        restarted.load(&k_p2_tit).await.thread.len(),
        1,
        "INV-BTS-THREAD-HAS-ONE-OWNER: clearing p1 touched p2"
    );
    assert_eq!(
        restarted.load(&k_p3_obs).await.thread.len(),
        1,
        "INV-BTS-THREAD-HAS-ONE-OWNER: clearing p1 touched p3"
    );
}

#[tokio::test]
async fn inv_bts_thread_costs_its_size() {
    async fn measure(project_count: u8) -> (usize, u64, u64, Vec<PathBuf>) {
        let fs = FaultFs::new();
        let root = PathBuf::from("/app-data");
        // Seed 1 or 660 threads (10 projects x 66 books) with 10 turns each.
        let target_pid = project(1);
        let target_book = book("TIT");
        let target_key = ThreadKey::book(target_pid.clone(), target_book);
        {
            let tmp = disk_store(&fs, &root);
            for i in 1..=10u16 {
                let a = tmp
                    .add(&target_key, verse("TIT", 1, i), q(&format!("Q{i}")))
                    .await
                    .unwrap();
                tmp.finish(a.ticket, FinalOutcome::Answered(format!("A{i}")))
                    .await;
            }
        }
        let template_json = String::from_utf8(
            fs.peek(&root.join(format!("bts/{}/TIT.json", target_pid.as_str())))
                .unwrap(),
        )
        .unwrap();
        if project_count > 1 {
            for p in 1..=project_count {
                let pid = project(p);
                for b in BookId::ALL {
                    let path = root.join(format!("bts/{}/{}.json", pid.as_str(), b.code()));
                    if fs.peek(&path).is_none() {
                        let book_bytes =
                            template_json.replace("\"TIT\"", &format!("\"{}\"", b.code()));
                        fs.put(&path, book_bytes.as_bytes(), None);
                    }
                }
            }
        }

        // Fresh store, measure load + add + finish on target_key.
        let store = disk_store(&fs, &root);
        let ops_before = fs.ops();
        let bytes_before = fs.bytes_read();
        let opened_before = fs.opened().len();

        let loaded = store.load(&target_key).await;
        assert_eq!(loaded.thread.len(), 10);
        let added = store
            .add(&target_key, verse("TIT", 2, 1), q("Measure"))
            .await
            .unwrap();
        store
            .finish(added.ticket, FinalOutcome::Answered("Measured".into()))
            .await;

        let opened = fs.opened()[opened_before..].to_vec();
        let ops = fs.ops() - ops_before;
        let bytes = fs.bytes_read() - bytes_before;
        (opened.len(), bytes, ops, opened)
    }

    let (opened_1, bytes_1, ops_1, paths_1) = measure(1).await;
    let (opened_660, bytes_660, ops_660, paths_660) = measure(10).await;

    assert_eq!(
        (opened_1, bytes_1, ops_1),
        (opened_660, bytes_660, ops_660),
        "INV-BTS-THREAD-COSTS-ITS-SIZE: 1 thread ({opened_1}, {bytes_1}, {ops_1}) != 660 threads ({opened_660}, {bytes_660}, {ops_660})"
    );
    for p in paths_1.iter().chain(&paths_660) {
        assert!(
            p.ends_with("TIT.json"),
            "INV-BTS-THREAD-COSTS-ITS-SIZE: touched another thread {p:?}"
        );
    }
}

#[tokio::test]
async fn app_stop_mid_answer_keeps_question_as_asked() {
    let files = Arc::new(MemoryFiles::new());
    let key = ThreadKey::book(project(4), book("TIT"));
    {
        let store = ThreadStore::open(files.clone());
        let _ticket = store
            .add(&key, verse("TIT", 1, 5), q("Interrupted?"))
            .await
            .unwrap();
        store.flush().await;
    }
    let restarted = ThreadStore::open(files);
    let loaded = restarted.load(&key).await;
    assert_eq!(loaded.thread.len(), 1);
    assert_eq!(loaded.thread.turns()[0].outcome(), &Outcome::Asked);
    assert!(loaded.thread.history().pairs().is_empty());
}

#[tokio::test]
async fn corrupt_file_is_set_aside_never_deleted_and_caller_is_told() {
    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(5);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));

    fs.put(&path, b"{broken json", None);
    let store = disk_store(&fs, &root);
    let loaded = store.load(&key).await;
    assert!(loaded.thread.is_empty());
    assert!(matches!(
        loaded.notice,
        Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable")
    ));
    assert_eq!(
        fs.peek(&root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str())))
            .as_deref(),
        Some(b"{broken json".as_slice())
    );
    assert_eq!(fs.peek(&path), None);

    // Second corruption sets aside under .unreadable.2 without overwriting .unreadable.
    fs.put(&path, br#"{"v":99,"turns":[]}"#, None);
    let loaded2 = store.load(&key).await;
    assert!(matches!(
        loaded2.notice,
        Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable.2")
    ));
    assert_eq!(
        fs.peek(&root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str())))
            .as_deref(),
        Some(b"{broken json".as_slice())
    );
    assert_eq!(
        fs.peek(&root.join(format!("bts/{}/TIT.json.unreadable.2", pid.as_str())))
            .as_deref(),
        Some(br#"{"v":99,"turns":[]}"#.as_slice())
    );

    // Wrong book inside TIT.json is also rejected and set aside.
    let gen_key = ThreadKey::book(pid.clone(), book("GEN"));
    let store_mem = ThreadStore::open(Arc::new(MemoryFiles::new()));
    let a = store_mem
        .add(&gen_key, verse("GEN", 1, 1), q("Genesis"))
        .await
        .unwrap();
    store_mem
        .finish(a.ticket, FinalOutcome::Answered("In the beginning".into()))
        .await;
    let gen_bytes = store_mem.load(&gen_key).await.thread.to_bytes();
    fs.put(&path, &gen_bytes, None);
    let loaded3 = store.load(&key).await;
    assert!(loaded3.thread.is_empty());
    assert!(matches!(
        loaded3.notice,
        Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable.3")
    ));

    // Oversized file (> MAX_FILE_BYTES) is set aside without deletion.
    let oversized = vec![b' '; MAX_FILE_BYTES + 1];
    fs.put(&path, &oversized, None);
    let loaded_big = store.load(&key).await;
    assert!(loaded_big.thread.is_empty());
    assert!(matches!(
        loaded_big.notice,
        Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable.4")
    ));
    assert_eq!(
        fs.peek(&root.join(format!("bts/{}/TIT.json.unreadable.4", pid.as_str())))
            .map(|b| b.len()),
        Some(MAX_FILE_BYTES + 1)
    );

    // Full disk while setting aside leaves original file untouched and tells caller.
    fs.put(&path, b"not json 5", None);
    fs.fail_writes(Some(io::ErrorKind::StorageFull));
    let loaded4 = store.load(&key).await;
    assert!(loaded4.thread.is_empty());
    assert!(matches!(
        loaded4.notice,
        Some(LoadNotice::UnreadableNotSaved { .. })
    ));
    assert_eq!(fs.peek(&path).as_deref(), Some(b"not json 5".as_slice()));
}

#[tokio::test]
async fn full_disk_keeps_previous_thread_and_returns_answer_as_not_kept() {
    let files = Arc::new(MemoryFiles::new());
    let store = ThreadStore::open(files.clone());
    let key = ThreadKey::book(project(6), book("TIT"));

    let a1 = store
        .add(&key, verse("TIT", 1, 1), q("Saved Q"))
        .await
        .unwrap();
    store
        .finish(a1.ticket, FinalOutcome::Answered("Saved A".into()))
        .await;

    // Full disk during finish.
    let a2 = store
        .add(&key, verse("TIT", 1, 2), q("Second Q"))
        .await
        .unwrap();
    files.fail_writes(true);
    let res = store
        .finish(a2.ticket, FinalOutcome::Answered("Full disk answer".into()))
        .await;
    assert_eq!(
        res.outcome,
        FinalOutcome::Answered("Full disk answer".into())
    );
    assert!(matches!(res.kept, KeepOutcome::NotKept(_)));

    // Full disk during add -> finish also NotKept.
    let a3 = store
        .add(&key, verse("TIT", 1, 3), q("Third Q"))
        .await
        .unwrap();
    assert!(matches!(a3.kept, KeepOutcome::NotKept(_)));
    let res3 = store
        .finish(a3.ticket, FinalOutcome::Answered("Third answer".into()))
        .await;
    assert!(matches!(res3.kept, KeepOutcome::NotKept(_)));

    // Reloading from disk still has the previous readable thread (Saved Q/A + Second Q Asked).
    files.fail_writes(false);
    let restarted = ThreadStore::open(files);
    let loaded = restarted.load(&key).await;
    assert_eq!(loaded.thread.len(), 2);
    assert_eq!(
        loaded.thread.turns()[0].outcome(),
        &Outcome::Answered("Saved A".into())
    );
    assert_eq!(loaded.thread.turns()[1].outcome(), &Outcome::Asked);
}

#[tokio::test]
async fn clear_removes_file_and_discards_in_flight_finish() {
    let files = Arc::new(MemoryFiles::new());
    let store = ThreadStore::open(files.clone());
    let key = ThreadKey::book(project(9), book("TIT"));

    let a1 = store
        .add(&key, verse("TIT", 1, 1), q("In flight"))
        .await
        .unwrap();

    // Failed clear leaves thread intact.
    files.fail_writes(true);
    assert!(store.clear(&key).await.is_err());
    assert_eq!(store.load(&key).await.thread.len(), 1);

    // Succeeding clear removes file and discards the in-flight finish.
    files.fail_writes(false);
    store.clear(&key).await.unwrap();
    assert!(store.load(&key).await.thread.is_empty());

    let finished = store
        .finish(a1.ticket, FinalOutcome::Answered("Late answer".into()))
        .await;
    assert_eq!(finished.kept, KeepOutcome::DiscardedByClear);
    assert!(store.load(&key).await.thread.is_empty());
}

#[tokio::test]
async fn concurrent_adds_on_one_thread_serialize_without_loss() {
    let files = Arc::new(MemoryFiles::new());
    let store = ThreadStore::open(files);
    let key = ThreadKey::book(project(10), book("TIT"));

    let mut handles = Vec::new();
    for i in 1..=10u16 {
        let store = store.clone();
        let key = key.clone();
        handles.push(tokio::spawn(async move {
            let added = store
                .add(&key, verse("TIT", 1, i), q(&format!("Concurrent Q{i}")))
                .await
                .unwrap();
            store
                .finish(added.ticket, FinalOutcome::Answered(format!("A{i}")))
                .await
        }));
    }
    for h in handles {
        let res = h.await.unwrap();
        assert!(res.kept.is_kept());
    }
    let loaded = store.load(&key).await;
    assert_eq!(loaded.thread.len(), 10);
}

#[derive(Debug, Clone)]
struct HeldFs {
    inner: FaultFs,
    gate: Arc<(Mutex<(bool, u32)>, Condvar)>,
}

impl HeldFs {
    fn new(inner: FaultFs) -> Self {
        Self {
            inner,
            gate: Arc::new((Mutex::new((true, 0)), Condvar::new())),
        }
    }

    fn release(&self) {
        let (lock, changed) = &*self.gate;
        lock.lock().unwrap().0 = false;
        changed.notify_all();
    }

    fn held(&self) -> u32 {
        self.gate.0.lock().unwrap().1
    }
}

impl Vfs for HeldFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read(path)
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadHandle>> {
        self.inner.open(path)
    }
    fn metadata(&self, path: &Path) -> io::Result<FileMeta> {
        self.inner.metadata(path)
    }
    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        self.inner.read_dir(path)
    }
    fn create_new(&self, path: &Path) -> io::Result<Box<dyn WriteHandle>> {
        let (lock, changed) = &*self.gate;
        let mut state = lock.lock().unwrap();
        state.1 += 1;
        changed.notify_all();
        while state.0 {
            state = changed.wait(state).unwrap();
        }
        drop(state);
        self.inner.create_new(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.rename(from, to)
    }
    fn rename_dir_noreplace(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.rename_dir_noreplace(from, to)
    }
    fn rename_file_noreplace(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.rename_file_noreplace(from, to)
    }
    fn outside_dir(&self, folder: &Path) -> io::Result<PathBuf> {
        self.inner.outside_dir(folder)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.inner.remove_file(path)
    }
    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        self.inner.remove_dir_all(path)
    }
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        self.inner.create_dir(path)
    }
    fn sync_dir(&self, path: &Path) -> io::Result<()> {
        self.inner.sync_dir(path)
    }
    fn sync_file(&self, path: &Path) -> io::Result<()> {
        self.inner.sync_file(path)
    }
    fn lock(&self, path: &Path) -> io::Result<Option<Box<dyn LockHandle>>> {
        self.inner.lock(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }
}

#[test]
fn a_held_bts_thread_write_never_stalls_the_runtime() {
    let held = HeldFs::new(FaultFs::new());
    let (done, finished) = std::sync::mpsc::channel();
    let worker = {
        let held = held.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let files = Arc::new(DiskFiles::open(
                    Arc::new(held.clone()),
                    Path::new("/app-data"),
                ));
                let store = ThreadStore::open(files);
                let key = ThreadKey::book(project(11), book("TIT"));
                let saving =
                    tokio::spawn(
                        async move { store.add(&key, verse("TIT", 1, 1), q("Held")).await },
                    );
                while held.held() == 0 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
                assert!(!saving.is_finished(), "the write is still held");
                held.release();
                assert!(saving.await.unwrap().unwrap().kept.is_kept());
            })
        })
    };
    let watchdog = std::thread::spawn(move || {
        let _ = done.send(worker.join());
    });
    match finished.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(())) => {}
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(_) => {
            held.release();
            panic!("hung: the runtime froze while a thread write was held");
        }
    }
    watchdog.join().unwrap();
}

#[tokio::test]
async fn restart_preserves_bible_and_story_places_and_all_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let app_data = dir.path().join("app-data");
    let pid_bible = project(20);
    let pid_story = project(21);
    let key_bible = ThreadKey::book(pid_bible.clone(), book("TIT"));
    let key_story = ThreadKey::stories(pid_story.clone());

    {
        let files = Arc::new(DiskFiles::open(Arc::new(tc_store::StdFs), &app_data));
        let store = ThreadStore::open(files);

        let a1 = store
            .add(&key_bible, verse("TIT", 1, 3), q("Verse Q1"))
            .await
            .unwrap();
        store
            .finish(a1.ticket, FinalOutcome::Answered("Verse A1".into()))
            .await;

        let reasons = [
            (UnfinishedReason::Stopped, "stopped partial"),
            (UnfinishedReason::Dropped, ""),
            (UnfinishedReason::Offline, "offline partial"),
            (UnfinishedReason::Refused, ""),
            (UnfinishedReason::Failed, "failed partial"),
        ];
        for (idx, (why, text)) in reasons.into_iter().enumerate() {
            let u = store
                .add(
                    &key_bible,
                    verse("TIT", 2, u16::try_from(idx + 1).unwrap()),
                    q(&format!("Unfinished {idx}")),
                )
                .await
                .unwrap();
            store
                .finish(
                    u.ticket,
                    FinalOutcome::Unfinished {
                        text: text.to_owned(),
                        why,
                    },
                )
                .await;
        }
        let _asked = store
            .add(&key_bible, verse("TIT", 3, 1), q("Asked Q"))
            .await
            .unwrap();

        let s1 = store
            .add(&key_story, frame_place(12, 3), q("Story Q1"))
            .await
            .unwrap();
        store
            .finish(s1.ticket, FinalOutcome::Answered("Story A1".into()))
            .await;
        store.flush().await;
    }

    assert!(
        app_data
            .join("bts")
            .join(pid_bible.as_str())
            .join("TIT.json")
            .exists()
    );
    assert!(
        app_data
            .join("bts")
            .join(pid_story.as_str())
            .join("obs.json")
            .exists()
    );

    let files = Arc::new(DiskFiles::open(Arc::new(tc_store::StdFs), &app_data));
    let restarted = ThreadStore::open(files);
    let bible = restarted.load(&key_bible).await;
    assert_eq!(bible.notice, None);
    assert_eq!(bible.thread.len(), 7);
    assert_eq!(bible.thread.turns()[0].place(), &verse("TIT", 1, 3));
    assert_eq!(
        bible.thread.turns()[0].outcome(),
        &Outcome::Answered("Verse A1".into())
    );
    assert_eq!(
        bible.thread.turns()[2].outcome(),
        &Outcome::Unfinished {
            text: String::new(),
            why: UnfinishedReason::Dropped,
        }
    );
    assert_eq!(bible.thread.turns()[6].outcome(), &Outcome::Asked);

    let story = restarted.load(&key_story).await;
    assert_eq!(story.notice, None);
    assert_eq!(story.thread.len(), 1);
    assert_eq!(story.thread.turns()[0].place(), &frame_place(12, 3));
    assert_eq!(
        story.thread.turns()[0].outcome(),
        &Outcome::Answered("Story A1".into())
    );
}

#[tokio::test]
async fn transient_read_failure_or_unpreserved_corrupt_file_is_never_overwritten_by_add() {
    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(22);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));

    {
        let seed_store = disk_store(&fs, &root);
        let a1 = seed_store
            .add(&key, verse("TIT", 1, 1), q("Original Q"))
            .await
            .unwrap();
        seed_store
            .finish(a1.ticket, FinalOutcome::Answered("Original A".into()))
            .await;
    }

    // Transient read failure on load must not mark the thread loaded/empty.
    fs.set_unreadable(&path, true);
    let store = disk_store(&fs, &root);
    let loaded = store.load(&key).await;
    assert!(matches!(loaded.notice, Some(LoadNotice::ReadFailed(_))));

    let blocked_add = store
        .add(&key, verse("TIT", 1, 2), q("Blocked Q"))
        .await
        .unwrap();
    assert!(matches!(blocked_add.kept, KeepOutcome::NotKept(_)));

    // Once the transient lock clears, adding reads and preserves the original thread.
    fs.set_unreadable(&path, false);
    let ok_add = store
        .add(&key, verse("TIT", 1, 2), q("Second Q"))
        .await
        .unwrap();
    assert!(ok_add.kept.is_kept());
    store
        .finish(ok_add.ticket, FinalOutcome::Answered("Second A".into()))
        .await;
    let reloaded = store.load(&key).await;
    assert_eq!(reloaded.thread.len(), 2);
    assert_eq!(reloaded.thread.turns()[0].question().as_str(), "Original Q");
    assert_eq!(reloaded.thread.turns()[1].question().as_str(), "Second Q");

    // Corrupt file that could not be copied aside must still be set aside on a later add.
    fs.put(&path, b"{corrupt", None);
    fs.fail_writes(Some(io::ErrorKind::StorageFull));
    let store2 = disk_store(&fs, &root);
    let loaded2 = store2.load(&key).await;
    assert!(matches!(
        loaded2.notice,
        Some(LoadNotice::UnreadableNotSaved { .. })
    ));
    fs.fail_writes(None);
    let recovered_add = store2
        .add(&key, verse("TIT", 1, 3), q("After set aside"))
        .await
        .unwrap();
    assert!(matches!(
        recovered_add.notice,
        Some(LoadNotice::SetAside { .. })
    ));
    assert_eq!(
        fs.peek(&root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str())))
            .as_deref(),
        Some(b"{corrupt".as_slice())
    );
}

#[tokio::test]
async fn clear_with_failed_dir_flush_reconciles_cache_and_discards_in_flight_ticket() {
    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(23);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));

    let store = disk_store(&fs, &root);
    let a1 = store
        .add(&key, verse("TIT", 1, 1), q("First Q"))
        .await
        .unwrap();
    store
        .finish(a1.ticket, FinalOutcome::Answered("First A".into()))
        .await;
    let in_flight = store
        .add(&key, verse("TIT", 1, 2), q("Second Q"))
        .await
        .unwrap();

    // Failure BEFORE removal: file and cached thread stay intact.
    fs.fail_op(0, io::ErrorKind::PermissionDenied);
    assert!(store.clear(&key).await.is_err());
    assert!(fs.peek(&path).is_some());
    assert_eq!(store.load(&key).await.thread.len(), 2);

    // Failure AFTER removal, BEFORE directory flush (op 0 = remove_file, op 1 = sync_dir):
    // file is gone, cache is reconciled, and outstanding ticket cannot resurrect it.
    fs.fail_op(1, io::ErrorKind::Other);
    let cleared = store.clear(&key).await.unwrap();
    assert!(matches!(cleared, ClearOutcome::NotDurable(_)));
    assert_eq!(fs.peek(&path), None);

    let late = store
        .finish(in_flight.ticket, FinalOutcome::Answered("Late".into()))
        .await;
    assert_eq!(late.kept, KeepOutcome::DiscardedByClear);
    assert_eq!(fs.peek(&path), None);
    assert!(store.load(&key).await.thread.is_empty());

    // An immediate `add` without calling `load` first writes only the new turn.
    let key2 = ThreadKey::book(project(24), book("GEN"));
    let path2 = root.join(format!("bts/{}/GEN.json", project(24).as_str()));
    let g1 = store
        .add(&key2, verse("GEN", 1, 1), q("Old GEN"))
        .await
        .unwrap();
    store
        .finish(g1.ticket, FinalOutcome::Answered("Old GEN A".into()))
        .await;
    fs.fail_op(1, io::ErrorKind::Other);
    assert!(matches!(
        store.clear(&key2).await.unwrap(),
        ClearOutcome::NotDurable(_)
    ));
    assert_eq!(fs.peek(&path2), None);
    let g2 = store
        .add(&key2, verse("GEN", 1, 2), q("Fresh GEN"))
        .await
        .unwrap();
    assert!(g2.kept.is_kept());
    let reloaded2 = store.load(&key2).await;
    assert_eq!(reloaded2.thread.len(), 1);
    assert_eq!(reloaded2.thread.turns()[0].question().as_str(), "Fresh GEN");
}

/// A loaded store whose thread file another program changed, reloaded while the disk is full:
/// returns the store and the ticket of an answer still in flight.
async fn loaded_store_whose_reload_could_not_set_aside(
    fs: &FaultFs,
    root: &Path,
    key: &ThreadKey,
    path: &Path,
) -> (ThreadStore, TurnTicket) {
    let store = disk_store(fs, root);
    let a1 = store
        .add(key, verse("TIT", 1, 1), q("Original Q"))
        .await
        .unwrap();
    store
        .finish(a1.ticket, FinalOutcome::Answered("Original A".into()))
        .await;
    let in_flight = store
        .add(key, verse("TIT", 1, 2), q("In-flight Q"))
        .await
        .unwrap();
    fs.put(path, b"{changed elsewhere", None);
    fs.fail_writes(Some(io::ErrorKind::StorageFull));
    let reloaded = store.load(key).await;
    assert!(
        matches!(reloaded.notice, Some(LoadNotice::UnreadableNotSaved { .. })),
        "{:?}",
        reloaded.notice
    );
    (store, in_flight.ticket)
}

#[tokio::test]
async fn failed_reload_of_a_loaded_thread_never_lets_add_or_finish_overwrite_the_unread_file() {
    let root = PathBuf::from("/app-data");
    let pid = project(23);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));
    let aside = root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str()));

    // `add` after the disk frees up sets the file aside before writing.
    let fs = FaultFs::new();
    let (store, _ticket) =
        loaded_store_whose_reload_could_not_set_aside(&fs, &root, &key, &path).await;
    let blocked = store
        .add(&key, verse("TIT", 1, 3), q("While full"))
        .await
        .unwrap();
    assert!(matches!(blocked.kept, KeepOutcome::NotKept(_)));
    assert_eq!(
        fs.peek(&path).as_deref(),
        Some(b"{changed elsewhere".as_slice())
    );
    fs.fail_writes(None);
    let next = store
        .add(&key, verse("TIT", 1, 3), q("Next Q"))
        .await
        .unwrap();
    assert!(
        matches!(next.notice, Some(LoadNotice::SetAside { .. })),
        "{:?}",
        next.notice
    );
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{changed elsewhere".as_slice())
    );

    // `finish` after the disk frees up sets the file aside too, and never writes the cached
    // thread over it.
    let fs = FaultFs::new();
    let (store, ticket) =
        loaded_store_whose_reload_could_not_set_aside(&fs, &root, &key, &path).await;
    fs.fail_writes(None);
    store
        .finish(ticket, FinalOutcome::Answered("In-flight A".into()))
        .await;
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{changed elsewhere".as_slice())
    );
}

#[tokio::test]
async fn file_another_program_replaced_is_set_aside_before_add_or_finish_writes_without_a_load() {
    let root = PathBuf::from("/app-data");
    let pid = project(25);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));
    let aside = root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str()));

    // `finish`: the file is replaced while an answer streams; no `load` in between.
    let fs = FaultFs::new();
    let store = disk_store(&fs, &root);
    let in_flight = store
        .add(&key, verse("TIT", 1, 1), q("Streaming Q"))
        .await
        .unwrap();
    assert!(in_flight.kept.is_kept());
    fs.put(&path, b"{replaced elsewhere", None);
    let finished = store
        .finish(in_flight.ticket, FinalOutcome::Answered("Late A".into()))
        .await;
    assert!(
        matches!(finished.kept, KeepOutcome::NotKept(_)),
        "{:?}",
        finished.kept
    );
    assert!(
        matches!(finished.notice, Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable")),
        "{:?}",
        finished.notice
    );
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{replaced elsewhere".as_slice())
    );
    assert_eq!(fs.peek(&path), None);

    // `add`: the file is replaced after a successful add; no `load` in between.
    let fs = FaultFs::new();
    let store = disk_store(&fs, &root);
    let first = store
        .add(&key, verse("TIT", 1, 1), q("First Q"))
        .await
        .unwrap();
    store
        .finish(first.ticket, FinalOutcome::Answered("First A".into()))
        .await;
    fs.put(&path, b"{replaced elsewhere", None);
    let next = store
        .add(&key, verse("TIT", 1, 2), q("Next Q"))
        .await
        .unwrap();
    assert!(
        matches!(next.notice, Some(LoadNotice::SetAside { .. })),
        "{:?}",
        next.notice
    );
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{replaced elsewhere".as_slice())
    );
    let reloaded = store.load(&key).await;
    assert_eq!(reloaded.thread.len(), 1);
    assert_eq!(reloaded.thread.turns()[0].question().as_str(), "Next Q");
}

#[tokio::test]
async fn finishing_older_turn_that_trim_would_drop_returns_not_kept_and_leaves_thread_unchanged() {
    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(26);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let store = disk_store(&fs, &root);

    // Older `Asked` turn at index 0.
    let old_turn = store
        .add(&key, verse("TIT", 1, 1), q("Old asked Q"))
        .await
        .unwrap();
    assert!(old_turn.kept.is_kept());

    // Fill the thread to ~1.98 MiB (11 * 180 KiB) so it fits under MAX_FILE_BYTES with index 0 intact.
    for i in 1..=11u16 {
        let added = store
            .add(&key, verse("TIT", 1, i + 1), q(&format!("Pad Q{i}")))
            .await
            .unwrap();
        assert!(added.kept.is_kept());
        let fin = store
            .finish(added.ticket, FinalOutcome::Answered("A".repeat(180 * 1024)))
            .await;
        assert!(fin.kept.is_kept());
    }
    let before = store.load(&key).await;
    assert_eq!(before.thread.len(), 12);
    assert_eq!(before.thread.turns()[0].question().as_str(), "Old asked Q");
    assert_eq!(before.thread.turns()[0].outcome(), &Outcome::Asked);

    // Finishing the oldest turn with 150 KiB crosses MAX_FILE_BYTES; trim would drop index 0.
    let answer = "B".repeat(150 * 1024);
    let finished = store
        .finish(old_turn.ticket, FinalOutcome::Answered(answer.clone()))
        .await;
    assert_eq!(finished.outcome, FinalOutcome::Answered(answer));
    assert!(
        matches!(finished.kept, KeepOutcome::NotKept(_)),
        "expected NotKept when trim drops the finished turn, got {:?}",
        finished.kept
    );

    // Thread on disk and in cache stays unchanged.
    let after = store.load(&key).await;
    assert_eq!(after.thread.len(), 12);
    assert_eq!(after.thread.turns()[0].question().as_str(), "Old asked Q");
    assert_eq!(after.thread.turns()[0].outcome(), &Outcome::Asked);
}

#[tokio::test]
async fn not_persisted_finish_reports_set_aside_when_corrupt_file_recovers() {
    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(27);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));
    let aside = root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str()));

    fs.put(&path, b"{corrupt before add", None);
    fs.fail_writes(Some(io::ErrorKind::StorageFull));
    let store = disk_store(&fs, &root);
    let added = store
        .add(&key, verse("TIT", 1, 1), q("Q during full disk"))
        .await
        .unwrap();
    assert!(matches!(added.kept, KeepOutcome::NotKept(_)));
    assert!(matches!(
        added.notice,
        Some(LoadNotice::UnreadableNotSaved { .. })
    ));

    // Disk space returns before `finish`; `finish` sets aside the corrupt file and reports it.
    fs.fail_writes(None);
    let finished = store
        .finish(added.ticket, FinalOutcome::Answered("Recovered A".into()))
        .await;
    assert!(finished.kept.is_kept());
    assert!(
        matches!(finished.notice, Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable")),
        "{:?}",
        finished.notice
    );
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{corrupt before add".as_slice())
    );
    let reloaded = store.load(&key).await;
    assert_eq!(reloaded.notice, None);
    assert_eq!(reloaded.thread.len(), 1);
    assert_eq!(
        reloaded.thread.turns()[0].outcome(),
        &Outcome::Answered("Recovered A".into())
    );
}

#[tokio::test]
async fn held_corrupt_file_that_cannot_be_removed_does_not_create_duplicate_unreadable_copies() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tc_app::prefs::{AppDataError, AppDataFiles, AppDataPath, Removed, Written};

    struct FailRemoveFiles {
        inner: Arc<DiskFiles>,
        fail_remove: AtomicBool,
    }
    impl AppDataFiles for FailRemoveFiles {
        fn read(&self, path: &AppDataPath) -> Result<Option<Vec<u8>>, AppDataError> {
            self.inner.read(path)
        }
        fn write(&self, path: &AppDataPath, bytes: &[u8]) -> Result<Written, AppDataError> {
            self.inner.write(path, bytes)
        }
        fn remove(&self, path: &AppDataPath) -> Result<Removed, AppDataError> {
            if self.fail_remove.load(Ordering::SeqCst) {
                return Err(AppDataError("held by another program".to_owned()));
            }
            self.inner.remove(path)
        }
        fn blocks(&self) -> bool {
            self.inner.blocks()
        }
    }

    let fs = FaultFs::new();
    let root = PathBuf::from("/app-data");
    let pid = project(28);
    let key = ThreadKey::book(pid.clone(), book("TIT"));
    let path = root.join(format!("bts/{}/TIT.json", pid.as_str()));
    let aside = root.join(format!("bts/{}/TIT.json.unreadable", pid.as_str()));
    let aside2 = root.join(format!("bts/{}/TIT.json.unreadable.2", pid.as_str()));

    fs.put(&path, b"{held corrupt", None);
    let files = Arc::new(FailRemoveFiles {
        inner: Arc::new(DiskFiles::open(Arc::new(fs.clone()), &root)),
        fail_remove: AtomicBool::new(true),
    });
    let store = ThreadStore::open(files.clone());

    let first = store.load(&key).await;
    assert!(matches!(
        first.notice,
        Some(LoadNotice::UnreadableNotSaved { .. })
    ));
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{held corrupt".as_slice())
    );
    assert_eq!(fs.peek(&path).as_deref(), Some(b"{held corrupt".as_slice()));
    assert_eq!(fs.peek(&aside2), None);

    // Second load while remove still fails reuses `.unreadable` and creates no `.unreadable.2`.
    let second = store.load(&key).await;
    assert!(matches!(
        second.notice,
        Some(LoadNotice::UnreadableNotSaved { .. })
    ));
    assert_eq!(fs.peek(&aside2), None);

    // Once removal succeeds, it reports `SetAside` for `.unreadable` and removes the original.
    files.fail_remove.store(false, Ordering::SeqCst);
    let third = store.load(&key).await;
    assert!(
        matches!(third.notice, Some(LoadNotice::SetAside { ref path }) if path.ends_with(".unreadable")),
        "{:?}",
        third.notice
    );
    assert_eq!(fs.peek(&path), None);
    assert_eq!(fs.peek(&aside2), None);
    assert_eq!(
        fs.peek(&aside).as_deref(),
        Some(b"{held corrupt".as_slice())
    );
}
