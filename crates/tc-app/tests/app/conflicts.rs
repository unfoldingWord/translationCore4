//! The conflict review (unit B11) through `App::request`, on the parity `shared` scenario
//! written to the store: two teammates' versions of Titus 1:1 arrive by a scripted sync, the
//! Text tab lists them as tC4's review does (#679), labelled as the sync's toast labels them
//! (#680), Keep this version writes one resolution (J18's end state), a second send of one
//! request gets the first reply (A-27), and the verse's History lists every version (#78).
//! Then C7a's choices: a passage's side keeps every record of the group, Restore from History
//! writes over the heads History showed, and a bulk keep leaves out what one person's
//! computers cannot decide alone.

use tc_api::conflicts::{
    BulkConflict, ConflictEntry, ConflictKind, History, HistoryVersion, KeepChoice, List, MadeBy,
    Resolve, ResolveBulk, ReviewEntries, ReviewPlace, ReviewTab, ReviewView, Version, VersionCause,
    VersionValue,
};
use tc_api::editor::{Chapters, ChaptersView, SaveVerse};
use tc_api::event::Event;
use tc_api::home::Card;
use tc_api::ids::{ChangeRef, ConflictRef, Scope};
use tc_api::session::Close;
use tc_api::shown::{Known, PersonLabel, Who};
use tc_api::test::{ScriptedSync, TeammatesEdit, TeammatesJoin, TeammatesKind};
use tc_api::write::Stored;
use tc_app::App;
use tc_app::events::Next;
use tc_app::wire::scope::record_ref;
use tc_app::wire::token::shown;
use tc_core::BookId;

use super::common::{folder, open_progress, post, rid, tit};
use super::sync::{TWO_TEAMMATES, internet_on, script, shared, sign_in, synced, teammate};
use super::understand::opened;
use crate::store_world::START_MS;

const ONE: &str = "Pablo, versión del compañero 1.";
const TWO: &str = "Pablo, versión del compañero 2.";

/// The shared project after two teammates changed Titus 1:1 from one version, open at Titus,
/// with this computer's clock at the store's.
pub(super) async fn two_versions() -> (super::sync::World, Scope) {
    synced_with(TWO_TEAMMATES()).await
}

/// The shared project after a sync that `outcome` scripts, open at Titus.
async fn synced_with(outcome: ScriptedSync) -> (super::sync::World, Scope) {
    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    script(app, 1, outcome).await;
    let synced = synced(app, 2).await;
    assert_eq!(synced.from, vec![teammate(1), teammate(2)]);
    let at = opened(app).await.session.at;
    (w, at)
}

async fn tab(app: &App, at: &Scope, tab: ReviewTab) -> ReviewView {
    post(
        app,
        &List {
            at: at.clone(),
            tab,
        },
    )
    .await
    .unwrap()
}

fn texts(versions: &[Version]) -> Vec<(PersonLabel, String, bool)> {
    versions
        .iter()
        .map(|v| {
            let MadeBy::Person(by) = &v.by else {
                panic!("{v:?}")
            };
            let VersionValue::Text(text) = &v.value else {
                panic!("{v:?}")
            };
            (by.clone(), text.clone(), v.shown)
        })
        .collect()
}

fn counts(view: &ReviewView) -> Vec<(ReviewTab, u32)> {
    view.tabs.iter().map(|t| (t.tab, t.count)).collect()
}

/// tC4's review of `sync-ok-teammates` (#679, #680): one verse, its versions newest first, each
/// with the label the toast gave its teammate and its date, the newest the one the grid shows;
/// every other tab is empty, so the review is tC4's one tab.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_text_tab_lists_each_version_with_its_teammate_and_date_newest_first() {
    let (w, at) = two_versions().await;
    let view = tab(&w.t.app, &at, ReviewTab::Text).await;
    assert_eq!(
        counts(&view),
        vec![
            (ReviewTab::Text, 1),
            (ReviewTab::Alignments, 0),
            (ReviewTab::Checks, 0),
            (ReviewTab::Settings, 0),
            (ReviewTab::Detached, 0),
            (ReviewTab::Notices, 0),
        ]
    );
    let ReviewEntries::Conflicts(entries) = view.entries else {
        panic!("{:?}", view.entries)
    };
    let [entry] = entries.as_slice() else {
        panic!("{entries:?}")
    };
    assert_eq!(entry.kind, ConflictKind::VerseText);
    assert_eq!(
        entry.place,
        ReviewPlace::Verse {
            book: BookId::Titus,
            chapter: 1,
            verse: 1
        }
    );
    assert_eq!(
        texts(&entry.versions),
        vec![
            (teammate(2), TWO.to_owned(), true),
            (teammate(1), ONE.to_owned(), false),
        ]
    );
    assert!(entry.versions[0].at > entry.versions[1].at);
    assert!(entry.versions.iter().all(|v| !v.clock_ahead));
    assert_eq!(entry.review.len(), 1, "one review token for the verse");
    assert!(!entry.incomplete_history);
    // The other tabs list nothing.
    for other in [
        ReviewTab::Alignments,
        ReviewTab::Checks,
        ReviewTab::Settings,
    ] {
        let view = tab(&w.t.app, &at, other).await;
        assert_eq!(
            view.entries,
            ReviewEntries::Conflicts(Vec::new()),
            "{other:?}"
        );
    }
    let detached = tab(&w.t.app, &at, ReviewTab::Detached).await;
    assert_eq!(detached.entries, ReviewEntries::Detached(Vec::new()));
    let notices = tab(&w.t.app, &at, ReviewTab::Notices).await;
    assert_eq!(notices.entries, ReviewEntries::Notices(Vec::new()));
}

/// STORAGE §8.5: a version dated more than a day after this computer's clock says that the
/// clock it was made under may be wrong; one dated before it does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_version_dated_after_this_computers_clock_says_the_clock_may_be_wrong() {
    let (w, at) = two_versions().await;
    let teammates = || async {
        let view = tab(&w.t.app, &at, ReviewTab::Text).await;
        let ReviewEntries::Conflicts(entries) = view.entries else {
            panic!()
        };
        entries[0]
            .versions
            .iter()
            .map(|v| v.clock_ahead)
            .collect::<Vec<_>>()
    };
    assert_eq!(teammates().await, vec![false, false]);
    // A month before the teammates' versions.
    w.t.clock.set(START_MS - 45 * 24 * 60 * 60 * 1000);
    assert_eq!(teammates().await, vec![true, true]);
}

