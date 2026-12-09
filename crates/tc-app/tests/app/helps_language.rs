//! #1145 (J2, J4): helps read in their own direction and language, by the rule of the gateway
//! Bibles (#1137): the helps package's metadata, else the registry's gateway for its set, else
//! left to right. Proved on BSOJ's real helps (`ar_tn` v6.1, `ar_twl` v6, `ar_tw` v5, `ar_ta`
//! v3 for Titus, and `ar_tq` v4 for 1 Timothy, since BSOJ has no Arabic Titus questions; in
//! `fixtures/tc4/test-fixtures/resources/`), on the same package under an owner the registry
//! lacks, and on the English helps.

use tc_api::check::{CheckListRef, CheckUnit, Item, Open, RailRows, Tool};
use tc_api::helps::{Article, ArticleLink, ArticleView, Passage, PassageView, QuestionCard, Slot};
use tc_api::ids::Scope;
use tc_api::shown::Direction;
use tc_app::App;
use tc_app::backend::scenario::ScenarioState;
use tc_core::BookId;

use super::scenario::scenario;
use super::understand::{ok, opened, start_over};

const BIBLE_PINS: &str = "repos/_local_/_local_/sample_burrito/ingredients/checking/resources.json";
const INSTALL_RECORDS: &str = "client_settings/uw-tc4.json";
const CHECKING: &str = "repos/_local_/_local_/sample_burrito/ingredients/checking/";

/// Each helps slot of the package: the fixture folder and the slot it serves.
const HELPS: [(&str, &str, &str); 5] = [
    ("ar_tn", "v6.1", "translationNotes"),
    ("ar_twl", "v6", "translationWordsLinks"),
    ("ar_tq", "v4", "translationQuestions"),
    ("ar_tw", "v5", "translationWords"),
    ("ar_ta", "v3", "translationAcademy"),
];

