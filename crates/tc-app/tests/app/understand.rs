//! Open and Understand (unit B3) through `App::request`: the open job and its outcome, a
//! refused open, the close at Home, the open book, the source panes and the helps, on the
//! parity scenarios with their resources installed.

use std::sync::Arc;
use std::time::Duration;

use tc_api::ApiError;
use tc_api::app::Hello;
use tc_api::editor::{Book, FrameRow, PaneText, RowSource, SourceFrame, Sources};
use tc_api::helps::{Article, ArticleLink, ArticleView, Passage, Slot};
use tc_api::home::ProjectKind;
use tc_api::ids::{JobId, Scope};
use tc_api::jobs::{JobOutcome, JobState};
use tc_api::prefs::DraftUnit;
use tc_api::refusal::OpenRefusal;
use tc_api::session::{Close, Open, OpenUnit, OpenedProject};
use tc_api::shown::{Direction, Known};
use tc_api::{Refusal, Reply};
use tc_app::backend::memory::MemoryBackend;
use tc_app::backend::scenario::{ScenarioState, install_resources_into};
use tc_app::{App, StoreChoice};
use tc_core::BookId;
use tc_versification::StandardScheme;

use super::common::{Parts, TestApp, folder, rid};
use super::scenario::scenario;

/// An app over a parity scenario's projects with its resources installed, as `tc4 serve
/// --scenario` starts.
pub async fn start(name: &str) -> (tempfile::TempDir, TestApp) {
    start_over(scenario(name)).await
}

/// The same, its Bible project created in another versification (New Bible offers six).
pub(super) async fn start_in(name: &str, scheme: StandardScheme) -> (tempfile::TempDir, TestApp) {
    let files = scenario(name).files().iter().map(|(path, bytes)| {
        let vrs = path.ends_with("sample_burrito/ingredients/vrs.json");
        let bytes = if vrs {
            scheme.json().as_bytes().to_vec()
        } else {
            bytes.clone()
        };
        (path.clone(), bytes)
    });
    start_over(&ScenarioState::from_files(files).unwrap()).await
}

pub(super) async fn start_over(state: &ScenarioState) -> (tempfile::TempDir, TestApp) {
    let (backend, report) = MemoryBackend::from_scenario(state).unwrap();
    assert!(report.refused.len() <= 1, "{:?}", report.refused);
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;
    (dir, t)
}

pub async fn ok<E: tc_api::Endpoint>(app: &App, req: &E) -> E::Ok {
    match app.request(req).await.unwrap() {
        Reply::Ok(ok) => ok,
        Reply::Err(e) => panic!("{}: {e:?}", E::PATH),
    }
}

/// The job's end; a minute is a hang.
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
    .expect("hung: the open ends")
}

async fn open(app: &App, project: &str, unit: Option<OpenUnit>) -> JobState {
    let job = ok(
        app,
        &Open {
            request: rid(40),
            project: folder(project),
            unit,
        },
    )
    .await;
    ended(app, job).await
}