/// J18 (#679): Keep this version writes one resolution over every version the review showed.
/// The review then lists nothing, the grid shows the kept text with no marker, Home counts no
/// conflict, and a second send of the same Keep gets the first reply and writes nothing more
/// (A-27).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keep_this_version_resolves_with_review_tokens_and_a_second_send_gets_the_first_reply() {
    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let view = tab(app, &at, ReviewTab::Text).await;
    let ReviewEntries::Conflicts(entries) = view.entries else {
        panic!()
    };
    let entry = &entries[0];
    let keep = Resolve {
        at: at.clone(),
        request: rid(60),
        conflict: entry.conflict.clone(),
        review: entry.review.clone(),
        choice: KeepChoice::Candidate {
            change: entry.versions[1].change.clone(),
        },
    };
    let first = post(app, &keep).await.unwrap();
    assert_eq!(first.stored, Stored::Written);
    let again = post(app, &keep).await.unwrap();
    assert_eq!(again, first, "a second send gets the first reply");

    let after = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after.entries, ReviewEntries::Conflicts(Vec::new()));
    assert_eq!(after.tabs[0].count, 0);
    let text = post(
        app,
        &Chapters {
            at: at.clone(),
            book: BookId::Titus,
        },
    )
    .await
    .unwrap();
    assert_eq!(text.conflicts, 0);
    let verse = text.chapters[0]
        .verses
        .iter()
        .find(|v| v.key.as_str() == "1")
        .unwrap();
    assert_eq!(verse.text, ONE);
    assert_eq!(verse.words.marker, None);

    let history = history(app, &at, &entry.record).await;
    let kept: Vec<&HistoryVersion> = history
        .iter()
        .filter(|v| v.cause == VersionCause::Kept)
        .collect();
    assert_eq!(kept.len(), 1, "one resolution, however often Keep was sent");

    // Home reads a card at its visit and again only when told (`HomeCard`), as the UI does:
    // the read at the visit may come before the leave's checkpoint writes the conflicts file.
    let card = |app: &App| {
        let app = app.clone();
        async move {
            post(
                &app,
                &Card {
                    project: folder("sample_burrito"),
                },
            )
            .await
            .unwrap()
        }
    };
    let mut events = app.events().subscribe(app.events().head());
    post(
        app,
        &Close {
            at,
            request: rid(61),
        },
    )
    .await
    .unwrap();
    let mut read = card(app).await;
    let told = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        while read.conflicts != Known::Known(0) {
            loop {
                match events.next().await {
                    Next::Frame(frame)
                        if frame.event
                            == (Event::HomeCard {
                                project: folder("sample_burrito"),
                            }) =>
                    {
                        break;
                    }
                    Next::Frame(_) => {}
                    other => panic!("{other:?}"),
                }
            }
            read = card(app).await;
        }
    })
    .await;
    assert!(
        told.is_ok(),
        "hung: Home is told to read the card again and counts no conflict once the verse is kept: {:?}",
        read.conflicts
    );
}

async fn history(app: &App, at: &Scope, record: &tc_api::ids::RecordRef) -> Vec<HistoryVersion> {
    let view = post(
        app,
        &History {
            at: at.clone(),
            record: record.clone(),
        },
    )
    .await
    .unwrap();
    view.versions
}

/// #78: a verse's History lists every version, newest first, each with who made it, when
/// and how: the kept version, the two teammates' and the version they both started from.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verse_history_lists_every_version_with_person_and_time() {
    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let view = tab(app, &at, ReviewTab::Text).await;
    let ReviewEntries::Conflicts(entries) = view.entries else {
        panic!()
    };
    let entry = &entries[0];
    let before = history(app, &at, &entry.record).await;
    assert!(before.len() >= 3, "{before:?}");
    let newest: Vec<(MadeBy, VersionCause)> = before
        .iter()
        .take(2)
        .map(|v| (v.version.by.clone(), v.cause))
        .collect();
    let person = |n| MadeBy::Person(teammate(n));
    assert_eq!(
        newest,
        vec![
            (person(2), VersionCause::Edited),
            (person(1), VersionCause::Edited)
        ]
    );
    assert!(
        before
            .windows(2)
            .all(|w| w[0].version.at >= w[1].version.at)
    );
    assert_eq!(
        before.iter().filter(|v| v.version.shown).count(),
        1,
        "the version the grid shows"
    );
    let keep = Resolve {
        at: at.clone(),
        request: rid(62),
        conflict: entry.conflict.clone(),
        review: entry.review.clone(),
        choice: KeepChoice::Candidate {
            change: entry.versions[0].change.clone(),
        },
    };
    post(app, &keep).await.unwrap();
    let after = history(app, &at, &entry.record).await;
    assert_eq!(after.len(), before.len() + 1);
    let top = &after[0];
    assert_eq!(top.cause, VersionCause::Kept);
    assert_eq!(
        top.version.by,
        MadeBy::Person(PersonLabel {
            who: Who::Mine,
            computer: None
        })
    );
    assert_eq!(top.version.value, VersionValue::Text(TWO.to_owned()));
    assert!(top.version.shown);
    let changes: Vec<&ChangeRef> = after.iter().map(|v| &v.version.change).collect();
    let mut unique = changes.clone();
    unique.dedup();
    assert_eq!(unique.len(), changes.len(), "each version once");
}

/// A verse saved on this computer before a sync stands as a version of its own beside the two
/// teammates' (S4's `conflict-review-mine`): the scripted teammates edit Door43's copy, which
/// does not hold the save yet, as tC4's environment's teammates edit what they pulled.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verse_saved_here_before_the_sync_is_a_version_of_its_own() {
    const MINE: &str = "Pablo, mi versión del versículo.";
    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    let at = app
        .sessions()
        .open_screen(&folder("sample_burrito"), open_progress())
        .await
        .unwrap()
        .at;
    let minted = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .mint(&tit(1, 1), None)
        .unwrap();
    let ack = post(
        app,
        &SaveVerse {
            at: at.clone(),
            request: rid(70),
            shown: shown(&minted).unwrap(),
            words: MINE.to_owned(),
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    post(
        app,
        &Close {
            at,
            request: rid(71),
        },
    )
    .await
    .unwrap();
    internet_on(app).await;
    sign_in(app).await;
    script(app, 1, TWO_TEAMMATES()).await;
    synced(app, 2).await;
    let at = opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    assert_eq!(entries.len(), 1);
    let versions = texts(&entries[0].versions);
    let mine: Vec<&str> = versions
        .iter()
        .filter(|(by, _, _)| by.who == Who::Mine)
        .map(|(_, text, _)| text.as_str())
        .collect();
    assert_eq!(versions.len(), 3, "{versions:?}");
    assert_eq!(mine, vec![MINE]);
}

/// Two teammates' versions of Titus 1:1 that differ only in a footnote look different in the
/// review and in History, each with its whole content as Translate's editor holds it, as
/// tC4's review shows `version.text.trim()`: otherwise Keep replaces the other footnote unseen.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn versions_that_differ_only_in_a_footnote_look_different() {
    const FIRST: &str = "Pablo, siervo. \\f + \\ft nota del compañero\\f*";
    const SECOND: &str = "Pablo, siervo. \\f + \\ft otra nota\\f*";
    let (w, at) = synced_with(ScriptedSync::Synced {
        teammates: Some(TeammatesEdit {
            book: BookId::Titus,
            chapter: 1,
            verse: 1,
            texts: vec![FIRST.into(), SECOND.into()],
        }),
        joined: None,
        kinds: Vec::new(),
        restored: 0,
        format_restored: false,
    })
    .await;
    let app = &w.t.app;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let shown: Vec<String> = texts(&entries[0].versions)
        .into_iter()
        .map(|(_, text, _)| text)
        .collect();
    assert_eq!(shown, vec![SECOND.to_owned(), FIRST.to_owned()]);
    let history: Vec<VersionValue> = history(app, &at, &entries[0].record)
        .await
        .into_iter()
        .take(2)
        .map(|v| v.version.value)
        .collect();
    assert_eq!(
        history,
        vec![
            VersionValue::Text(SECOND.to_owned()),
            VersionValue::Text(FIRST.to_owned())
        ]
    );
}

