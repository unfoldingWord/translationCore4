//! Times what Home costs (docs/PERFORMANCE.md rule 5, unit B2): `home/list` and one
//! `home/card` with their summaries kept, on the sample and on ten copies of it; one summary's
//! work (its files and their counts) on the sample, Psalms and ten times Psalms; and
//! `home/languages`: the list's first read and each query's ranking, with the reply's bytes.
//!
//! ```text
//! cargo run --release -p tc-app --features fixture-backend --example home_bench -- --runs 20
//! ```
//!
//! Prints one JSON line per measurement: its name, the runs, and the median and p95.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a benchmark stops at its first failure, with the reason"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use tc_api::Endpoint;
use tc_api::event::Event;
use tc_api::home::{Card, Languages, List};
use tc_api::ids::ProjectRef;
use tc_app::backend::memory::{MemoryBackend, MemoryProject};
use tc_app::backend::seed::{BatchTag, Tc4Folder, fixture_project_id, tc4_state_seed};
use tc_app::backend::{ProjectStore, SummaryWatch};
use tc_app::config::{AppConfig, ProjectsFolder};
use tc_app::events::Next;
use tc_app::{Answer, App, AppDeps};
use tc_corpus::{Corpus, Spec};
use tc_journal::fold::{FoldInput, FoldState, ProjectKind};