fn arabic_letters(text: &str) -> bool {
    text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// `en-pins` with the Bible project's primary set on BSOJ's Titus helps, each sideloaded as its
/// export's tree under `owner`'s repository of the same name, the set's gateway `ar` of `owner`.
/// The English fallback set is as it was, and the project
/// holds no saved check.
fn arabic_helps(owner: &str) -> ScenarioState {
    arabic_helps_stating(owner, None)
}

/// [`arabic_helps`], each package's metadata stating `direction` as its `scriptDirection`.
fn arabic_helps_stating(owner: &str, direction: Option<&str>) -> ScenarioState {
    let mut files = scenario("en-pins").files().clone();
    // The scenario's saved Titus checks were made under the English pins; a project whose
    // primary helps are BSOJ's would have its own.
    for tool in ["translationNotes", "translationWords"] {
        files.remove(&format!("{CHECKING}{tool}/TIT.json")).unwrap();
    }
    let mut pins: serde_json::Value = serde_json::from_slice(&files[BIBLE_PINS]).unwrap();
    let mut records: serde_json::Value = serde_json::from_slice(&files[INSTALL_RECORDS]).unwrap();
    let primary = &mut pins["languageSets"]["primary"];
    primary["gatewayLanguage"] = serde_json::json!({ "languageId": "ar", "owner": owner });
    for (repo, tag, slot) in HELPS {
        let from = super::common::repo_root()
            .join("fixtures/tc4/test-fixtures/resources")
            .join(format!("{repo}@{tag}"));
        let mut metadata: serde_json::Value =
            serde_json::from_slice(&std::fs::read(from.join("metadata.json")).unwrap()).unwrap();
        let dcs = metadata["identification"]["primary"]["dcs"]
            .as_object_mut()
            .unwrap();
        let identity = dcs.values().next().unwrap().clone();
        dcs.clear();
        dcs.insert(format!("{owner}/{repo}"), identity.clone());
        if let Some(direction) = direction {
            metadata["languages"][0]["scriptDirection"] = direction.into();
        }
        let flavor = &metadata["type"]["flavorType"];
        let pin = serde_json::json!({
            "repoPath": format!("git.door43.org/{owner}/{repo}"),
            "version": tag,
            "sha": identity["revision"],
            "flavor": format!("{}/{}", flavor["name"].as_str().unwrap(), flavor["flavor"]["name"].as_str().unwrap()),
        });
        let to = format!("repos/_local_/_sideloaded_/{repo}/");
        files.insert(
            format!("{to}metadata.json"),
            serde_json::to_vec_pretty(&metadata).unwrap(),
        );
        for entry in walk(&from.join("ingredients")) {
            let relative = entry.strip_prefix(&from).unwrap().to_str().unwrap();
            files.insert(format!("{to}{relative}"), std::fs::read(&entry).unwrap());
        }
        primary[slot] = pin.clone();
        records["installedResources"][format!("_local_/_sideloaded_/{repo}")] = pin;
    }
    files.insert(
        BIBLE_PINS.to_owned(),
        serde_json::to_vec_pretty(&pins).unwrap(),
    );
    files.insert(
        INSTALL_RECORDS.to_owned(),
        serde_json::to_vec_pretty(&records).unwrap(),
    );
    with_first_timothy(&mut files);
    ScenarioState::from_files(files).unwrap()
}

/// The project with a 1 Timothy of its own, where BSOJ's questions are: the sample's Titus
/// relabelled, listed in its metadata like its other books.
fn with_first_timothy(files: &mut std::collections::BTreeMap<String, Vec<u8>>) {
    let project = "repos/_local_/_local_/sample_burrito/";
    let titus =
        String::from_utf8(files[&format!("{project}ingredients/TIT.usfm")].clone()).unwrap();
    let book = titus.replacen("\\id TIT", "\\id 1TI", 1).into_bytes();
    let metadata_path = format!("{project}metadata.json");
    let mut metadata: serde_json::Value = serde_json::from_slice(&files[&metadata_path]).unwrap();
    metadata["ingredients"]["ingredients/1TI.usfm"] = serde_json::json!({
        "checksum": { "md5": tc_burrito::Md5::of(&book).to_hex() },
        "mimeType": "text/plain",
        "size": book.len(),
        "scope": { "1TI": [] },
    });
    metadata["type"]["flavorType"]["currentScope"]["1TI"] = serde_json::json!([]);
    files.insert(metadata_path, serde_json::to_vec_pretty(&metadata).unwrap());
    files.insert(format!("{project}ingredients/1TI.usfm"), book);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// The direction and language of a slot that loaded.
fn ready<T: std::fmt::Debug>(slot: &Slot<T>, name: &str) -> (Option<Direction>, Option<String>) {
    match slot {
        Slot::Ready(ready) => (ready.dir, ready.lang.clone()),
        other => panic!("{name}: {other:?}"),
    }
}

/// What each helps surface of Titus 1 reads in: the notes and words slots, a words article and
/// an academy article, and Check's first note and first word; and the questions slot of
/// chapter 1 of `questions`.
async fn surfaces(
    state: &ScenarioState,
    questions: Option<BookId>,
) -> Vec<(&'static str, Option<Direction>, Option<String>)> {
    let (_dir, t) = start_over(state).await;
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
    let mut out = Vec::new();
    out.push(("notes", ready(&passage.notes, "notes")));
    out.push(("words", ready(&passage.words, "words")));
    // BSOJ's questions are 1 Timothy's; en-pins holds no English ones.
    if let Some(book) = questions {
        let questions = questions_of(&t.app, &at, book).await;
        out.push(("questions", ready(&questions, "questions")));
    }
    let mut out: Vec<_> = out
        .into_iter()
        .map(|(name, (dir, lang))| (name, dir, lang))
        .collect();
    for (name, link) in [
        (
            "words article",
            ArticleLink::Words {
                category: Some("kt".into()),
                slug: "god".into(),
            },
        ),
        (
            "academy article",
            ArticleLink::Academy {
                slug: "figs-abstractnouns".into(),
            },
        ),
    ] {
        let article = ok(
            &t.app,
            &Article {
                at: at.clone(),
                book: BookId::Titus,
                link,
            },
        )
        .await;
        let ArticleView::Found { dir, lang, .. } = article else {
            panic!("{name}: missing");
        };
        out.push((name, Some(dir), lang));
    }
    for (name, tool) in [
        ("check note", Tool::TranslationNotes),
        ("check word", Tool::TranslationWords),
    ] {
        let view = first_check(&t.app, &at, tool).await;
        out.push((name, view.0, view.1));
    }
    out
}

async fn questions_of(app: &App, at: &Scope, book: BookId) -> Slot<QuestionCard> {
    let passage: PassageView = ok(
        app,
        &Passage {
            at: at.clone(),
            book,
            chapter: 1,
        },
    )
    .await;
    passage.questions
}

async fn first_check(app: &App, at: &Scope, tool: Tool) -> (Option<Direction>, Option<String>) {
    let list = CheckListRef {
        tool,
        unit: CheckUnit::Book(BookId::Titus),
    };
    let session = ok(
        app,
        &Open {
            at: at.clone(),
            list,
            since: None,
        },
    )
    .await;
    let RailRows::Full(rows) = &session.rows else {
        panic!("{:?}", session.rows);
    };
    let view = ok(
        app,
        &Item {
            at: at.clone(),
            list,
            index: rows[0].index,
        },
    )
    .await;
    (view.helps_dir, view.helps_lang)
}

fn expect(dir: Direction, lang: &str) -> Vec<(&'static str, Option<Direction>, Option<String>)> {
    [
        "notes",
        "words",
        "questions",
        "words article",
        "academy article",
        "check note",
        "check word",
    ]
    .into_iter()
    .map(|name| (name, Some(dir), Some(lang.to_owned())))
    .collect()
}

/// INV-HELPS-LANGUAGE: BSOJ's helps read right to left, in Arabic, from the package on disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bsoj_helps_read_right_to_left_in_arabic() {
    assert_eq!(
        surfaces(&arabic_helps("BSOJ"), Some(BookId::FirstTimothy)).await,
        expect(Direction::Rtl, "ar")
    );
}

/// The same package under an owner the registry lacks: its metadata alone says Arabic, right to
/// left.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_package_metadata_rules_where_the_registry_knows_no_gateway() {
    assert!(
        tc_resources::gateways::find("ar", "Unlisted").is_none(),
        "the registry must not know the owner"
    );
    assert_eq!(
        surfaces(&arabic_helps("Unlisted"), Some(BookId::FirstTimothy)).await,
        expect(Direction::Rtl, "ar")
    );
}