/// One change of `device`, numbered `seq` in its sequence, in a batch of its own.
fn change_of(
    device: tc_journal::DeviceId,
    seq: u64,
    record: tc_journal::Record,
    parents: Vec<tc_journal::ChangeId>,
) -> tc_journal::Change {
    let mut batch = [0u8; 16];
    batch[..15].copy_from_slice(device.as_bytes().get(..15).unwrap());
    batch[15] = u8::try_from(seq).unwrap();
    tc_journal::Change::new(tc_journal::ChangeBody {
        v: 0,
        record,
        parents,
        device,
        seq: tc_journal::DeviceSeq(seq),
        at: tc_journal::WallTime(START_MS + i64::try_from(seq).unwrap() * 60_000),
        batch: tc_journal::BatchRef::new(tc_journal::BatchId::from_bytes(batch), 1).unwrap(),
        cause: tc_journal::Cause::Edit,
    })
    .unwrap()
}

/// `device` signed in to Door43 as `username`.
fn signed_in(device: tc_journal::DeviceId, seq: u64, username: &str) -> tc_journal::Change {
    let value = tc_journal::record::DeviceProfileValue {
        display_name: None,
        door43_username: Some(tc_journal::record::Door43Username::parse(username).unwrap()),
        legacy: None,
    };
    change_of(
        device,
        seq,
        tc_journal::Record::DeviceProfile { device, value },
        Vec::new(),
    )
}

/// STORAGE §8.5: versions from two computers that carry one person's label are told apart by
/// computer, in the review and in History. This computer and another signed in as the same
/// Door43 user ("ana", one person's two computers) are "Mine" on this computer and "ana" on
/// the other, never both "Mine", so only this computer's version is drawn as Mine; two
/// computers of one team account ("equipo") are numbered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn versions_of_two_computers_under_one_username_are_told_apart_by_computer() {
    use tc_api::shown::Computer;
    use tc_app::backend::memory::{MEMORY_DEVICE, MemoryBackend, teammates};
    use tc_journal::record::VerseValue;

    let state = super::scenario::scenario("sample");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let backend = std::sync::Arc::new(backend);
    let dir = tempfile::tempdir().unwrap();
    tc_app::backend::scenario::install_resources_into(
        &dir.path().join("app-data"),
        &state.resources().unwrap(),
    )
    .unwrap();
    let store = backend.clone();
    let t =
        super::common::TestApp::start_with(dir.path(), &super::common::Parts::new(), |_, deps| {
            deps.store = tc_app::StoreChoice::Given(store);
        })
        .await;
    let app = &t.app;
    let project = folder("sample_burrito");
    let me = tc_journal::DeviceId::local(MEMORY_DEVICE);
    let fold = backend.fold(&project).unwrap();
    let mut changes = backend
        .teammates_edit_verse(
            &project,
            &tit(1, 1),
            &["Pablo, uno.", "Pablo, dos.", "Pablo, tres."],
        )
        .unwrap();
    let mut mine = fold.projected(&tit(1, 1)).unwrap();
    let tc_journal::Record::Verse {
        value: VerseValue::Text { words, .. },
        ..
    } = &mut mine
    else {
        panic!("{mine:?}")
    };
    *words = "Pablo, en esta computadora.".to_owned();
    changes.push(change_of(me, 20, mine, fold.heads(&tit(1, 1))));
    changes.extend([
        signed_in(me, 21, "ana"),
        signed_in(teammates::device(1), 2, "ana"),
        signed_in(teammates::device(2), 2, "equipo"),
        signed_in(teammates::device(3), 2, "equipo"),
    ]);
    backend.teammate_edits(&project, changes).unwrap();
    assert_eq!(
        backend.fold(&project).unwrap().anomalies().count(),
        0,
        "no notice beside the conflict"
    );

    let at = super::understand::opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let [entry] = entries.as_slice() else {
        panic!("{entries:?}")
    };
    let label = |who: Who, computer: Computer| PersonLabel {
        who,
        computer: Some(computer),
    };
    let ana = || Who::Username("ana".into());
    let equipo = || Who::Username("equipo".into());
    let expected = vec![
        (
            label(Who::Mine, Computer::This),
            "Pablo, en esta computadora.",
        ),
        (label(equipo(), Computer::Other(2)), "Pablo, tres."),
        (label(equipo(), Computer::Other(1)), "Pablo, dos."),
        (label(ana(), Computer::Other(1)), "Pablo, uno."),
    ];
    let listed: Vec<(PersonLabel, &str)> = entry
        .versions
        .iter()
        .map(|v| {
            let (MadeBy::Person(by), VersionValue::Text(text)) = (&v.by, &v.value) else {
                panic!("{v:?}")
            };
            (by.clone(), text.as_str())
        })
        .collect();
    assert_eq!(listed, expected);

    let history = history(app, &at, &entry.record).await;
    let newest: Vec<(MadeBy, VersionValue)> = history
        .iter()
        .take(4)
        .map(|v| (v.version.by.clone(), v.version.value.clone()))
        .collect();
    assert_eq!(
        newest,
        expected
            .into_iter()
            .map(|(by, text)| (MadeBy::Person(by), VersionValue::Text(text.to_owned())))
            .collect::<Vec<_>>()
    );
}

async fn chapters(app: &App, at: &Scope) -> ChaptersView {
    post(
        app,
        &Chapters {
            at: at.clone(),
            book: BookId::Titus,
        },
    )
    .await
    .unwrap()
}

/// The grid's text of verse `key` of Titus 1 ("4", or "4-5" for a span), or `None` when no
/// row has that key.
fn titus_1(view: &ChaptersView, key: &str) -> Option<String> {
    view.chapters[0]
        .verses
        .iter()
        .find(|v| v.key.as_str() == key)
        .map(|v| v.text.clone())
}

/// The one version of text `who` made in `entry`.
fn version_of(entry: &ConflictEntry, who: &Who) -> Version {
    let mut found = entry.versions.iter().filter(|v| {
        matches!(&v.by, MadeBy::Person(p) if &p.who == who)
            && matches!(v.value, VersionValue::Text(_))
    });
    let version = found
        .next()
        .unwrap_or_else(|| panic!("{who:?} in {entry:?}"));
    assert!(found.next().is_none(), "{who:?} has one text version");
    version.clone()
}

fn text_of(version: &Version) -> String {
    let VersionValue::Text(text) = &version.value else {
        panic!("{version:?}")
    };
    text.clone()
}

/// This computer saves `words` into `key` of the shared project and closes it, so a scripted
/// sync can bring teammates' changes made on Door43's copy, which does not hold the save.
async fn saved_here_then_closed(app: &App, key: &tc_journal::RecordKey, words: &str, n: u8) {
    let at = app
        .sessions()
        .open_screen(&folder("sample_burrito"), open_progress())
        .await
        .unwrap()
        .at;
    let minted = app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .mint(key, None)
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
    post(
        app,
        &Close {
            at,
            request: rid(n + 1),
        },
    )
    .await
    .unwrap();
    app.sessions().settled(&folder("sample_burrito")).await;
}