fn millis(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// The `q`-quantile of samples, by the nearest rank.
fn quantile(samples: &[f64], q: f64) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn report(name: &str, samples: &[f64], extra: serde_json::Value) {
    println!(
        "{}",
        json!({
            "name": name,
            "unit": "ms",
            "runs": samples.len(),
            "median": quantile(samples, 0.5),
            "p95": quantile(samples, 0.95),
            "extra": extra,
        })
    );
}

fn sample_bible() -> MemoryProject {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tc4/sample-burrito");
    let folder = Tc4Folder::read(&root).expect("the sample reads");
    let seed = tc4_state_seed(
        &folder,
        fixture_project_id("sample_burrito"),
        BatchTag::FIXTURE,
    )
    .expect("it seeds");
    MemoryProject::from_seed(seed, None)
}

fn corpus(spec: &Spec) -> MemoryProject {
    let corpus = Corpus::generate(spec).unwrap_or_else(|e| panic!("the corpus builds: {e}"));
    let fold = FoldState::fold(
        ProjectKind::Bible,
        corpus
            .journal
            .lines()
            .into_iter()
            .map(|line| FoldInput::from(line).prepare()),
    );
    let mut project = MemoryProject::empty(corpus.journal.project, ProjectKind::Bible);
    project.fold = fold;
    project
}

fn folder(name: &str) -> ProjectRef {
    ProjectRef::parse(name).expect("a folder name")
}

async fn start(dir: &Path, backend: MemoryBackend) -> App {
    let projects = dir.join("projects");
    std::fs::create_dir_all(&projects).expect("the projects folder");
    let config = AppConfig {
        app_data: dir.join("app-data"),
        projects: ProjectsFolder::Given(projects),
        door43: "http://127.0.0.1:9".parse().expect("a url"),
        build: tc_api::app::BuildInfo {
            version: "0".to_owned(),
            commit: "bench".to_owned(),
        },
        bundle: None,
        #[cfg(feature = "test-hooks")]
        test_hooks: false,
        #[cfg(feature = "test-hooks")]
        seed_pace: None,
    };
    App::start(
        config,
        AppDeps {
            store: tc_app::StoreChoice::Given(Arc::new(backend)),
            ..AppDeps::production()
        },
    )
    .await
    .expect("the app starts")
}

/// One call through the app's bytes, with the reply's length.
async fn call<E: Endpoint>(app: &App, req: &E) -> usize {
    let body = serde_json::to_vec(req).expect("the request serializes");
    match app.call(E::PATH, &body).await {
        Answer::Reply { body, .. } => body.len(),
        other => panic!("{}: {other:?}", E::PATH),
    }
}

/// Lists Home and waits until every card's summary is in.
async fn warm(app: &App, folders: &[ProjectRef]) {
    let mut events = app.events().subscribe(app.events().head());
    call(app, &List {}).await;
    let mut left: Vec<ProjectRef> = folders.to_vec();
    while !left.is_empty() {
        let next = tokio::time::timeout(Duration::from_secs(120), events.next())
            .await
            .expect("a summary within two minutes");
        if let Next::Frame(frame) = next
            && let Event::HomeCard { project } = frame.event
        {
            left.retain(|f| *f != project);
        }
    }
}

async fn home_reads(name: &str, copies: usize, runs: usize) {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let backend = MemoryBackend::new();
    let project = sample_bible();
    let folders: Vec<ProjectRef> = (0..copies)
        .map(|i| folder(&format!("sample_{i}")))
        .collect();
    for f in &folders {
        backend
            .add(f.clone(), project.clone())
            .expect("the copy is added");
    }
    let app = start(dir.path(), backend).await;
    warm(&app, &folders).await;
    let mut list = Vec::new();
    let mut card = Vec::new();
    let mut bytes = 0;
    for _ in 0..runs {
        let t = Instant::now();
        bytes = call(&app, &List {}).await;
        list.push(millis(t));
        let t = Instant::now();
        call(
            &app,
            &Card {
                project: folders[0].clone(),
            },
        )
        .await;
        card.push(millis(t));
    }
    report(
        &format!("home/list, warm, {name}"),
        &list,
        json!({ "cards": copies, "replyBytes": bytes }),
    );
    report(&format!("home/card, warm, {name}"), &card, json!({}));
}

fn summary_work(name: &str, project: MemoryProject, runs: usize) {
    let backend = MemoryBackend::new();
    let f = folder("p");
    backend
        .add(f.clone(), project)
        .expect("the project is added");
    let peek = backend.peek(&f).expect("a peek");
    let facts =
        tc_app::home::card_facts(&peek.metadata, None, &f, tc_api::home::ProjectKind::Bible);
    let books = facts.books.expect("the books");
    let mut samples = Vec::new();
    for _ in 0..runs {
        let watch = SummaryWatch {
            cancel: Default::default(),
            counters: Default::default(),
        };
        let t = Instant::now();
        let files = backend
            .summary_files(&f, &books, &watch)
            .expect("the files");
        let summary = tc_app::home::summary_of(&files, |_| None);
        samples.push(millis(t));
        assert_eq!(summary.books.len(), books.len());
    }
    report(
        &format!("one summary's work, {name}"),
        &samples,
        json!({ "books": books.len() }),
    );
}

fn install_bundled_checks(app_data: &Path) -> tc_resources::ResourceStore {
    let store = tc_resources::ResourceStore::open(app_data.join("resources"))
        .expect("resource store opens");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let set = tc_resources::suite::english_helps();
    for (slot, rel) in [
        (
            tc_resources::SetSlot::TranslationNotes,
            "bundle/en/en_tn_v92.sb.zip",
        ),
        (
            tc_resources::SetSlot::TranslationWordsLinks,
            "bundle/en/en_twl_v92.sb.zip",
        ),
        (
            tc_resources::SetSlot::TranslationWords,
            "bundle/en/en_tw_v92.sb.zip",
        ),
    ] {
        let pin = set.pin(slot).expect("suite pin");
        let bytes = std::fs::read(root.join(rel)).expect("bundled zip reads");
        tc_resources::install_dcs_zip(&store, pin, &bytes, 256 * 1024 * 1024)
            .expect("bundled zip installs");
    }
    store
}

fn summary_work_with_checks(runs: usize) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = install_bundled_checks(dir.path());
    let installed: Vec<tc_check::fix::Installed> = store
        .installed_dcs_pins()
        .expect("pins")
        .into_iter()
        .map(|pin| {
            let j = pin.journal_pin();
            tc_check::fix::Installed {
                resource: j.resource,
                version: j.version,
                coverage: j.coverage,
            }
        })
        .collect();
    let backend = MemoryBackend::new();
    let f = folder("psalms");
    backend
        .add(f.clone(), corpus(&Spec::psalms(1)))
        .expect("psalms added");
    let peek = backend.peek(&f).expect("peek");
    let facts =
        tc_app::home::card_facts(&peek.metadata, None, &f, tc_api::home::ProjectKind::Bible);
    let books = facts.books.expect("books");
    let cancel = tc_app::jobs::CancelToken::default();
    let scopes = BTreeMap::new();
    let mut samples = Vec::new();
    let mut checked_pct = None;
    for _ in 0..runs {
        let watch = SummaryWatch {
            cancel: Default::default(),
            counters: Default::default(),
        };
        let t = Instant::now();
        let files = backend.summary_files(&f, &books, &watch).expect("files");
        let ctx = tc_app::home::CheckContext {
            store: &store,
            installed: &installed,
            book_scopes: &scopes,
            cancel: &cancel,
        };
        let summary = tc_app::home::summary_of_with_checks(&files, |_| None, Some(&ctx));
        samples.push(millis(t));
        checked_pct = summary
            .checked
            .as_ref()
            .and_then(|m| m.get(&tc_core::BookId::Psalms))
            .copied()
            .flatten();
    }
    report(
        "one summary's work with checks (tW + tN), Psalms",
        &samples,
        json!({ "books": books.len(), "checkedPct": checked_pct }),
    );
}