/// The metadata comes before the registry: BSOJ's helps with metadata that says left to right
/// read left to right, though the registry has the package right to left.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_package_metadata_comes_before_the_registry() {
    assert_eq!(
        tc_resources::gateways::find("ar", "BSOJ").map(|g| g.direction),
        Some(tc_resources::gateways::Direction::Rtl),
        "the registry must have BSOJ right to left"
    );
    assert_eq!(
        surfaces(
            &arabic_helps_stating("BSOJ", Some("ltr")),
            Some(BookId::FirstTimothy)
        )
        .await,
        expect(Direction::Ltr, "ar")
    );
}

/// The English helps read left to right, in English, as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn english_helps_read_left_to_right_in_english() {
    let mut expected = expect(Direction::Ltr, "en");
    expected.retain(|(name, ..)| *name != "questions");
    assert_eq!(surfaces(scenario("en-pins"), None).await, expected);
}

/// The text the Arabic surfaces show is BSOJ's: Arabic letters in the notes, the words cards,
/// the academy article and 1 Timothy's questions.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_arabic_surfaces_show_bsojs_text() {
    let (_dir, t) = start_over(&arabic_helps("BSOJ")).await;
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
    let Slot::Ready(notes) = &passage.notes else {
        panic!("notes");
    };
    assert!(
        notes
            .items
            .iter()
            .any(|n| n.note.iter().any(|b| arabic_letters(&format!("{b:?}")))),
        "the notes are BSOJ's"
    );
    let Slot::Ready(words) = &passage.words else {
        panic!("words");
    };
    assert!(
        words
            .items
            .iter()
            .any(|w| w.intro.iter().any(|b| arabic_letters(&format!("{b:?}")))),
        "the words cards show BSOJ's articles"
    );
    let Slot::Ready(questions) = questions_of(&t.app, &at, BookId::FirstTimothy).await else {
        panic!("questions");
    };
    assert!(
        questions
            .items
            .iter()
            .any(|q| arabic_letters(&q.question) && arabic_letters(&q.response)),
        "the questions are BSOJ's"
    );
    let ArticleView::Found { title, .. } = ok(
        &t.app,
        &Article {
            at,
            book: BookId::Titus,
            link: ArticleLink::Academy {
                slug: "figs-abstractnouns".into(),
            },
        },
    )
    .await
    else {
        panic!("the academy article");
    };
    assert!(arabic_letters(&title), "{title}");
}