const MINE_FIVE: &str = "Por esta causa te dejé en Creta: mi versión del versículo cinco.";

/// The shared project after this computer changed Titus 1:5 and a sync brought Teammate 1's
/// join of 1:4-5, made on Door43's copy before the change: one passage conflict over both
/// verses (STORAGE §8.1), open at Titus.
async fn joined_while_i_changed_five() -> (super::sync::World, Scope, ConflictEntry) {
    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    saved_here_then_closed(app, &tit(1, 5), MINE_FIVE, 80).await;
    internet_on(app).await;
    sign_in(app).await;
    script(
        app,
        1,
        ScriptedSync::Synced {
            teammates: None,
            joined: Some(TeammatesJoin {
                book: BookId::Titus,
                chapter: 1,
                first: 4,
                last: 5,
            }),
            kinds: Vec::new(),
            restored: 0,
            format_restored: false,
        },
    )
    .await;
    let synced = synced(app, 2).await;
    assert_eq!(synced.from, vec![teammate(1)]);
    assert_eq!(
        synced.received, 1,
        "the join is one save: two changes in one batch"
    );
    let at = opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let [entry] = entries.as_slice() else {
        panic!("{entries:?}")
    };
    assert_eq!(entry.kind, ConflictKind::Passage);
    assert_eq!(
        entry.place,
        ReviewPlace::Verse {
            book: BookId::Titus,
            chapter: 1,
            verse: 4,
        }
    );
    assert_eq!(entry.review.len(), 2, "one token per record of the passage");
    (w, at, entry.clone())
}

/// INV-A-CHOICE-NEVER-OVERWRITES-AN-UNSEEN-VERSION: *Keep Teammate 1's passage* writes every
/// record of the group in one batch over the tokens of both verses (STORAGE §8.3): 4-5 is one
/// span with the joined words, verse 5 is covered, and my verse stays in History; a second
/// send of the request gets the first reply.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keep_passage_resolves_every_record_of_the_group() {
    let (w, at, entry) = joined_while_i_changed_five().await;
    let app = &w.t.app;
    let joined = version_of(&entry, &Who::Teammate(1));
    let joined_text = text_of(&joined);
    assert!(
        entry
            .versions
            .iter()
            .any(|v| v.value == VersionValue::Joined { by: 4 }),
        "the join's side lists verse 5 as covered too: {:?}",
        entry.versions
    );
    assert!(
        joined_text.starts_with("a Tito, verdadero hijo") && joined_text.contains("Por esta causa"),
        "{joined_text}"
    );
    assert_eq!(text_of(&version_of(&entry, &Who::Mine)), MINE_FIVE);
    let keep = Resolve {
        at: at.clone(),
        request: rid(82),
        conflict: entry.conflict.clone(),
        review: entry.review.clone(),
        choice: KeepChoice::Passage {
            picks: vec![joined.change.clone()],
        },
    };
    let first = post(app, &keep).await.unwrap();
    assert_eq!(first.stored, Stored::Written);
    let again = post(app, &keep).await.unwrap();
    assert_eq!(again, first, "a second send gets the first reply");

    let after = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after.entries, ReviewEntries::Conflicts(Vec::new()));
    let view = chapters(app, &at).await;
    assert_eq!(view.conflicts, 0);
    assert_eq!(titus_1(&view, "4-5").as_deref(), Some(joined_text.as_str()));
    assert_eq!(titus_1(&view, "5"), None, "verse 5 is inside the span");
    let five = history(app, &at, &record_ref(&tit(1, 5)).unwrap()).await;
    assert_eq!(
        (five[0].cause, five[0].version.value.clone()),
        (VersionCause::Kept, VersionValue::Joined { by: 4 })
    );
    assert!(
        five.iter()
            .any(|v| v.version.value == VersionValue::Text(MINE_FIVE.into())),
        "my verse stays in History: {five:?}"
    );
}

/// *Keep my passage*: the join is rewound (STORAGE §7.3) and my verse 5 kept, each verse written
/// over its own token, so 4 and 5 stand apart with 4's words from before the join.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keep_my_passage_rewinds_the_join_and_keeps_my_verse() {
    let (w, at, entry) = joined_while_i_changed_five().await;
    let app = &w.t.app;
    let before = chapters(app, &at).await;
    let four_before = titus_1(&before, "4").expect("the review shows 4 apart while open");
    let mine = version_of(&entry, &Who::Mine);
    let ack = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(83),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Passage {
                picks: vec![mine.change.clone()],
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    let after = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after.entries, ReviewEntries::Conflicts(Vec::new()));
    let view = chapters(app, &at).await;
    assert_eq!(titus_1(&view, "4").as_deref(), Some(four_before.as_str()));
    assert_eq!(titus_1(&view, "5").as_deref(), Some(MINE_FIVE));
    assert_eq!(titus_1(&view, "4-5"), None);
}

/// #78 and INV-A-CHOICE-NEVER-OVERWRITES-AN-UNSEEN-VERSION: *Restore this version* on a record
/// in conflict keeps that old version over every version of the record, in one resolution over
/// the entry's tokens: the conflict is settled on the restored text, every other version stays
/// in History, and a second send of the request gets the first reply. (A restore over the shown
/// head only would let the fold settle the conflict on the other side's text by its merge rule.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restore_writes_over_every_shown_head() {
    const EARLIER: &str = "Pablo, mi primera versión.";
    const LATER: &str = "Pablo, mi segunda versión.";
    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    saved_here_then_closed(app, &tit(1, 1), EARLIER, 90).await;
    saved_here_then_closed(app, &tit(1, 1), LATER, 92).await;
    internet_on(app).await;
    sign_in(app).await;
    script(app, 1, TWO_TEAMMATES()).await;
    synced(app, 2).await;
    let at = opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry = &entries[0];
    assert_eq!(entry.versions.len(), 3);
    let before = history(app, &at, &entry.record).await;
    let earlier = before
        .iter()
        .find(|v| text_of(&v.version) == EARLIER)
        .unwrap()
        .version
        .clone();
    assert!(!earlier.shown);
    let restore = Resolve {
        at: at.clone(),
        request: rid(94),
        conflict: entry.conflict.clone(),
        review: entry.review.clone(),
        choice: KeepChoice::Restore {
            from: earlier.change.clone(),
        },
    };
    let first = post(app, &restore).await.unwrap();
    assert_eq!(first.stored, Stored::Written);
    let again = post(app, &restore).await.unwrap();
    assert_eq!(again, first, "a second send gets the first reply");

    let after = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after.entries, ReviewEntries::Conflicts(Vec::new()));
    let view = chapters(app, &at).await;
    assert_eq!(view.conflicts, 0);
    assert_eq!(titus_1(&view, "1").as_deref(), Some(EARLIER));
    let history = history(app, &at, &entry.record).await;
    assert_eq!(
        (
            history[0].cause,
            history[0].version.shown,
            text_of(&history[0].version)
        ),
        (VersionCause::Kept, true, EARLIER.to_owned())
    );
    let mut texts: Vec<String> = history.iter().map(|v| text_of(&v.version)).collect();
    texts.sort();
    for text in [EARLIER, LATER, ONE, TWO] {
        assert!(
            texts.contains(&text.to_owned()),
            "{text} stays in History: {texts:?}"
        );
    }
    assert_eq!(
        history.len(),
        before.len() + 1,
        "one new version, nothing removed"
    );
}