async fn warm_psalms_reads(runs: usize) {
    let dir = tempfile::tempdir().expect("temp dir");
    let app_data = dir.path().join("app-data");
    let _ = install_bundled_checks(&app_data);
    let backend = MemoryBackend::new();
    let f = folder("psalms");
    backend
        .add(f.clone(), corpus(&Spec::psalms(1)))
        .expect("psalms added");
    let app = start(dir.path(), backend).await;
    warm(&app, std::slice::from_ref(&f)).await;
    let mut list = Vec::new();
    let mut card = Vec::new();
    for _ in 0..runs {
        let t = Instant::now();
        call(&app, &List {}).await;
        list.push(millis(t));
        let t = Instant::now();
        call(&app, &Card { project: f.clone() }).await;
        card.push(millis(t));
    }
    report("home/list, warm, Psalms (with check %)", &list, json!({}));
    report("home/card, warm, Psalms (with check %)", &card, json!({}));
}

async fn languages(runs: usize) {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let app = start(dir.path(), MemoryBackend::new()).await;
    let t = Instant::now();
    call(
        &app,
        &Languages {
            query: String::new(),
        },
    )
    .await;
    report(
        "home/languages, the list's first read (parse and index)",
        &[millis(t)],
        json!({}),
    );
    for query in ["a", "ha", "hausa", "es-419", "american", "zzzzqqq"] {
        let mut samples = Vec::new();
        let mut bytes = 0;
        for _ in 0..runs {
            let t = Instant::now();
            bytes = call(
                &app,
                &Languages {
                    query: query.to_owned(),
                },
            )
            .await;
            samples.push(millis(t));
        }
        report(
            &format!("home/languages {query:?}"),
            &samples,
            json!({ "replyBytes": bytes }),
        );
    }
}

fn main() {
    let runs: usize = std::env::args()
        .skip_while(|a| a != "--runs")
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        home_reads("the sample", 1, runs).await;
        home_reads("ten copies of the sample", 10, runs).await;
        warm_psalms_reads(runs).await;
        languages(runs * 50).await;
    });
    summary_work("the sample (Jonah, Titus)", sample_bible(), runs);
    summary_work("Psalms", corpus(&Spec::psalms(1)), 5);
    summary_work("ten times Psalms", corpus(&Spec::scaled(1, 10)), 5);
    summary_work_with_checks(runs);
}