pub async fn opened(app: &App) -> OpenedProject {
    match open(app, "sample_burrito", Some(OpenUnit::Book(BookId::Titus))).await {
        JobState::Done(JobOutcome::Opened(opened)) => *opened,
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_gives_the_session_and_the_projects_chip() {
    let (_dir, t) = start("sample").await;
    let opened = opened(&t.app).await;
    assert_eq!(opened.name, "Equipo Ejemplo — Tito y Jonás");
    assert_eq!(opened.tag, "es-419");
    assert_eq!(opened.dir, Direction::Ltr);
    assert_eq!(opened.kind, ProjectKind::Bible);
    assert_eq!(opened.books, vec![BookId::Jonah, BookId::Titus]);
    assert_eq!(opened.draft_unit, DraftUnit::Section);
    assert_eq!(opened.place, None, "nothing is remembered yet");
    let hello = ok(
        &t.app,
        &Hello {
            languages: Vec::new(),
        },
    )
    .await;
    assert_eq!(hello.sessions, vec![opened.session.clone()]);
    assert_eq!(
        t.app
            .prefs()
            .last_used(&folder("sample_burrito"))
            .map(|_| ()),
        Some(()),
        "the open counts as a use, for Home's order"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_open_fails_its_job_in_tc4s_words() {
    let (_dir, t) = start("sample").await;
    let state = open(&t.app, "no_such_project", None).await;
    assert_eq!(
        state,
        JobState::Failed(ApiError::Refused(Refusal::Open(OpenRefusal::NotAProject)))
    );
    assert!(
        ok(
            &t.app,
            &Hello {
                languages: Vec::new()
            }
        )
        .await
        .sessions
        .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn going_home_closes_the_screen_session() {
    let (_dir, t) = start("sample").await;
    let at = opened(&t.app).await.session.at;
    ok(
        &t.app,
        &Close {
            request: rid(41),
            at: at.clone(),
        },
    )
    .await;
    let read = t
        .app
        .request(&Book {
            at: at.clone(),
            book: BookId::Titus,
        })
        .await
        .unwrap();
    assert!(
        matches!(read, Reply::Err(ApiError::StaleScope { .. })),
        "{read:?}"
    );
    // Closing again is a stale scope, never a second leave.
    let again = t
        .app
        .request(&Close {
            request: rid(42),
            at,
        })
        .await
        .unwrap();
    assert!(
        matches!(again, Reply::Err(ApiError::NotSaved(_))),
        "{again:?}"
    );
}

pub(super) async fn at(t: &TestApp) -> Scope {
    opened(&t.app).await.session.at
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_book_has_its_chapters_and_its_drafted_share_in_the_rail() {
    let (_dir, t) = start("sample").await;
    let at = at(&t).await;
    let book = ok(
        &t.app,
        &Book {
            at,
            book: BookId::Titus,
        },
    )
    .await;
    assert_eq!(book.chapters, vec![1, 2, 3]);
    let rail: Vec<(BookId, Known<u8>)> = book
        .rail
        .iter()
        .map(|r| (r.book, r.drafted.clone()))
        .collect();
    // tC4's baseline shows Titus at 11%; Jonah's share comes from Home's summary, which no
    // Home visit computed here.
    assert_eq!(
        rail,
        vec![
            (BookId::Jonah, Known::Unknown),
            (BookId::Titus, Known::Known(11))
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chapters_panes_have_tc4s_sections_and_verse_text() {
    let (_dir, t) = start("en-pins").await;
    let at = at(&t).await;
    let sources = ok(
        &t.app,
        &Sources {
            at,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let ids: Vec<&str> = sources.panes.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["ult", "ust"]);
    let PaneText::Ready(ult) = &sources.panes[0].text else {
        panic!("{:?}", sources.panes[0].text)
    };
    // The units of tC4's understand-tit1: Titus 1:1–3, 1:4–5, 1:6–7, 1:8–9, 1:10–11,
    // 1:12–14, 1:15–16.
    assert_eq!(ult.sections, vec![1, 4, 6, 8, 10, 12, 15]);
    assert_eq!(ult.verses.len(), 16);
    let first = &ult.verses[0];
    assert_eq!(first.key.as_str(), "1");
    assert_eq!(
        first.text,
        "Paul, a servant of God and an apostle of Jesus Christ, for the faith of the chosen people of God and knowledge of the truth that agrees with godliness,"
    );
    let joined: String = first.tokens.concat();
    assert_eq!(tc_usfm::text::normalize_whitespace(&joined), first.text);
    // Verse 5 starts a paragraph of its own in tC4's unit Titus 1:4–5.
    assert!(
        ult.verses[4].before.is_some() || ult.verses[4].lead.is_some(),
        "{:?}",
        ult.verses[4]
    );
}

/// tC4 #118: a project in another numbering reads one unit per project verse, each with the
/// source verse its numbering names, and every help at its place in the project, a chapter's
/// introduction kept. Titus is numbered alike in `rsc`, so each verse is its own and the
/// helps are the same project's in `eng` (the shift itself: `numbering`'s tests).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_project_in_another_numbering_reads_each_verse_where_the_sources_have_it() {
    let read = async |t: &TestApp| {
        let at = at(t).await;
        let sources = ok(
            &t.app,
            &Sources {
                at: at.clone(),
                book: BookId::Titus,
                chapter: 1,
            },
        )
        .await;
        let helps = ok(
            &t.app,
            &Passage {
                at,
                book: BookId::Titus,
                chapter: 1,
            },
        )
        .await;
        (sources, helps)
    };
    let (_eng_dir, eng) = start("en-pins").await;
    let (same, same_helps) = read(&eng).await;
    assert_eq!(same.frame, SourceFrame::Same);
    let (_dir, t) = start_in("en-pins", StandardScheme::Rsc).await;
    let (sources, helps) = read(&t).await;
    let SourceFrame::Mapped { rows } = &sources.frame else {
        panic!("{:?}", sources.frame)
    };
    assert_eq!(rows.len(), 16);
    assert_eq!(
        rows[3],
        FrameRow {
            verse: "4".to_owned().try_into().unwrap(),
            source: RowSource::Verse {
                chapter: 1,
                verse: "4".to_owned().try_into().unwrap(),
            },
        }
    );
    let (PaneText::Ready(ult), PaneText::Ready(eng_ult)) =
        (&sources.panes[0].text, &same.panes[0].text)
    else {
        panic!("{:?}", sources.panes[0].text)
    };
    assert_eq!(
        ult.sections, eng_ult.sections,
        "INV-CROSS-FRAME-SECTIONS: source sections preserved in mapped frame"
    );
    assert_eq!(ult.verses, eng_ult.verses);
    assert_eq!(helps.notes, same_helps.notes, "the intro note included");
    assert_eq!(helps.words, same_helps.words);
    assert_eq!(helps.questions, same_helps.questions);
    assert_eq!(helps.other_book, None);
}

/// #118: a real `rsc` Jonah 2 project receives source `\ts\*` section starts across source
/// chapters (`2:1` -> `1:17`, `2:2..2:11` -> `2:1..2:10`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cross_frame_jonah_sources_group_across_source_chapters_by_source_ts() {
    let base = scenario("en-pins");
    let proj_jon = "\
\\id JON ejemplo_tj\n\
\\usfm 3.0\n\
\\c 1\n\\p\n\\v 16 ___\n\
\\c 2\n\\p\n\\v 1 ___\n\\v 2 ___\n\\v 3 ___\n\\v 4 ___\n\\v 5 ___\n\\v 6 ___\n\\v 7 ___\n\\v 8 ___\n\\v 9 ___\n\\v 10 ___\n\\v 11 ___\n"
        .as_bytes()
        .to_vec();
    let ult_jon = "\
\\id JON EN_ULT\n\
\\usfm 3.0\n\
\\c 1\n\\p\n\\ts\\*\n\\v 15 They threw Jonah.\n\\v 16 The men feared.\n\\v 17 A great fish swallowed Jonah.\n\
\\c 2\n\\p\n\\ts\\*\n\\v 1 Jonah prayed.\n\\v 2 He cried out.\n\\v 3 Deep water.\n\
\\ts\\*\n\\v 4 Driven out.\n\\v 5 Waters surrounded me.\n\\v 6 You brought up my life.\n\
\\ts\\*\n\\v 7 My soul fainted.\n\\v 8 Worthless idols.\n\\v 9 Voice of thanksgiving.\n\
\\ts\\*\n\\v 10 The fish vomited Jonah.\n"
        .as_bytes()
        .to_vec();

    let patch_entry = |bytes: &[u8], rel: &str, content: &[u8]| -> Vec<u8> {
        let mut meta: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let entry = meta["ingredients"][rel].as_object_mut().unwrap();
        entry.insert("size".to_owned(), serde_json::json!(content.len()));
        entry.insert(
            "checksum".to_owned(),
            serde_json::json!({ "md5": tc_core::Md5::of(content).to_hex() }),
        );
        serde_json::to_vec_pretty(&meta).unwrap()
    };

    let mut files: Vec<(String, Vec<u8>)> = base
        .files()
        .iter()
        .filter(|(path, _)| *path != "repos/_local_/_sideloaded_/en_ult/ingredients/JON.usfm")
        .map(|(path, bytes)| {
            if path.ends_with("sample_burrito/ingredients/vrs.json") {
                (path.clone(), StandardScheme::Rsc.json().as_bytes().to_vec())
            } else if path.ends_with("sample_burrito/ingredients/JON.usfm") {
                (path.clone(), proj_jon.clone())
            } else if path.ends_with("sample_burrito/metadata.json") {
                (
                    path.clone(),
                    patch_entry(bytes, "ingredients/JON.usfm", &proj_jon),
                )
            } else if path == "repos/_local_/_sideloaded_/en_ult/metadata.json" {
                (
                    path.clone(),
                    patch_entry(bytes, "ingredients/JON.usfm", &ult_jon),
                )
            } else {
                (path.clone(), bytes.clone())
            }
        })
        .collect();
    files.push((
        "repos/_local_/_sideloaded_/en_ult/ingredients/JON.usfm".to_owned(),
        ult_jon,
    ));

    let (_dir, t) = start_over(&ScenarioState::from_files(files).unwrap()).await;
    let session_at = at(&t).await;
    let sources = ok(
        &t.app,
        &Sources {
            at: session_at,
            book: BookId::Jonah,
            chapter: 2,
        },
    )
    .await;
    assert!(matches!(sources.frame, SourceFrame::Mapped { .. }));
    let PaneText::Ready(ult) = &sources.panes[0].text else {
        panic!("{:?}", sources.panes[0].text)
    };
    assert_eq!(
        ult.sections,
        vec![1, 2, 5, 8, 11],
        "INV-CROSS-FRAME-SECTIONS: mapped Jonah 2 preserves source \\ts\\* sections across chapters"
    );
    let shown: Vec<(&str, &str)> = ult
        .verses
        .iter()
        .take(3)
        .map(|v| (v.key.as_str(), v.text.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("1", "A great fish swallowed Jonah."),
            ("2", "Jonah prayed."),
            ("3", "He cried out."),
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chapters_helps_are_tc4s_cards_with_gateway_titles() {
    let (_dir, t) = start("en-pins").await;
    let at = at(&t).await;
    let helps = ok(
        &t.app,
        &Passage {
            at,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let Slot::Ready(notes) = &helps.notes else {
        panic!("{:?}", helps.notes)
    };
    assert_eq!(notes.dir, Some(Direction::Ltr));
    let intro = &notes.items[0];
    assert_eq!(
        (intro.chapter.as_str(), intro.verse.as_str()),
        ("1", "intro")
    );
    assert_eq!(intro.note[0].text(), "Titus 1 Chapter Introduction");
    let first = &notes.items[1];
    assert_eq!(first.verse.as_str(), "1");
    let ult = first.panes.iter().find(|p| p.pane == "ult").unwrap();
    assert_eq!(
        ult.title.as_deref(),
        Some("for the faith of the chosen people of God and knowledge of the truth")
    );
    assert_eq!(ult.lit.len(), 1);
    // Owner ruling Q39 (tC4 #840): Draft's original tab marks the quote's seven Greek words,
    // with no title of its own.
    let orig = first.panes.iter().find(|p| p.pane == "orig").unwrap();
    assert_eq!(orig.title, None);
    assert_eq!(orig.lit.len(), 1);
    assert_eq!(orig.lit[0].verse.as_str(), "1");
    assert_eq!(orig.lit[0].tokens.len(), 7);
    assert_eq!(first.academy.as_deref(), Some("figs-abstractnouns"));
    assert!(notes.items.iter().all(|n| n.chapter.as_str() == "1"));
    // tC4 vendors no en_tq v91: the tab says the resource is not on this computer yet.
    assert_eq!(helps.questions, Slot::Fetch);
    let Slot::Ready(words) = &helps.words else {
        panic!("{:?}", helps.words)
    };
    assert!(
        words
            .items
            .iter()
            .any(|w| w.slug == "god" && w.category.as_deref() == Some("kt"))
    );
    assert_eq!(helps.simplified_pin.as_deref(), Some("en_ust"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_notes_link_names_its_article_and_a_word_card_shows_its_articles_first_paragraph() {
    let (_dir, t) = start("en-pins").await;
    let at = at(&t).await;
    let helps = ok(
        &t.app,
        &Passage {
            at,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let Slot::Ready(notes) = &helps.notes else {
        panic!("{:?}", helps.notes)
    };
    let abstract_nouns = notes
        .items
        .iter()
        .find(|n| n.academy.as_deref() == Some("figs-abstractnouns"))
        .unwrap();
    assert_eq!(
        abstract_nouns.academy_title.as_deref(),
        Some("Abstract Nouns")
    );
    let Slot::Ready(words) = &helps.words else {
        panic!("{:?}", helps.words)
    };
    let god = words.items.iter().find(|w| w.slug == "god").unwrap();
    // The paragraph under "## Definition:", not the headings above it.
    assert_eq!(god.intro.len(), 1);
    assert_eq!(god.intro[0].kind, tc_api::model::BlockKind::P);
    assert!(god.intro[0].text().starts_with("In the Bible, the term"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_article_comes_from_the_books_helps() {
    let (_dir, t) = start("en-pins").await;
    let at = at(&t).await;
    let article = ok(
        &t.app,
        &Article {
            at: at.clone(),
            book: BookId::Titus,
            link: ArticleLink::Words {
                category: Some("kt".into()),
                slug: "god".into(),
            },
        },
    )
    .await;
    let ArticleView::Found { title, blocks, .. } = article else {
        panic!("{article:?}")
    };
    assert_eq!(title, "God");
    // tC4's pane draws the whole file, its title line first.
    assert_eq!(blocks[0].kind, tc_api::model::BlockKind::H);
    assert_eq!(blocks[0].text(), "God");
    let missing = ok(
        &t.app,
        &Article {
            at,
            book: BookId::Titus,
            link: ArticleLink::Academy {
                slug: "no-such-article".into(),
            },
        },
    )
    .await;
    assert_eq!(missing, ArticleView::Missing);
}

/// tC4 #910: the server sends an article's `<sup>` and `<br>` as a mark and a break, so the
/// pane can draw them. Titus's notes name no article that holds `<u>`; `api_spans` names every
/// field of a span, so no mark can be left out of the reply.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_article_sends_its_html_marks_as_marks() {
    let (_dir, t) = start("en-pins").await;
    let at = at(&t).await;
    let spans = |slug: &'static str| {
        let (app, at) = (&t.app, at.clone());
        async move {
            let article = ok(
                app,
                &Article {
                    at,
                    book: BookId::Titus,
                    link: ArticleLink::Academy { slug: slug.into() },
                },
            )
            .await;
            let ArticleView::Found { blocks, .. } = article else {
                panic!("{slug}: {article:?}")
            };
            blocks
                .into_iter()
                .flat_map(|b| b.spans)
                .collect::<Vec<tc_api::model::ArticleSpan>>()
        }
    };
    let names = spans("translate-names").await;
    assert!(
        names.iter().any(|s| s.sup && s.text.contains("[1]")),
        "{names:?}"
    );
    let proverbs = spans("writing-proverbs").await;
    assert!(
        proverbs.iter().any(|s| s.text.contains('\n')),
        "{proverbs:?}"
    );
    for span in names.iter().chain(&proverbs) {
        assert!(!span.text.contains('<'), "{span:?}");
    }
}

// ---- take_spans: the UI's copy against tc-helps' (§3.8) -----------------------------------

fn api_spans(spans: &[tc_helps::blocks::Span]) -> Vec<tc_api::model::ArticleSpan> {
    spans
        .iter()
        .map(|s| tc_api::model::ArticleSpan {
            text: s.text.clone(),
            bold: s.bold,
            italic: s.italic,
            sup: s.sup,
            underline: s.underline,
        })
        .collect()
}

/// tc-api's `take_spans`, which the UI cuts a note's preview with, gives what tc-helps' port
/// of tC4's `takeSpans` gives, at every length of every block of the Titus notes and articles
/// the block vectors hold.
#[test]
fn take_spans_cuts_every_block_as_tc_helps_does() {
    let vectors: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            super::common::repo_root().join("fixtures/helps/article-block-vectors.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut cuts = 0;
    for case in vectors["vectors"].as_array().unwrap() {
        for block in tc_helps::blocks::render_article_blocks(case["input"].as_str().unwrap()) {
            let ours = api_spans(&block.spans);
            let len = tc_helps::blocks::js_len(&block.text());
            assert_eq!(tc_api::model::js_len(&block.text()), len);
            for n in 0..=len + 1 {
                assert_eq!(
                    tc_api::model::take_spans(&ours, n),
                    api_spans(&tc_helps::blocks::take_spans(&block.spans, n)),
                    "{n} of {:?}",
                    block.text()
                );
                cuts += 1;
            }
        }
    }
    assert!(cuts > 100_000, "{cuts} cuts");
}

proptest::proptest! {
    #[test]
    fn take_spans_agrees_on_any_spans(
        spans in proptest::collection::vec(("[a-zé𝔸 \n]{0,6}", proptest::array::uniform4(proptest::bool::ANY)), 0..6),
        n in 0usize..40,
    ) {
        let helps: Vec<tc_helps::blocks::Span> = spans
            .into_iter()
            .map(|(text, [bold, italic, sup, underline])| tc_helps::blocks::Span { text, bold, italic, sup, underline })
            .collect();
        proptest::prop_assert_eq!(
            tc_api::model::take_spans(&api_spans(&helps), n),
            api_spans(&tc_helps::blocks::take_spans(&helps, n))
        );
    }
}

/// J15's server half: `test/hold` at `open` keeps the job running with the project unopened,
/// so the UI's overlay is what shows; the release lets it end with its outcome.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_open_runs_until_it_is_released() {
    use tc_api::test::{Hold, HoldPoint, Release};
    let (_dir, t) = start("sample").await;
    ok(
        &t.app,
        &Hold {
            request: rid(43),
            at: HoldPoint::Open,
        },
    )
    .await;
    let job = ok(
        &t.app,
        &Open {
            request: rid(44),
            project: folder("sample_burrito"),
            unit: None,
        },
    )
    .await;
    tokio::time::timeout(Duration::from_secs(60), async {
        while t.app.holding() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("hung: the open reaches its hold");
    let held = t.app.jobs().view(job).unwrap().state;
    assert!(!tc_app::jobs::JobRegistry::is_ended(&held), "{held:?}");
    assert!(
        ok(
            &t.app,
            &Hello {
                languages: Vec::new()
            }
        )
        .await
        .sessions
        .is_empty(),
        "nothing is open yet"
    );
    ok(
        &t.app,
        &Release {
            request: rid(45),
            at: HoldPoint::Open,
        },
    )
    .await;
    assert!(matches!(
        ended(&t.app, job).await,
        JobState::Done(JobOutcome::Opened(_))
    ));
}

/// Home lists the project opened most recently first (owner, 2026-10-26: "project order should
/// be MRU").
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_a_project_moves_its_card_to_the_top() {
    use tc_api::home::List;
    let (_dir, t) = start("sample").await;
    let order = |home: tc_api::home::HomeView| -> Vec<_> {
        home.cards.into_iter().map(|card| card.project).collect()
    };
    let seed = order(ok(&t.app, &List {}).await);
    let last = seed.last().unwrap().clone();
    assert!(seed.len() > 1 && seed[0] != last, "{seed:?}");
    // Later than every seed project's dateCreated.
    t.clock.set(4_000_000_000_000);
    let job = ok(
        &t.app,
        &Open {
            request: rid(44),
            project: last.clone(),
            unit: None,
        },
    )
    .await;
    ended(&t.app, job).await;
    assert_eq!(order(ok(&t.app, &List {}).await)[0], last);
}

fn dcs_zip(
    repo: &str,
    pin: &tc_resources::ResourcePin,
    meta_bytes: &[u8],
    tit_bytes: &[u8],
) -> Vec<u8> {
    use std::io::Write;
    let mut meta: serde_json::Value = serde_json::from_slice(meta_bytes).unwrap();
    let dcs = meta["identification"]["primary"]["dcs"]
        .as_object_mut()
        .unwrap();
    let mut id_entry = dcs.values().next().unwrap().clone();
    id_entry["revision"] = pin.sha.to_hex().into();
    dcs.clear();
    dcs.insert(repo.to_owned(), id_entry);
    let meta_vec = serde_json::to_vec(&meta).unwrap();
    let name = repo.rsplit('/').next().unwrap();
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (rel, bytes) in [
        ("metadata.json", meta_vec.as_slice()),
        ("ingredients/TIT.usfm", tit_bytes),
    ] {
        writer.start_file(format!("{name}/{rel}"), options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn gateway_without_ts_state(scheme: StandardScheme) -> (ScenarioState, Vec<u8>, Vec<u8>) {
    let base = scenario("en-pins");
    let ult_meta = base.files()["repos/_local_/_sideloaded_/en_ult/metadata.json"].clone();
    let ult_tit = base.files()["repos/_local_/_sideloaded_/en_ult/ingredients/TIT.usfm"].clone();
    let plain_tit = String::from_utf8(ult_tit.clone())
        .unwrap()
        .replace("\\ts\\*", "")
        .into_bytes();
    let glt_sha = "1111111111111111111111111111111111111111";
    let mut glt_meta: serde_json::Value = serde_json::from_slice(&ult_meta).unwrap();
    let dcs = glt_meta["identification"]["primary"]["dcs"]
        .as_object_mut()
        .unwrap();
    let mut id_entry = dcs.values().next().unwrap().clone();
    id_entry["revision"] = serde_json::json!(glt_sha);
    dcs.clear();
    dcs.insert("es-419_gl/es-419_glt".to_owned(), id_entry);
    let ing = &mut glt_meta["ingredients"]["ingredients/TIT.usfm"];
    ing["size"] = serde_json::json!(plain_tit.len());
    ing["checksum"]["md5"] = serde_json::json!(tc_core::Md5::of(&plain_tit).to_hex());
    let glt_meta_bytes = serde_json::to_vec_pretty(&glt_meta).unwrap();

    let mut files: Vec<(String, Vec<u8>)> = base
        .files()
        .iter()
        .filter(|(path, _)| !path.starts_with("repos/_local_/_sideloaded_/en_ult/"))
        .map(|(path, bytes)| {
            if path.ends_with("sample_burrito/ingredients/vrs.json") {
                (path.clone(), scheme.json().as_bytes().to_vec())
            } else if path == "client_settings/uw-tc4.json" {
                let mut records: serde_json::Value = serde_json::from_slice(bytes).unwrap();
                let map = records["installedResources"].as_object_mut().unwrap();
                map.remove("_local_/_sideloaded_/en_ult");
                map.insert(
                    "_local_/_sideloaded_/es-419_glt".to_owned(),
                    serde_json::json!({
                        "repoPath": "git.door43.org/es-419_gl/es-419_glt",
                        "version": "v66",
                        "sha": glt_sha,
                        "flavor": "scripture/textTranslation",
                    }),
                );
                (path.clone(), serde_json::to_vec_pretty(&records).unwrap())
            } else if path.ends_with("sample_burrito/ingredients/checking/resources.json") {
                let mut res: serde_json::Value = serde_json::from_slice(bytes).unwrap();
                res["extraScripture"][0] = serde_json::json!({
                    "id": "glt",
                    "repoPath": "git.door43.org/es-419_gl/es-419_glt",
                    "version": "v66",
                    "sha": glt_sha,
                    "flavor": "scripture/textTranslation",
                });
                (path.clone(), serde_json::to_vec_pretty(&res).unwrap())
            } else {
                (path.clone(), bytes.clone())
            }
        })
        .collect();
    files.push((
        "repos/_local_/_sideloaded_/es-419_glt/metadata.json".to_owned(),
        glt_meta_bytes,
    ));
    files.push((
        "repos/_local_/_sideloaded_/es-419_glt/ingredients/TIT.usfm".to_owned(),
        plain_tit,
    ));
    (ScenarioState::from_files(files).unwrap(), ult_meta, ult_tit)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sources_returns_english_ult_fallback_sections_when_installed_and_same_numbering() {
    let (state, ult_meta, ult_tit) = gateway_without_ts_state(StandardScheme::Eng);
    // 1. With pinned English ULT installed: fallback_sections matches English ULT (#1050 AC1).
    let (_dir, t) = start_over(&state).await;
    let store =
        tc_resources::ResourceStore::open(t.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let (bundled_ult, _) = tc_resources::suite::english_bibles();
    let zip = dcs_zip("unfoldingWord/en_ult", bundled_ult, &ult_meta, &ult_tit);
    tc_resources::install_dcs_zip(&store, bundled_ult, &zip, 1 << 30).unwrap();
    let session_at = at(&t).await;
    let sources = ok(
        &t.app,
        &Sources {
            at: session_at,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let PaneText::Ready(glt) = &sources.panes[0].text else {
        panic!("{:?}", sources.panes[0].text)
    };
    assert_eq!(
        glt.sections,
        vec![1],
        "gateway pane itself marks no \\ts\\*"
    );
    assert_eq!(
        sources.fallback_sections,
        vec![1, 4, 6, 8, 10, 12, 15],
        "fallback_sections matches pinned English ULT"
    );

    // 2. Without pinned English ULT installed: fallback_sections is empty (#1050 AC6).
    let (_dir_no_ult, t_no_ult) = start_over(&state).await;
    let at_no_ult = at(&t_no_ult).await;
    let sources_no_ult = ok(
        &t_no_ult.app,
        &Sources {
            at: at_no_ult,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert!(
        sources_no_ult.fallback_sections.is_empty(),
        "without English ULT installed, fallback_sections is empty"
    );

    // 3. In another versification, fallback_sections is empty even when English ULT is installed (#118, AC4).
    let (rsc_state, ult_meta, ult_tit) = gateway_without_ts_state(StandardScheme::Rsc);
    let (_dir_rsc, t_rsc) = start_over(&rsc_state).await;
    let store_rsc =
        tc_resources::ResourceStore::open(t_rsc.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let zip_rsc = dcs_zip("unfoldingWord/en_ult", bundled_ult, &ult_meta, &ult_tit);
    tc_resources::install_dcs_zip(&store_rsc, bundled_ult, &zip_rsc, 1 << 30).unwrap();
    let at_rsc = at(&t_rsc).await;
    let sources_rsc = ok(
        &t_rsc.app,
        &Sources {
            at: at_rsc,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    assert!(
        sources_rsc.fallback_sections.is_empty(),
        "cross-frame project gets no fallback sections"
    );

    // 4. Another commit of en_ult, loaded as a pane while the pin is absent, is not the pin:
    // fallback_sections stays empty (INV-FALLBACK-SECTIONS-LADDER).
    let lookalike: tc_resources::ResourcePin = serde_json::from_value(serde_json::json!({
        "repoPath": "git.door43.org/unfoldingWord/en_ult",
        "version": "v91",
        "sha": "35d215957f3203fd2e2fac5702ce14902d417f9d",
        "flavor": "scripture/textTranslation",
    }))
    .unwrap();
    assert!(lookalike.is_repo(bundled_ult.repo.repo()) && !lookalike.same_identity(bundled_ult));
    let files: Vec<(String, Vec<u8>)> = state
        .files()
        .iter()
        .map(|(path, bytes)| {
            if path.ends_with("sample_burrito/ingredients/checking/resources.json") {
                let mut res: serde_json::Value = serde_json::from_slice(bytes).unwrap();
                res["extraScripture"][1] = serde_json::to_value(&lookalike).unwrap();
                res["extraScripture"][1]["id"] = serde_json::json!("ult");
                (path.clone(), serde_json::to_vec_pretty(&res).unwrap())
            } else {
                (path.clone(), bytes.clone())
            }
        })
        .collect();
    let lookalike_state = ScenarioState::from_files(files).unwrap();
    let (_dir_look, t_look) = start_over(&lookalike_state).await;
    let store_look =
        tc_resources::ResourceStore::open(t_look.app_data.join(tc_app::RESOURCES_FOLDER)).unwrap();
    let zip_look = dcs_zip("unfoldingWord/en_ult", &lookalike, &ult_meta, &ult_tit);
    tc_resources::install_dcs_zip(&store_look, &lookalike, &zip_look, 1 << 30).unwrap();
    let at_look = at(&t_look).await;
    let sources_look = ok(
        &t_look.app,
        &Sources {
            at: at_look,
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let PaneText::Ready(look) = &sources_look.panes[1].text else {
        panic!("{:?}", sources_look.panes[1].text)
    };
    assert_eq!(
        look.sections,
        vec![1, 4, 6, 8, 10, 12, 15],
        "the lookalike en_ult pane loaded with its own \\ts\\*"
    );
    let PaneText::Ready(glt_look) = &sources_look.panes[0].text else {
        panic!("{:?}", sources_look.panes[0].text)
    };
    assert_eq!(
        glt_look.sections,
        vec![1],
        "gateway pane keeps its own sections"
    );
    assert!(
        sources_look.fallback_sections.is_empty(),
        "another commit of en_ult is not the pinned English ULT"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_rows_in_notes_or_word_links_load_good_items_and_report_skipped_count() {
    use tc_api::check::{
        CardCount, CheckListRef, CheckSessionView, CheckUnit, Open as CheckOpen, Picker,
        PickerView, Tool, ToolState,
    };
    use tc_api::helps::PassageView;

    let base = scenario("en-pins");
    let tn_tsv = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n\
        1:1\tg001\t\t\"translate-names\"\tΘεοῦ\t1\tQuoted support.\n\
        1:1\tb002\t\t\t\t1\n\
        1:1\tb003\t\t\u{200b}\tΘεοῦ\t1\tZero-width space.\n\
        1:1\tb004\t\tfigs-metaphor\tΘεοῦ\t1zz\tBad occurrence.\n\
        1:1\tg005\t\tfigs-metaphor\tΘεοῦ\t1\tGood note.\n";
    let twl_tsv = "Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n\
        1:1\tw001\t\tΘεοῦ\t1\t./payload/kt/god.md\n\
        1:1\tw002\t\tΘεοῦ\t1\t./payload/animals/dog.md\n\
        1:1\tw003\t\tΘεοῦ\t1zz\t./payload/kt/god.md\n";

    let patch_meta = |bytes: &[u8], rel: &str, content: &str| -> Vec<u8> {
        let mut meta: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        meta["ingredients"][rel]["size"] = serde_json::json!(content.len());
        meta["ingredients"][rel]["checksum"]["md5"] =
            serde_json::json!(tc_core::Md5::of(content.as_bytes()).to_hex());
        serde_json::to_vec_pretty(&meta).unwrap()
    };

    let files: Vec<(String, Vec<u8>)> = base
        .files()
        .iter()
        .map(|(path, bytes)| {
            if path == "repos/_local_/_sideloaded_/en_tn/ingredients/TIT.tsv" {
                (path.clone(), tn_tsv.as_bytes().to_vec())
            } else if path == "repos/_local_/_sideloaded_/en_tn/metadata.json" {
                (
                    path.clone(),
                    patch_meta(bytes, "ingredients/TIT.tsv", tn_tsv),
                )
            } else if path == "repos/_local_/_sideloaded_/en_twl/ingredients/TIT.tsv" {
                (path.clone(), twl_tsv.as_bytes().to_vec())
            } else if path == "repos/_local_/_sideloaded_/en_twl/metadata.json" {
                (
                    path.clone(),
                    patch_meta(bytes, "ingredients/TIT.tsv", twl_tsv),
                )
            } else {
                (path.clone(), bytes.clone())
            }
        })
        .collect();
    let (_dir, t) = start_over(&ScenarioState::from_files(files).unwrap()).await;
    let at = opened(&t.app).await.session.at;

    let passage: PassageView = ok(
        &t.app,
        &Passage {
            at: at.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    match &passage.notes {
        Slot::Ready(ready) => {
            assert_eq!(ready.skipped, 3, "3 bad note rows skipped");
            assert_eq!(ready.items.len(), 2);
            assert_eq!(ready.items[0].academy.as_deref(), Some("translate-names"));
        }
        other => panic!("expected Ready notes, got {other:?}"),
    }
    match &passage.words {
        Slot::Ready(ready) => {
            assert_eq!(ready.skipped, 2, "2 bad twl rows skipped");
            assert_eq!(ready.items.len(), 1);
        }
        other => panic!("expected Ready words, got {other:?}"),
    }

    let picker: PickerView = ok(
        &t.app,
        &Picker {
            at: at.clone(),
            unit: CheckUnit::Book(BookId::Titus),
        },
    )
    .await;
    let tn_card = picker
        .tools
        .iter()
        .find(|c| c.tool == Tool::TranslationNotes)
        .unwrap();
    assert_eq!(tn_card.state, ToolState::Ready);
    match &tn_card.progress {
        Some(CardCount::Counted(p)) => {
            assert_eq!(p.total, 2);
            assert_eq!(p.skipped, 3);
        }
        other => panic!("expected counted tN progress, got {other:?}"),
    }
    let tw_card = picker
        .tools
        .iter()
        .find(|c| c.tool == Tool::TranslationWords)
        .unwrap();
    assert_eq!(tw_card.state, ToolState::Ready);
    match &tw_card.progress {
        Some(CardCount::Counted(p)) => {
            assert_eq!(p.total, 1);
            assert_eq!(p.skipped, 2);
        }
        other => panic!("expected counted tW progress, got {other:?}"),
    }

    let tn_session: CheckSessionView = ok(
        &t.app,
        &CheckOpen {
            at,
            list: CheckListRef {
                tool: Tool::TranslationNotes,
                unit: CheckUnit::Book(BookId::Titus),
            },
            since: None,
        },
    )
    .await;
    assert_eq!(tn_session.progress.total, 2);
    assert_eq!(tn_session.skipped, 3);
}