/// STORAGE §5.9 step 3: *Keep all of equipo's* keeps that account's version where exactly
/// one of a conflict's versions comes from its computers (1:2), and leaves out a conflict
/// where two do (1:1: the account's two computers each changed the verse) or none does
/// (1:3: Teammate 1 against mine), naming both; one request is one batch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bulk_keep_leaves_out_conflicts_with_two_candidates() {
    const MINE_THREE: &str = "Por esta causa: mi versículo tres.";
    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    saved_here_then_closed(app, &tit(1, 3), MINE_THREE, 87).await;
    let project = folder("sample_burrito");
    let store = &w.store;
    // The close releases the project's lock off the session's thread, a little after
    // `settled`: the first write waits for it.
    let mut tries = 0;
    loop {
        match store.teammates_edit_verse(
            &project,
            &tit(1, 1),
            &["Pablo, uno.", "Pablo, dos.", "Pablo, tres."],
        ) {
            Ok(_) => break,
            Err(e) if tries < 200 && e.to_string().contains("already open") => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            Err(e) => panic!("{e}"),
        }
    }
    store
        .teammates_edit_verse(&project, &tit(1, 2), &["Tito, uno.", "Tito, dos."])
        .unwrap();
    store
        .teammates_edit_verse(&project, &tit(1, 3), &["Creta, uno."])
        .unwrap();
    store.teammates_sign_in(&project, 2, "equipo").unwrap();
    store.teammates_sign_in(&project, 3, "equipo").unwrap();
    let at = opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let verse_of = |entry: &ConflictEntry| match entry.place {
        ReviewPlace::Verse { verse, .. } => verse,
        _ => panic!("{entry:?}"),
    };
    assert_eq!(
        entries.iter().map(verse_of).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    let equipo = Who::Username("equipo".into());
    let kept = post(
        app,
        &ResolveBulk {
            at: at.clone(),
            request: rid(89),
            person: equipo.clone(),
            conflicts: entries
                .iter()
                .map(|e| BulkConflict {
                    conflict: e.conflict.clone(),
                    review: e.review.clone(),
                })
                .collect(),
        },
    )
    .await
    .unwrap();
    assert_eq!(kept.ack.stored, Stored::Written);
    let mut left: Vec<ConflictRef> = kept.left.clone();
    left.sort();
    let mut expected = vec![entries[0].conflict.clone(), entries[2].conflict.clone()];
    expected.sort();
    assert_eq!(left, expected, "1:1 has two of equipo's versions, 1:3 none");

    let ReviewEntries::Conflicts(after) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    assert_eq!(after.iter().map(verse_of).collect::<Vec<_>>(), vec![1, 3]);
    let view = chapters(app, &at).await;
    assert_eq!(titus_1(&view, "2").as_deref(), Some("Tito, dos."));
    assert_eq!(view.conflicts, 2);
    let two = history(app, &at, &record_ref(&tit(1, 2)).unwrap()).await;
    assert_eq!(two[0].cause, VersionCause::Kept);
}

/// The shared project after a sync brought Teammates 1 and 2's versions of one record of each
/// of `kinds`, open at Titus: their conflicts as only a sync or a USB file brings them.
async fn synced_kinds(kinds: Vec<TeammatesKind>) -> (super::sync::World, Scope) {
    synced_with(ScriptedSync::Synced {
        teammates: None,
        joined: None,
        kinds,
        restored: 0,
        format_restored: false,
    })
    .await
}

/// The conflicts a tab lists, by kind.
async fn kinds_on(app: &App, at: &Scope, on: ReviewTab) -> Vec<ConflictKind> {
    let ReviewEntries::Conflicts(entries) = tab(app, at, on).await.entries else {
        panic!("{on:?} lists no conflicts")
    };
    let mut kinds: Vec<ConflictKind> = entries.iter().map(|e| e.kind).collect();
    kinds.sort_by_key(|k| format!("{k:?}"));
    kinds
}

/// Owner ruling H5: of every kind outside a verse's text, the newest version wins with no
/// question, so a sync that brings two versions of each lists nothing outside the Text tab,
/// where the one book question left, *Restore the text* against *Start empty*, is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_text_kinds_reach_the_review() {
    let (w, at) = synced_kinds(vec![
        TeammatesKind::Check,
        TeammatesKind::Comment,
        TeammatesKind::Alignment,
        TeammatesKind::Setting,
        TeammatesKind::Pins,
        TeammatesKind::BookPresence,
        TeammatesKind::CarriedFile,
        TeammatesKind::PathCase,
    ])
    .await;
    let app = &w.t.app;
    assert_eq!(
        kinds_on(app, &at, ReviewTab::Text).await,
        vec![ConflictKind::BookPresence]
    );
    for on in [
        ReviewTab::Alignments,
        ReviewTab::Checks,
        ReviewTab::Settings,
    ] {
        assert_eq!(kinds_on(app, &at, on).await, vec![], "{on:?}");
    }
}

/// Owner ruling H5: the Received sheet says what a newer version replaced, and whose:
/// "Teammate 2's check replaced Teammate 1's" (or "yours" when the other version is this
/// person's).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn received_says_what_was_replaced() {
    use tc_api::jobs::ReplacedKind;

    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    script(
        app,
        41,
        ScriptedSync::Synced {
            teammates: None,
            joined: None,
            kinds: vec![TeammatesKind::Check, TeammatesKind::Alignment],
            restored: 0,
            format_restored: false,
        },
    )
    .await;
    let synced = synced(app, 42).await;
    let rows: Vec<_> = synced
        .replaced
        .iter()
        .map(|r| (r.by.clone(), r.whose.clone(), r.kind, r.count))
        .collect();
    assert_eq!(
        rows,
        vec![
            (teammate(2), teammate(1), ReplacedKind::Check, 1),
            (teammate(2), teammate(1), ReplacedKind::Alignment, 1),
        ]
    );
    assert!(matches!(
        synced.replaced[0].place,
        ReviewPlace::Check { .. }
    ));
    assert!(matches!(
        synced.replaced[1].place,
        ReviewPlace::Verse { .. }
    ));
}

/// Owner ruling H5: the older version of a record that settled on its newest stays in History,
/// and *Restore this version* brings it back with no conflict to open.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_outside_a_conflict_restores_an_older_version_from_history() {
    use tc_api::conflicts::{History, Restore};
    use tc_journal::Record;
    use tc_journal::keys::ToolId;
    use tc_journal::record::CheckValue;

    let (w, at) = synced_kinds(vec![TeammatesKind::Check]).await;
    let app = &w.t.app;
    let session = app.read(&at).unwrap();
    let read = session.read();
    let key = read
        .decisions_of(ToolId::TranslationNotes, BookId::Titus)
        .into_iter()
        .find(|key| read.heads(key).len() > 1)
        .expect("the check two teammates changed");
    let comment = |record: Option<Record>| match record {
        Some(Record::Check {
            value: CheckValue::Decision(d),
            ..
        }) => d.comment,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        comment(read.projected(&key)).as_deref(),
        Some("Comentario del compañero 2.")
    );
    let shown = tc_app::wire::token::shown(&read.mint(&key, None).unwrap()).unwrap();
    drop(read);
    drop(session);
    let history: tc_api::conflicts::HistoryView = post(
        app,
        &History {
            at: at.clone(),
            record: record_ref(&key).unwrap(),
        },
    )
    .await
    .unwrap();
    let from_screen: tc_api::conflicts::HistoryView = post(
        app,
        &tc_api::conflicts::Versions {
            at: at.clone(),
            shown: shown.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        from_screen, history,
        "the screen's token reaches the same History"
    );
    let older = history
        .versions
        .iter()
        .find(|v| v.version.by == MadeBy::Person(teammate(1)))
        .expect("Teammate 1's version is in History");
    assert!(
        matches!(&older.version.value, tc_api::conflicts::VersionValue::Check { comment, .. }
            if comment.as_deref() == Some("Comentario del compañero 1.")),
        "{:?}",
        older.version.value
    );
    let _: tc_api::write::Ack = post(
        app,
        &Restore {
            at: at.clone(),
            request: rid(77),
            shown,
            from: older.version.change.clone(),
        },
    )
    .await
    .unwrap();
    let read = app.read(&at).unwrap().read();
    assert_eq!(
        comment(read.projected(&key)).as_deref(),
        Some("Comentario del compañero 1.")
    );
    assert_eq!(read.heads(&key).len(), 1);
}

/// Owner ruling H5: a teammate's newer removal removes the book with no question; the Received
/// sheet says so, as the removal replaced this person's book.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn received_says_a_teammate_removed_a_book() {
    use tc_api::jobs::ReplacedKind;

    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    internet_on(app).await;
    sign_in(app).await;
    script(
        app,
        41,
        ScriptedSync::Synced {
            teammates: None,
            joined: None,
            kinds: vec![TeammatesKind::BookRemoved],
            restored: 0,
            format_restored: false,
        },
    )
    .await;
    let synced = synced(app, 42).await;
    let rows: Vec<_> = synced
        .replaced
        .iter()
        .map(|r| (r.by.clone(), r.kind, r.place.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![(
            teammate(1),
            ReplacedKind::Book,
            ReviewPlace::Book {
                book: BookId::Jonah
            }
        )]
    );
}

/// #1014: editable text is provided only for verse text and story frame conflicts (with
/// editor_text for verses), and is None for passage conflicts and History entries.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editable_field_is_present_on_verse_and_frame_conflicts_only() {
    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    assert!(entries[0].versions.iter().all(|v| v.editable.is_some()));
    let hist = history(app, &at, &entries[0].record).await;
    assert!(hist.iter().all(|v| v.version.editable.is_none()));

    let (_w2, _at2, passage) = joined_while_i_changed_five().await;
    assert!(passage.versions.iter().all(|v| v.editable.is_none()));
}

/// INV-EDIT-VERSION-ONE-CHANGE (#1014): editing a verse conflict version and keeping it
/// settles the conflict on the edited text, preserves trailing layout, and adds one new
/// version by Mine while keeping every prior version unchanged in History.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_verse_version_and_keeping_it_closes_conflict_and_preserves_history() {
    const EDITED: &str = "Pablo, mezcla del compañero 1 y mía.";
    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry = &entries[0];
    let before = history(app, &at, &entry.record).await;
    let base_ver = &entry.versions[1];
    assert_eq!(base_ver.editable.as_deref(), Some(ONE));

    let resolve = Resolve {
        at: at.clone(),
        request: rid(101),
        conflict: entry.conflict.clone(),
        review: entry.review.clone(),
        choice: KeepChoice::Edited {
            from: base_ver.change.clone(),
            text: EDITED.to_owned(),
        },
    };
    let first = post(app, &resolve).await.unwrap();
    assert_eq!(first.stored, Stored::Written);
    let again = post(app, &resolve).await.unwrap();
    assert_eq!(again, first, "A-27: retry gets the same reply");

    let after_tab = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after_tab.entries, ReviewEntries::Conflicts(Vec::new()));
    assert_eq!(after_tab.tabs[0].count, 0);

    let view = chapters(app, &at).await;
    assert_eq!(view.conflicts, 0);
    assert_eq!(titus_1(&view, "1").as_deref(), Some(EDITED));

    let after_hist = history(app, &at, &entry.record).await;
    assert_eq!(after_hist.len(), before.len() + 1);
    let top = &after_hist[0];
    assert_eq!(top.cause, VersionCause::Kept);
    assert_eq!(
        top.version.by,
        MadeBy::Person(PersonLabel {
            who: Who::Mine,
            computer: None,
        })
    );
    assert_eq!(top.version.value, VersionValue::Text(EDITED.to_owned()));
    assert!(top.version.shown);
    assert!(after_hist[1..].iter().all(|v| !v.version.shown));
    let snapshot = |v: &HistoryVersion| {
        (
            v.version.change.clone(),
            v.version.by.clone(),
            v.version.at,
            v.version.value.clone(),
            v.cause,
        )
    };
    let after_rest: Vec<_> = after_hist[1..].iter().map(snapshot).collect();
    let before_all: Vec<_> = before.iter().map(snapshot).collect();
    assert_eq!(after_rest, before_all);
}

/// INV-EDIT-VERSION-ONE-CHANGE (#1014): editing a story frame conflict version and keeping it
/// settles the conflict on the edited text and preserves earlier versions in History; invalid
/// story text (blank line) is refused with InvalidText.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_story_frame_version_and_keeping_it_closes_conflict_and_preserves_history() {
    use tc_api::write::SaveRefusal;
    use tc_api::{ApiError, NotSaved};
    use tc_journal::{FrameNo, RecordKey, StoryNo};

    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    let obs = folder("sample_burrito_obs");
    let frame_key = RecordKey::Frame(StoryNo::new(1).unwrap(), FrameNo::new(1));
    w.store
        .teammates_edit_verse(&obs, &frame_key, &["Frame teammate 1", "Frame teammate 2"])
        .unwrap();

    let job = post(
        app,
        &tc_api::session::Open {
            request: rid(102),
            project: obs,
            unit: Some(tc_api::session::OpenUnit::Story(StoryNo::new(1).unwrap())),
        },
    )
    .await
    .unwrap();
    let mut watch = app.jobs().watch(job).unwrap();
    let state = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        watch
            .wait_for(tc_app::jobs::JobRegistry::is_ended)
            .await
            .unwrap()
            .clone()
    })
    .await
    .unwrap();
    let tc_api::jobs::JobState::Done(tc_api::jobs::JobOutcome::Opened(opened_obs)) = state else {
        panic!("{state:?}")
    };
    let at = opened_obs.session.at;

    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.kind, ConflictKind::Frame);
    assert!(entry.versions.iter().all(|v| v.editable.is_some()));
    let before = history(app, &at, &entry.record).await;

    let invalid = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(103),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Edited {
                from: entry.versions[1].change.clone(),
                text: "![alt](img.jpg)".to_owned(),
            },
        },
    )
    .await;
    assert!(matches!(
        invalid,
        Err(ApiError::NotSaved(NotSaved::Refused(
            SaveRefusal::InvalidText { .. }
        )))
    ));

    const MIX: &str = "Frame mixed by me";
    let ack = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(104),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Edited {
                from: entry.versions[1].change.clone(),
                text: MIX.to_owned(),
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    let after_tab = tab(app, &at, ReviewTab::Text).await;
    assert_eq!(after_tab.entries, ReviewEntries::Conflicts(Vec::new()));
    let after_hist = history(app, &at, &entry.record).await;
    assert_eq!(after_hist.len(), before.len() + 1);
    assert_eq!(after_hist[0].cause, VersionCause::Kept);
    assert_eq!(
        after_hist[0].version.value,
        VersionValue::Text(MIX.to_owned())
    );
    assert_eq!(
        after_hist[0].version.by,
        MadeBy::Person(PersonLabel {
            who: Who::Mine,
            computer: None,
        })
    );
}

/// INV-UNCHANGED-EDIT-IS-CANDIDATE (#1014): keeping an edit whose text did not change acts
/// identically to KeepChoice::Candidate with no extra version in History.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unchanged_edit_keeps_the_candidate_with_no_extra_version_in_history() {
    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry = &entries[0];
    let picked = &entry.versions[1];
    let before = history(app, &at, &entry.record).await;

    let ack = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(105),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Edited {
                from: picked.change.clone(),
                text: picked.editable.clone().unwrap(),
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    let after = history(app, &at, &entry.record).await;
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(after[0].cause, VersionCause::Kept);
    assert_eq!(after[0].version.value, VersionValue::Text(ONE.to_owned()));
}

/// INV-STALE-REVIEW-EDIT-KEEPS-TEXT (#1014): if the conflict's versions change while typing,
/// KeepChoice::Edited is refused with NotSaved::LookAgain and writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_version_with_stale_review_tokens_returns_look_again_and_writes_nothing() {
    use tc_api::{ApiError, NotSaved};

    let (w, at) = two_versions().await;
    let app = &w.t.app;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry = &entries[0];
    // Simulate a teammate syncing a new version by resolving first or adding a third head via intake.
    let stale_review = entry.review.clone();
    let ack = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(106),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Candidate {
                change: entry.versions[0].change.clone(),
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);

    let err = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(107),
            conflict: entry.conflict.clone(),
            review: stale_review,
            choice: KeepChoice::Edited {
                from: entry.versions[1].change.clone(),
                text: "Should be refused".to_owned(),
            },
        },
    )
    .await;
    assert!(matches!(err, Err(ApiError::NotSaved(NotSaved::LookAgain))));
    let view = chapters(app, &at).await;
    assert_eq!(titus_1(&view, "1").as_deref(), Some(TWO));
}

/// INV-EDITED-CONFLICT-INVALIDATES-DERIVED (#1014, J6): keeping edited verse text marks
/// existing check decisions and alignments on that verse invalid and keeps them (nothing deleted).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_conflict_version_invalidates_alignments_and_check_decisions_without_deleting_them()
 {
    use tc_api::align::{
        Freshness, Index as AlignIndex, Open as AlignOpen, OpenVerse, Opened, RailState,
    };
    use tc_api::check::{
        CheckListRef, CheckUnit, Decide, DecideEdit, Item as CheckItemReq, Open as CheckOpen,
        RailRows, Tool,
    };

    let w = shared().await;
    w.t.clock.set(START_MS);
    let app = &w.t.app;
    let at = app
        .sessions()
        .open_screen(&folder("sample_burrito"), open_progress())
        .await
        .unwrap()
        .at;

    // 1. Save a check decision with a comment and bookmark on Titus 1:1.
    let list = CheckListRef {
        tool: Tool::TranslationNotes,
        unit: CheckUnit::Book(BookId::Titus),
    };
    let check_session = post(
        app,
        &CheckOpen {
            at: at.clone(),
            list,
            since: None,
        },
    )
    .await
    .unwrap();
    let RailRows::Full(rows) = check_session.rows else {
        panic!()
    };
    let row_1_1 = rows
        .iter()
        .find(|r| r.place.to_string().contains("1:1"))
        .expect("a check on Titus 1:1");
    let item_before = post(
        app,
        &CheckItemReq {
            at: at.clone(),
            list,
            index: row_1_1.index,
        },
    )
    .await
    .unwrap();
    post(
        app,
        &Decide {
            at: at.clone(),
            request: rid(108),
            list,
            place: item_before.place.clone(),
            check_id: item_before.check_id.clone(),
            decision: item_before.decision.token.clone(),
            verse: item_before.target.verse.clone(),
            edit: DecideEdit::Valid { words: vec![0] },
        },
    )
    .await
    .unwrap();
    let item_commented = post(
        app,
        &CheckItemReq {
            at: at.clone(),
            list,
            index: row_1_1.index,
        },
    )
    .await
    .unwrap();
    post(
        app,
        &Decide {
            at: at.clone(),
            request: rid(112),
            list,
            place: item_commented.place.clone(),
            check_id: item_commented.check_id.clone(),
            decision: item_commented.decision.token.clone(),
            verse: item_commented.target.verse.clone(),
            edit: DecideEdit::Comment {
                text: "Keep this note".to_owned(),
            },
        },
    )
    .await
    .unwrap();

    // 2. Verify Titus 1:1 already has placed alignment links in the sample project.
    let align_index_before = post(
        app,
        &AlignIndex {
            at: at.clone(),
            book: BookId::Titus,
        },
    )
    .await
    .unwrap();
    let placed_before = align_index_before
        .items
        .iter()
        .find(|i| i.place.label() == "1:1")
        .unwrap()
        .status
        .placed;
    assert!(placed_before > 0, "sample Titus 1:1 has alignment links");

    // Close so teammates can create a conflict on Titus 1:1, then reopen.
    post(
        app,
        &Close {
            at: at.clone(),
            request: rid(109),
        },
    )
    .await
    .unwrap();
    super::sync::closed(app, &folder("sample_burrito")).await;
    internet_on(app).await;
    sign_in(app).await;
    script(app, 1, TWO_TEAMMATES()).await;
    synced(app, 2).await;

    let at = opened(app).await.session.at;
    let ReviewEntries::Conflicts(entries) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry = &entries[0];
    post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(110),
            conflict: entry.conflict.clone(),
            review: entry.review.clone(),
            choice: KeepChoice::Edited {
                from: entry.versions[1].change.clone(),
                text: "Texto nuevo completamente diferente.".to_owned(),
            },
        },
    )
    .await
    .unwrap();

    // Check decision is kept (comment + bookmark intact) and marked invalidated.
    let item_after = post(
        app,
        &CheckItemReq {
            at: at.clone(),
            list,
            index: row_1_1.index,
        },
    )
    .await
    .unwrap();
    assert!(
        item_after.decision.value.invalidated,
        "check decision marked invalid after edited conflict"
    );
    assert_eq!(
        item_after.decision.value.comment.as_deref(),
        Some("Keep this note"),
        "comment kept"
    );

    // Alignment is marked invalid / stale and keeps its placed links (nothing deleted).
    let align_index_after = post(
        app,
        &AlignIndex {
            at: at.clone(),
            book: BookId::Titus,
        },
    )
    .await
    .unwrap();
    let item_align = align_index_after
        .items
        .iter()
        .find(|i| i.place.label() == "1:1")
        .unwrap();
    assert_eq!(item_align.status.state, RailState::Invalid);
    assert_eq!(item_align.status.placed, placed_before);

    let Opened::Ready(opened_align) = post(
        app,
        &AlignOpen {
            at: at.clone(),
            request: rid(111),
            book: BookId::Titus,
            verse: Some(OpenVerse {
                chapter: 1,
                verse: 1,
            }),
        },
    )
    .await
    .unwrap() else {
        panic!()
    };
    assert_eq!(opened_align.freshness, Freshness::Stale);
}

/// INV-EDITED-CONFLICT-SURVIVES-CANDIDATE-REPLACEMENT (#1014): if a sync replaces the edited
/// candidate while the same verse stays in conflict, the first Keep with stale tokens returns
/// `LookAgain`, a Keep with a change from another record is refused, and a retry with the
/// refreshed conflict id/tokens and edited text resolves the conflict and keeps History intact.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn editing_a_replaced_candidate_refuses_stale_tokens_then_resolves_against_the_refreshed_conflict()
 {
    use tc_api::write::SaveRefusal;
    use tc_api::{ApiError, NotSaved};

    let (w, mut at) = two_versions().await;
    let app = &w.t.app;
    let sync_once = async |req_script: u8,
                           req_sync: u8,
                           req_close: u8,
                           cur_at: Scope,
                           edit: TeammatesEdit|
           -> Scope {
        post(
            app,
            &Close {
                at: cur_at,
                request: rid(req_close),
            },
        )
        .await
        .unwrap();
        super::sync::closed(app, &folder("sample_burrito")).await;
        script(
            app,
            req_script,
            ScriptedSync::Synced {
                teammates: Some(edit),
                joined: None,
                kinds: Vec::new(),
                restored: 0,
                format_restored: false,
            },
        )
        .await;
        synced(app, req_sync).await;
        app.sessions()
            .open_screen(&folder("sample_burrito"), open_progress())
            .await
            .unwrap()
            .at
    };

    // Also open a second conflict on Titus 1:2 so we can test cross-record refusal and unchanged
    // text after candidate replacement.
    at = sync_once(
        11,
        21,
        31,
        at,
        TeammatesEdit {
            book: BookId::Titus,
            chapter: 1,
            verse: 2,
            texts: vec![
                "Esperanza compañero 1.".to_owned(),
                "Esperanza compañero 2.".to_owned(),
            ],
        },
    )
    .await;

    let ReviewEntries::Conflicts(entries_before) = tab(app, &at, ReviewTab::Text).await.entries
    else {
        panic!()
    };
    let entry1_before = entries_before
        .iter()
        .find(|e| matches!(e.place, ReviewPlace::Verse { verse: 1, .. }))
        .unwrap()
        .clone();
    let entry2_before = entries_before
        .iter()
        .find(|e| matches!(e.place, ReviewPlace::Verse { verse: 2, .. }))
        .unwrap()
        .clone();
    let replaced_v1 = entry1_before.versions[0].change.clone();
    let other_record_v = entry2_before.versions[0].change.clone();

    // Sync newer edits by Teammates 1 and 2 on Titus 1:1 (replaces previous candidates on the
    // exact same record).
    at = sync_once(
        12,
        22,
        32,
        at,
        TeammatesEdit {
            book: BookId::Titus,
            chapter: 1,
            verse: 1,
            texts: vec![
                "Pablo, reemplazo de compañero 1.".to_owned(),
                "Pablo, reemplazo de compañero 2.".to_owned(),
            ],
        },
    )
    .await;

    let ReviewEntries::Conflicts(entries_after) = tab(app, &at, ReviewTab::Text).await.entries
    else {
        panic!()
    };
    let entry1_after = entries_after
        .iter()
        .find(|e| e.record == entry1_before.record)
        .unwrap()
        .clone();
    assert_ne!(entry1_after.conflict, entry1_before.conflict);
    assert!(
        !entry1_after
            .versions
            .iter()
            .any(|v| v.change == replaced_v1),
        "old candidate was replaced on the same record"
    );

    // 1. Stale tokens from before the sync return LookAgain and write nothing.
    let stale_err = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(201),
            conflict: entry1_before.conflict.clone(),
            review: entry1_before.review.clone(),
            choice: KeepChoice::Edited {
                from: replaced_v1.clone(),
                text: "Pablo, mezcla tras relevo.".to_owned(),
            },
        },
    )
    .await;
    assert!(matches!(
        stale_err,
        Err(ApiError::NotSaved(NotSaved::LookAgain))
    ));

    // 2. Sending `from` from another verse against Titus 1:1's refreshed conflict is refused.
    let cross_record_err = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(202),
            conflict: entry1_after.conflict.clone(),
            review: entry1_after.review.clone(),
            choice: KeepChoice::Edited {
                from: other_record_v,
                text: "Texto de otro versículo".to_owned(),
            },
        },
    )
    .await;
    assert!(matches!(
        cross_record_err,
        Err(ApiError::NotSaved(NotSaved::Refused(
            SaveRefusal::Choice { .. }
        )))
    ));

    // 3. Retry with refreshed conflict/tokens and the replaced candidate's `from` succeeds.
    let before_hist = history(app, &at, &entry1_after.record).await;
    let ack = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(203),
            conflict: entry1_after.conflict.clone(),
            review: entry1_after.review.clone(),
            choice: KeepChoice::Edited {
                from: replaced_v1,
                text: "Pablo, mezcla tras relevo.".to_owned(),
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    let view = chapters(app, &at).await;
    assert_eq!(
        titus_1(&view, "1").as_deref(),
        Some("Pablo, mezcla tras relevo.")
    );
    let after_hist = history(app, &at, &entry1_after.record).await;
    assert_eq!(after_hist.len(), before_hist.len() + 1);
    assert_eq!(after_hist[0].cause, VersionCause::Kept);
    assert_eq!(
        after_hist[0].version.value,
        VersionValue::Text("Pablo, mezcla tras relevo.".to_owned())
    );

    // 4. Unchanged text when the original candidate was replaced also resolves cleanly.
    let replaced_v2 = entry2_before.versions[0].change.clone();
    let VersionValue::Text(v2_text) = entry2_before.versions[0].value.clone() else {
        panic!()
    };
    at = sync_once(
        13,
        23,
        33,
        at,
        TeammatesEdit {
            book: BookId::Titus,
            chapter: 1,
            verse: 2,
            texts: vec![
                "Esperanza nueva 1.".to_owned(),
                "Esperanza nueva 2.".to_owned(),
            ],
        },
    )
    .await;
    let ReviewEntries::Conflicts(entries2) = tab(app, &at, ReviewTab::Text).await.entries else {
        panic!()
    };
    let entry2_after = entries2
        .iter()
        .find(|e| e.record == entry2_before.record)
        .unwrap();
    let ack2 = post(
        app,
        &Resolve {
            at: at.clone(),
            request: rid(204),
            conflict: entry2_after.conflict.clone(),
            review: entry2_after.review.clone(),
            choice: KeepChoice::Edited {
                from: replaced_v2,
                text: v2_text.clone(),
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(ack2.stored, Stored::Written);
    let view2 = chapters(app, &at).await;
    assert_eq!(titus_1(&view2, "2").as_deref(), Some(v2_text.as_str()));
}
