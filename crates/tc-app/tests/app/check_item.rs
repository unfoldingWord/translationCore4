//! The Check screen's item detail and marks (unit B5b) through `App::request`, on the parity
//! scenarios with their resources installed: what a check shows (the note, the panes, the draft
//! words, the decision), that reading writes nothing, and the marks on the real store and on
//! scripted outcomes.

use std::collections::BTreeSet;
use std::sync::Arc;

use proptest::prelude::*;
use tc_api::check::{
    CheckArticleRead, CheckItemView, CheckListRef, CheckSessionView, CheckSources, CheckUnit,
    Decide, DecideEdit, DecisionStatus, GatewayText, GatewayView, Item, Open, OriginalView,
    RailRow, RailRows, RailSince, Rows, RowsView, SimplifiedPane, Testament, Tool,
};
use tc_api::editor::{Draft, DraftField, SaveVerse};
use tc_api::helps::ArticleView;
use tc_api::ids::{Scope, WallMs};
use tc_api::model::selection::drag_range;
use tc_api::session::{DraftKind, Drafts, KeepDraft, OfferedDrafts};
use tc_api::write::Stored;
use tc_api::{ApiError, NotSaved, Reply};
use tc_app::App;
use tc_app::StoreChoice;
use tc_app::backend::memory::{MemoryBackend, Scripted};
use tc_app::backend::scenario::{ScenarioState, install_resources_into};
use tc_app::backend::scenario_store::ScenarioStore;
use tc_app::config::ProjectsFolder;
use tc_check::selection::{TargetText, from_indices, indices, target_words};
use tc_core::BookId;
use tc_store::FakePlatform;
use tc_store::fault::FaultFs;

use super::common::{Parts, TestApp, folder, open_progress, post, rid, tit};
use super::scenario::scenario;
use super::understand::{ok, opened, start, start_over};
use crate::store_world::{APP, backend_over};

fn list(tool: Tool) -> CheckListRef {
    CheckListRef {
        tool,
        unit: CheckUnit::Book(BookId::Titus),
    }
}

async fn session(app: &App, at: &Scope, tool: Tool) -> CheckSessionView {
    ok(
        app,
        &Open {
            at: at.clone(),
            list: list(tool),
            since: None,
        },
    )
    .await
}

fn rows(session: &CheckSessionView) -> &[RailRow] {
    match &session.rows {
        RailRows::Full(rows) => rows,
        other => panic!("{other:?}"),
    }
}

async fn item(app: &App, at: &Scope, tool: Tool, index: u32) -> CheckItemView {
    ok(
        app,
        &Item {
            at: at.clone(),
            list: list(tool),
            index,
        },
    )
    .await
}

fn the_first(rows: &[RailRow], title: &str) -> u32 {
    rows.iter()
        .find(|r| r.title.starts_with(title))
        .unwrap_or_else(|| panic!("no check titled {title}"))
        .index
}

/// `en-check-tn-session`: item 1 shows its quote as the ULT renders it, the note, the Academy
/// article, the Greek verse, the ULT verse with the quote's words lit, and the es-419 draft.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_note_shows_its_panes_its_article_and_the_draft_words() {
    let (_dir, t) = start("en-pins").await;
    let at = opened(&t.app).await.session.at;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(view.place.to_string(), "TIT 1:1");
    assert!(view.title.starts_with("for the faith of the chosen people"));
    let note: String = view.note.iter().map(|b| b.text()).collect();
    assert!(note.contains("abstract nouns"), "{note}");
    assert_eq!(view.article.title.as_deref(), Some("Abstract Nouns"));
    let CheckSources::Verse {
        original,
        gateway,
        simplified,
    } = &view.sources
    else {
        panic!("{:?}", view.sources);
    };
    match original {
        OriginalView::Ready {
            testament: Testament::Nt,
            verse: Some(verse),
        } => {
            assert!(verse.tokens.concat().starts_with("Παῦλος"), "{verse:?}");
            // Owner ruling Q39 (tC4 #840): the Greek row marks the note's quote.
            let marked: Vec<&str> = verse
                .lit
                .iter()
                .map(|&i| verse.tokens[i as usize].as_str())
                .collect();
            assert_eq!(
                marked,
                [
                    "κατὰ",
                    "πίστιν",
                    "ἐκλεκτῶν",
                    "Θεοῦ",
                    "καὶ",
                    "ἐπίγνωσιν",
                    "ἀληθείας"
                ]
            );
        }
        other => panic!("{other:?}"),
    }
    let GatewayView::Pane {
        pane,
        text: GatewayText::Verse { tokens, lit },
        ..
    } = gateway
    else {
        panic!("{gateway:?}");
    };
    assert_eq!(pane, "ult");
    let lit_words: String = lit.iter().map(|&i| tokens[i as usize].as_str()).collect();
    assert!(lit_words.starts_with("forthefaith"), "{lit_words}");
    // #996: the simplified Bible of the language sets (the English UST) is a source text of
    // its own, with the quote's words lit as in the literal text.
    let ust = simplified.as_ref().expect("the UST verse");
    assert_eq!(ust.repo, "en_ust");
    assert!(
        ust.tokens
            .concat()
            .starts_with("I, Paul, {write this letter to you, Titus."),
        "{ust:?}"
    );
    let ust_lit = simplified_lit(ust);
    assert!(ust_lit.starts_with("Godtoteachthepeople"), "{ust_lit}");
    assert_eq!(view.target.words[..3], ["Pablo", "siervo", "de"]);
    assert!(view.target.selected.is_empty());
    assert!(view.target.verse.is_some());
    assert_eq!(view.decision.value.status, None);
    assert!(view.notices.is_empty(), "{:?}", view.notices);
}

/// The words of the simplified card that render the check's quote, in verse order.
fn simplified_lit(pane: &SimplifiedPane) -> String {
    pane.lit
        .iter()
        .map(|&i| pane.tokens[i as usize].as_str())
        .collect()
}

const BIBLE_PINS: &str = "repos/_local_/_local_/sample_burrito/ingredients/checking/resources.json";
const INSTALL_RECORDS: &str = "client_settings/uw-tc4.json";

/// A package's fixture under a package's repository name (its own, or another's), as a
/// sideloaded burrito holding Titus. Renaming only the identity lets name-resolution tests
/// reuse real source text.
fn package_bible(
    fixture_repo: &str,
    tag: &str,
    repo: &str,
) -> (serde_json::Value, Vec<(String, Vec<u8>)>) {
    let dir = super::common::repo_root()
        .join("fixtures/tc4/test-fixtures/resources")
        .join(format!("{fixture_repo}@{tag}"));
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("metadata.json")).unwrap()).unwrap();
    let dcs = metadata["identification"]["primary"]["dcs"]
        .as_object_mut()
        .unwrap();
    let identity = dcs.values().next().unwrap().clone();
    let sha = identity["revision"].as_str().unwrap().to_owned();
    dcs.clear();
    dcs.insert(repo.to_owned(), identity);
    metadata["ingredients"]
        .as_object_mut()
        .unwrap()
        .retain(|path, _| path == "ingredients/TIT.usfm");
    let pin = serde_json::json!({
        "repoPath": format!("git.door43.org/{repo}"),
        "version": tag,
        "sha": sha,
        "flavor": "scripture/textTranslation",
    });
    let name = repo.split('/').next_back().unwrap();
    let folder = format!("repos/_local_/_sideloaded_/{name}/");
    let files = vec![
        (
            format!("{folder}metadata.json"),
            serde_json::to_vec_pretty(&metadata).unwrap(),
        ),
        (
            format!("{folder}ingredients/TIT.usfm"),
            std::fs::read(dir.join("TIT.usfm")).unwrap(),
        ),
    ];
    (pin, files)
}

/// Whether the Indonesian package's simplified Bible is on the computer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gst {
    Installed,
    /// Pinned by the project, and not on this computer.
    NotInstalled,
}

/// `en-pins` with the Bible project's checking language on the Indonesian package (bahtraku):
/// its only source pane is the literal Bible (`id_glt` v105), and its primary set pins the
/// simplified Bible (`id_gst` v16). No `ust` or `gst` pane is pinned. The fallback set stays
/// the English suite, whose simplified Bible (`en_ust`) is on the computer.
fn indonesian(gst: Gst) -> ScenarioState {
    let (glt_pin, glt_files) = package_bible("id_glt", "v105", "bahtraku/id_glt");
    let (gst_pin, gst_files) = package_bible("id_gst", "v16", "bahtraku/id_gst");
    let mut files = scenario("en-pins").files().clone();
    let json = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap();

    let mut pins = json(&files[BIBLE_PINS]);
    let primary = &mut pins["languageSets"]["primary"];
    primary["gatewayLanguage"] = serde_json::json!({ "languageId": "id", "owner": "bahtraku" });
    primary["simplifiedText"] = gst_pin.clone();
    let mut pane = glt_pin.clone();
    pane["id"] = "glt".into();
    pins["extraScripture"] = serde_json::json!([pane]);
    files.insert(
        BIBLE_PINS.to_owned(),
        serde_json::to_vec_pretty(&pins).unwrap(),
    );

    let mut records = json(&files[INSTALL_RECORDS]);
    records["installedResources"]["_local_/_sideloaded_/id_glt"] = glt_pin;
    files.extend(glt_files);
    if gst == Gst::Installed {
        records["installedResources"]["_local_/_sideloaded_/id_gst"] = gst_pin;
        files.extend(gst_files);
    }
    files.insert(
        INSTALL_RECORDS.to_owned(),
        serde_json::to_vec_pretty(&records).unwrap(),
    );
    ScenarioState::from_files(files).unwrap()
}

/// The sources of the first Titus 1:1 note of the Bible project of `state`: the Greek verse
/// and the literal Bible's (the `glt` pane), which every Indonesian state shows, and the
/// simplified Bible's.
async fn first_note_sources(state: &ScenarioState) -> (Vec<String>, Option<SimplifiedPane>) {
    let (_dir, t) = start_over(state).await;
    let at = opened(&t.app).await.session.at;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let view = item(&t.app, &at, Tool::TranslationNotes, rows(&open)[0].index).await;
    assert_eq!(view.place.to_string(), "TIT 1:1");
    let CheckSources::Verse {
        original,
        gateway,
        simplified,
    } = view.sources
    else {
        panic!("{:?}", view.sources);
    };
    assert!(
        matches!(original, OriginalView::Ready { verse: Some(_), .. }),
        "{original:?}"
    );
    let GatewayView::Pane {
        pane,
        text: GatewayText::Verse { tokens, .. },
        ..
    } = gateway
    else {
        panic!("{gateway:?}");
    };
    assert_eq!(pane, "glt");
    (tokens, simplified.map(|s| *s))
}

/// #996 (J4): on the Indonesian package, a check shows the package's simplified Bible (GST)
/// beside the Greek and the literal Bible (GLT), though the project pins no `gst` pane.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_shows_the_packages_simplified_bible_without_a_pane_for_it() {
    let (glt, simplified) = first_note_sources(&indonesian(Gst::Installed)).await;
    assert!(glt.concat().starts_with("Paulus, pelayan Allah"), "{glt:?}");
    let gst = simplified.expect("the GST verse");
    assert_eq!(gst.repo, "id_gst");
    assert!(
        gst.tokens
            .concat()
            .starts_with("Aku, Paulus, menulis surat ini kepadamu, Titus."),
        "{gst:?}"
    );
    let gst_lit = simplified_lit(&gst);
    assert!(gst_lit.starts_with("Allahtelahmengutusaku"), "{gst_lit}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_shows_the_packages_registry_named_simplified_bible() {
    // The installed text is the existing Indonesian fixture under BSOJ's repository name:
    // this proves name resolution without pretending to be a real Arabic rig run.
    let mut files = indonesian(Gst::Installed).files().clone();
    let (pin, text) = package_bible("id_gst", "v16", "BSOJ/ar_arst");
    let mut pins: serde_json::Value = serde_json::from_slice(&files[BIBLE_PINS]).unwrap();
    pins["languageSets"]["primary"]["gatewayLanguage"] =
        serde_json::json!({ "languageId": "ar", "owner": "BSOJ" });
    pins["languageSets"]["primary"]["simplifiedText"] = pin.clone();
    files.insert(BIBLE_PINS.into(), serde_json::to_vec_pretty(&pins).unwrap());
    let mut records: serde_json::Value = serde_json::from_slice(&files[INSTALL_RECORDS]).unwrap();
    records["installedResources"]["_local_/_sideloaded_/ar_arst"] = pin;
    files.insert(
        INSTALL_RECORDS.into(),
        serde_json::to_vec_pretty(&records).unwrap(),
    );
    files.extend(text);
    let state = ScenarioState::from_files(files).unwrap();
    let (_, simplified) = first_note_sources(&state).await;
    let actual =
        simplified.expect("INV-GATEWAY-BIBLE-NAMED: Check must show BSOJ's simplified Bible");
    assert_eq!(actual.repo, "ar_arst");
    let (_, expected) = first_note_sources(&indonesian(Gst::Installed)).await;
    assert_eq!(actual.tokens, expected.unwrap().tokens);
}

/// #996: when the package's simplified Bible has no text for the book (it is not on this
/// computer, or does not hold the book), the language sets answer with the fallback set's,
/// the English UST. That is another package's text: the compare card stays as it was, the
/// Greek and the literal Bible, with no simplified card.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_shows_no_simplified_bible_of_another_package() {
    let (_, simplified) = first_note_sources(&indonesian(Gst::NotInstalled)).await;
    assert_eq!(simplified, None);
}

/// The Indonesian state with the literal Bible's metadata giving `abbreviation` in place of
/// its own (`GLT`), or none.
fn indonesian_named(abbreviation: Option<&str>) -> ScenarioState {
    let mut files = indonesian(Gst::Installed).files().clone();
    let path = "repos/_local_/_sideloaded_/id_glt/metadata.json";
    let mut metadata: serde_json::Value = serde_json::from_slice(&files[path]).unwrap();
    metadata["identification"]["abbreviation"] = match abbreviation {
        Some(a) => serde_json::json!({ "en": a }),
        None => serde_json::Value::Null,
    };
    files.insert(
        path.to_owned(),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    );
    ScenarioState::from_files(files).unwrap()
}

/// The Indonesian state with the literal Bible's `languages` entry replaced by `language`, its
/// package's gateway named `gateway` (`languageId`, `owner`).
fn indonesian_in(language: serde_json::Value, gateway: (&str, &str)) -> ScenarioState {
    let mut files = indonesian(Gst::Installed).files().clone();
    let path = "repos/_local_/_sideloaded_/id_glt/metadata.json";
    let mut metadata: serde_json::Value = serde_json::from_slice(&files[path]).unwrap();
    metadata["languages"] = serde_json::json!([language]);
    files.insert(
        path.to_owned(),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    );
    let mut pins: serde_json::Value = serde_json::from_slice(&files[BIBLE_PINS]).unwrap();
    pins["languageSets"]["primary"]["gatewayLanguage"] =
        serde_json::json!({ "languageId": gateway.0, "owner": gateway.1 });
    files.insert(
        BIBLE_PINS.to_owned(),
        serde_json::to_vec_pretty(&pins).unwrap(),
    );
    ScenarioState::from_files(files).unwrap()
}

/// #1137 (J2, J5, J16): a gateway Bible pane reads in its own direction and language: the
/// ones its metadata states, else its package's (the helps' rule). (A Bible with no metadata and
/// the English text of a book the pane lacks: `understand.rs`'s unit test, since a sideloaded
/// Bible is a burrito export, which always has metadata.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gateway_bible_pane_reads_in_its_own_direction() {
    use tc_api::shown::Direction;
    let stated = serde_json::json!({ "tag": "id", "scriptDirection": "rtl" });
    let unstated = serde_json::json!({ "tag": "id" });
    for (language, gateway, expected) in [
        (stated, ("id", "bahtraku"), (Direction::Rtl, "id")),
        (unstated.clone(), ("ar", "BSOJ"), (Direction::Rtl, "id")),
        (unstated, ("id", "bahtraku"), (Direction::Ltr, "id")),
    ] {
        let (_dir, t) = start_over(&indonesian_in(language.clone(), gateway)).await;
        let at = opened(&t.app).await.session.at;
        let sources = ok(
            &t.app,
            &tc_api::editor::Sources {
                at: at.clone(),
                book: BookId::Titus,
                chapter: 1,
            },
        )
        .await;
        let panes: Vec<_> = sources
            .panes
            .iter()
            .map(|p| (p.id.as_str(), p.dir, p.lang.as_deref()))
            .collect();
        assert_eq!(
            panes,
            [("glt", expected.0, Some(expected.1))],
            "{language} in {gateway:?}"
        );
        let tc_api::align::Opened::Ready(aligner) = ok(
            &t.app,
            &tc_api::align::Open {
                at: at.clone(),
                request: rid(46),
                book: BookId::Titus,
                verse: Some(tc_api::align::OpenVerse {
                    chapter: 1,
                    verse: 1,
                }),
            },
        )
        .await
        else {
            panic!("the aligner opens on Titus 1:1");
        };
        let lens = aligner.gateway.expect("the gateway lens on Titus 1:1");
        assert_eq!(
            (lens.dir, lens.lang.as_deref()),
            (expected.0, Some(expected.1)),
            "Align: {language} in {gateway:?}"
        );
    }
}

/// `en-pins` with the Bible project's checking language on BSOJ's Arabic package: its literal
/// Bible (`ar_avd` v6.9) as the only source pane and its simplified Bible (`ar_arst` v4.9) in
/// the primary set, the real Titus of both. The helps stay the English fallback's. With
/// `literal` false, the literal Bible is pinned and not on this computer.
fn arabic(literal: bool) -> ScenarioState {
    arabic_holding(literal, "TIT")
}

/// The package's Titus slice relabelled as `book`: the metadata's ingredient and scope and the
/// file's name, so the package holds `book` and not Titus.
fn holding(
    book: &str,
    (pin, files): (serde_json::Value, Vec<(String, Vec<u8>)>),
) -> (serde_json::Value, Vec<(String, Vec<u8>)>) {
    let files = files
        .into_iter()
        .map(|(path, bytes)| {
            if let Some(folder) = path.strip_suffix("ingredients/TIT.usfm") {
                (format!("{folder}ingredients/{book}.usfm"), bytes)
            } else {
                let mut metadata: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let ingredients = metadata["ingredients"].as_object_mut().unwrap();
                let mut ingredient = ingredients.remove("ingredients/TIT.usfm").unwrap();
                ingredient["scope"] = serde_json::json!({ book: [] });
                ingredients.insert(format!("ingredients/{book}.usfm"), ingredient);
                (path, serde_json::to_vec_pretty(&metadata).unwrap())
            }
        })
        .collect();
    (pin, files)
}

/// BSOJ's package as the primary gateway, its two Bibles holding `book` alone.
fn arabic_holding(literal: bool, book: &str) -> ScenarioState {
    let (avd_pin, avd_files) = holding(book, package_bible("ar_avd", "v6.9", "BSOJ/ar_avd"));
    let (arst_pin, arst_files) = holding(book, package_bible("ar_arst", "v4.9", "BSOJ/ar_arst"));
    let mut files = scenario("en-pins").files().clone();
    let mut pins: serde_json::Value = serde_json::from_slice(&files[BIBLE_PINS]).unwrap();
    let primary = &mut pins["languageSets"]["primary"];
    primary["gatewayLanguage"] = serde_json::json!({ "languageId": "ar", "owner": "BSOJ" });
    primary["simplifiedText"] = arst_pin.clone();
    let mut pane = avd_pin.clone();
    pane["id"] = "glt".into();
    pins["extraScripture"] = serde_json::json!([pane]);
    files.insert(
        BIBLE_PINS.to_owned(),
        serde_json::to_vec_pretty(&pins).unwrap(),
    );
    let mut records: serde_json::Value = serde_json::from_slice(&files[INSTALL_RECORDS]).unwrap();
    if literal {
        records["installedResources"]["_local_/_sideloaded_/ar_avd"] = avd_pin;
        files.extend(avd_files);
    }
    records["installedResources"]["_local_/_sideloaded_/ar_arst"] = arst_pin;
    files.insert(
        INSTALL_RECORDS.to_owned(),
        serde_json::to_vec_pretty(&records).unwrap(),
    );
    files.extend(arst_files);
    ScenarioState::from_files(files).unwrap()
}

/// The language of each Translation Notes check's heading in Titus, by the script of its words:
/// `ar` for Arabic letters, `el` for Greek ones.
async fn heading_languages(app: &App, at: &Scope) -> Vec<(String, Option<String>, &'static str)> {
    let arabic_letter = |s: &str| s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
    let greek_letter = |s: &str| {
        s.chars().any(|c| {
            ('\u{0370}'..='\u{03FF}').contains(&c) || ('\u{1F00}'..='\u{1FFF}').contains(&c)
        })
    };
    let session = session(app, at, Tool::TranslationNotes).await;
    let mut out = Vec::new();
    for row in rows(&session) {
        let view = item(app, at, Tool::TranslationNotes, row.index).await;
        let script = if arabic_letter(&view.title) {
            "ar"
        } else if greek_letter(&view.title) {
            "el"
        } else {
            "other"
        };
        out.push((view.title, view.title_lang, script));
    }
    out
}

/// #1139 (J4): a check's heading is in the language of its words. On BSOJ's Arabic package,
/// the literal Bible's words render every Titus note's quote: each heading is Arabic. With
/// that Bible not on the computer, no words render them: each heading is the original quote,
/// in Greek.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_checks_heading_is_in_the_language_of_its_words() {
    for (literal, expected) in [(true, "ar"), (false, "el")] {
        let (_dir, t) = start_over(&arabic(literal)).await;
        let at = opened(&t.app).await.session.at;
        let headings = heading_languages(&t.app, &at).await;
        assert!(!headings.is_empty());
        for (title, lang, script) in &headings {
            assert_eq!(
                (lang.as_deref(), *script),
                (Some(expected), expected),
                "{title} (literal Bible on the computer: {literal})"
            );
        }
    }
}

/// #1139 (J2, J4): on BSOJ's Arabic package, the helps' simplified Bible and Check's gateway
/// and simplified cards come with the text's direction and language.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn helps_and_check_texts_carry_the_direction_and_language_of_their_bible() {
    use tc_api::shown::Direction;
    let (_dir, t) = start_over(&arabic(true)).await;
    let at = opened(&t.app).await.session.at;
    let passage = ok(
        &t.app,
        &tc_api::helps::Passage {
            at: at.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let tc_api::helps::Slot::Ready(simplified) = &passage.simplified else {
        panic!("{:?}", passage.simplified);
    };
    assert_eq!(
        (simplified.dir, passage.simplified_lang.as_deref()),
        (Some(Direction::Rtl), Some("ar")),
        "the helps' simplified Bible"
    );

    let view = item(&t.app, &at, Tool::TranslationNotes, 0).await;
    let CheckSources::Verse {
        gateway,
        simplified,
        ..
    } = &view.sources
    else {
        panic!("{:?}", view.sources);
    };
    let GatewayView::Pane { dir, lang, .. } = gateway else {
        panic!("{gateway:?}");
    };
    assert_eq!(
        (*dir, lang.as_deref()),
        (Direction::Rtl, Some("ar")),
        "the gateway card"
    );
    let simplified = simplified.as_ref().expect("the simplified card");
    assert_eq!(
        (simplified.dir, simplified.lang.as_deref()),
        (Direction::Rtl, Some("ar")),
        "the simplified card"
    );
}

/// #1045 (J2, J4, J5): a source Bible is named by the abbreviation in its metadata wherever the
/// app showed GLT or GST: Translate's pane, the Check cards, the helps' simplified tab and
/// Align. The pane keeps its id (`glt`). A Bible whose metadata gives none has none, and each
/// screen names it as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_bible_is_named_by_the_abbreviation_in_its_metadata() {
    for (given, expected) in [(Some("TPL"), Some("TPL")), (None, None)] {
        let (_dir, t) = start_over(&indonesian_named(given)).await;
        let at = opened(&t.app).await.session.at;
        let expected = expected.map(str::to_owned);

        let sources = ok(
            &t.app,
            &tc_api::editor::Sources {
                at: at.clone(),
                book: BookId::Titus,
                chapter: 1,
            },
        )
        .await;
        let panes: Vec<_> = sources
            .panes
            .iter()
            .map(|p| (p.id.as_str(), p.abbreviation.clone()))
            .collect();
        // Its full name, which names it under Translate's tabs, comes from the same metadata.
        assert_eq!(
            sources.panes[0].title.as_deref(),
            Some("BAHTRAKU Teks Literal")
        );
        assert_eq!(
            panes,
            [("glt", expected.clone())],
            "#1045: the pane is named by its metadata"
        );

        let open = session(&t.app, &at, Tool::TranslationNotes).await;
        let view = item(&t.app, &at, Tool::TranslationNotes, rows(&open)[0].index).await;
        let CheckSources::Verse {
            gateway,
            simplified,
            ..
        } = view.sources
        else {
            panic!("{:?}", view.sources);
        };
        let GatewayView::Pane {
            pane, abbreviation, ..
        } = gateway
        else {
            panic!("{gateway:?}");
        };
        assert_eq!((pane.as_str(), abbreviation), ("glt", expected.clone()));
        let gst = simplified.expect("the GST verse");
        assert_eq!(gst.abbreviation.as_deref(), Some("GST"));

        let passage = ok(
            &t.app,
            &tc_api::helps::Passage {
                at: at.clone(),
                book: BookId::Titus,
                chapter: 1,
            },
        )
        .await;
        assert_eq!(passage.simplified_pin.as_deref(), Some("id_gst"));
        assert_eq!(passage.simplified_abbreviation.as_deref(), Some("GST"));

        let tc_api::align::Opened::Ready(aligner) = ok(
            &t.app,
            &tc_api::align::Open {
                at: at.clone(),
                request: rid(45),
                book: BookId::Titus,
                verse: Some(tc_api::align::OpenVerse {
                    chapter: 1,
                    verse: 1,
                }),
            },
        )
        .await
        else {
            panic!("the aligner opens on Titus 1:1");
        };
        assert_eq!(aligner.gateway_pane.as_deref(), Some("glt"));
        assert_eq!(aligner.gateway_abbreviation, expected);
    }
}

/// `en-check-tw-article`: a decided word check shows its selected word, and its article is
/// read from the resource the list derives from.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_decided_word_check_marks_its_selected_word_and_serves_its_article() {
    let (_dir, t) = start("en-pins").await;
    let at = opened(&t.app).await.session.at;
    let open = session(&t.app, &at, Tool::TranslationWords).await;
    let decided = rows(&open)
        .iter()
        .find(|r| r.title == "of God" && r.flags.decided)
        .expect("the decided “of God”")
        .index;
    let view = item(&t.app, &at, Tool::TranslationWords, decided).await;
    assert_eq!(view.decision.value.status, Some(DecisionStatus::Valid));
    let words: Vec<&str> = view
        .target
        .selected
        .iter()
        .map(|&i| view.target.words[i as usize].as_str())
        .collect();
    assert_eq!(words, ["Dios"]);
    assert_eq!(view.article.title.as_deref(), Some("God"));
    let article = ok(
        &t.app,
        &CheckArticleRead {
            at,
            list: list(Tool::TranslationWords),
            index: decided,
        },
    )
    .await;
    let ArticleView::Found { title, blocks, .. } = article else {
        panic!("{article:?}");
    };
    assert_eq!(title, "God");
    assert!(blocks.len() > 5);
}

/// tC4 #619: the Check drawer draws the blocks the helps panel draws: `check/article` answers
/// what `helps/article` answers for the same link, and the check's own title names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_checks_article_is_the_helps_blocks() {
    let (_dir, t) = start("en-pins").await;
    let at = opened(&t.app).await.session.at;
    for (tool, title) in [
        (Tool::TranslationNotes, "Abstract Nouns"),
        (Tool::TranslationWords, "Paul, Saul"),
    ] {
        let open = session(&t.app, &at, tool).await;
        let first = rows(&open)[0].index;
        let view = item(&t.app, &at, tool, first).await;
        let read = ok(
            &t.app,
            &CheckArticleRead {
                at: at.clone(),
                list: list(tool),
                index: first,
            },
        )
        .await;
        let helps = ok(
            &t.app,
            &tc_api::helps::Article {
                at: at.clone(),
                book: BookId::Titus,
                link: view.article.link.clone(),
            },
        )
        .await;
        assert_eq!(read, helps);
        let ArticleView::Found {
            title: found,
            path,
            blocks,
            ..
        } = read
        else {
            panic!("{read:?}");
        };
        assert_eq!(found, title);
        assert_eq!(view.article.title.as_deref(), Some(title));
        assert!(!path.is_empty() && !blocks.is_empty());
        let text: String = blocks.iter().map(|b| b.text()).collect();
        assert!(
            !text.contains("__") && !text.contains("\n>"),
            "no raw marks: {text:.80}"
        );
    }
}

/// tC4 #501: showing every check of a list writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn showing_checks_writes_nothing() {
    let state = scenario("en-pins");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let backend = Arc::new(backend);
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let store = backend.clone();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(store);
    })
    .await;
    let at = opened(&t.app).await.session.at;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    for row in rows(&open).iter().take(30) {
        item(&t.app, &at, Tool::TranslationNotes, row.index).await;
    }
    assert!(backend.submitted(&folder("sample_burrito")).is_empty());
}

/// A check the list does not have is a bad request, never another check.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_index_past_the_list_is_refused() {
    let (_dir, t) = start("en-pins").await;
    let at = opened(&t.app).await.session.at;
    let reply = t
        .app
        .request(&Item {
            at,
            list: list(Tool::TranslationNotes),
            index: 9_999,
        })
        .await
        .unwrap();
    assert!(
        matches!(reply, Reply::Err(ApiError::BadRequest { .. })),
        "{reply:?}"
    );
}

// ---- marks, on the real store ---------------------------------------------------------------

const SAMPLE: &str = "sample_burrito";

/// The app over the `en-pins` scenario written through tc-store, with its resources installed.
async fn on_the_store() -> (tempfile::TempDir, TestApp, FaultFs) {
    let fs = FaultFs::new();
    let (backend, watch) = backend_over(&fs, APP, FakePlatform::default(), Arc::default());
    let (store, _) = ScenarioStore::write(backend, scenario("en-pins")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(
        &dir.path().join("app-data"),
        &scenario("en-pins").resources().unwrap(),
    )
    .unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let mut t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects.clone());
        deps.store = StoreChoice::Given(Arc::new(store));
    })
    .await;
    t.watch = Some(watch);
    (dir, t, fs)
}

async fn open_on_store(t: &TestApp) -> Scope {
    t.app
        .sessions()
        .open_screen(&folder(SAMPLE), open_progress())
        .await
        .unwrap()
        .at
}

fn decide(at: &Scope, request: u8, view: &CheckItemView, edit: DecideEdit) -> Decide {
    Decide {
        at: at.clone(),
        request: rid(request),
        list: list(Tool::TranslationNotes),
        place: view.place.clone(),
        check_id: view.check_id.clone(),
        decision: view.decision.token.clone(),
        verse: view.target.verse.clone(),
        edit,
    }
}

/// Mark valid with two tapped words stores them; the rail's row and the progress follow, and
/// the item read again shows the words, the status and the new tokens.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mark_valid_stores_the_tapped_words_and_the_rail_follows() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let tapped: Vec<u32> = vec![11, 12, 13];
    let ack = post(
        &t.app,
        &decide(
            &at,
            1,
            &view,
            DecideEdit::Valid {
                words: tapped.clone(),
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    assert_eq!(ack.rows.len(), 1, "the check's row");
    assert!(ack.rows[0].row.flags.decided);
    assert_eq!(ack.rows[0].row.index, first);
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(now.decision.value.status, Some(DecisionStatus::Valid));
    assert_eq!(now.target.selected, tapped);
    assert_ne!(now.decision.token, view.decision.token, "a new version");
    let after = session(&t.app, &at, Tool::TranslationNotes).await;
    assert_eq!(after.progress.decided, open.progress.decided + 1);
}

/// Mark valid with no word is "nothing to select"; Invalid clears the words; To do keeps the
/// status apart from the words, as tC4's buttons do.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_triage_buttons_follow_tc4s_rules() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let read = || item(&t.app, &at, Tool::TranslationNotes, first);
    let view = read().await;
    post(
        &t.app,
        &decide(&at, 2, &view, DecideEdit::Valid { words: vec![] }),
    )
    .await
    .unwrap();
    let valid = read().await;
    assert_eq!(valid.decision.value.status, Some(DecisionStatus::Valid));
    assert!(valid.decision.value.nothing_to_select);
    assert!(valid.target.selected.is_empty());
    post(&t.app, &decide(&at, 3, &valid, DecideEdit::Invalid))
        .await
        .unwrap();
    let invalid = read().await;
    assert_eq!(invalid.decision.value.status, Some(DecisionStatus::Invalid));
    assert!(!invalid.decision.value.nothing_to_select);
    post(&t.app, &decide(&at, 4, &invalid, DecideEdit::Todo))
        .await
        .unwrap();
    assert_eq!(
        read().await.decision.value.status,
        Some(DecisionStatus::Todo)
    );
}

/// #853: the words changed after a mark, so the mark no longer says what the screen shows. The
/// check goes back to no decision and is counted as not done; its comment and bookmark stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unmark_takes_a_marked_check_back_to_no_decision_and_keeps_its_comment_and_bookmark() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let read = || item(&t.app, &at, Tool::TranslationNotes, first);
    let mut request = 100;
    let mut act = async |edit: DecideEdit| {
        request += 1;
        post(&t.app, &decide(&at, request, &read().await, edit))
            .await
            .unwrap()
    };
    act(DecideEdit::Comment {
        text: "ask Pablo".into(),
    })
    .await;
    act(DecideEdit::Bookmark { on: true }).await;
    for mark in [
        DecideEdit::Valid {
            words: vec![11, 12],
        },
        DecideEdit::Valid { words: vec![] },
        DecideEdit::Invalid,
        DecideEdit::Todo,
    ] {
        act(mark.clone()).await;
        assert!(read().await.decision.value.status.is_some(), "{mark:?}");
        let ack = act(DecideEdit::Unmark).await;
        assert_eq!(ack.stored, Stored::Written, "{mark:?}");
        assert!(!ack.rows[0].row.flags.decided, "{mark:?}");
        let now = read().await;
        assert_eq!(now.decision.value.status, None, "{mark:?}");
        assert!(!now.decision.value.nothing_to_select, "{mark:?}");
        assert!(now.target.selected.is_empty(), "{mark:?}");
        assert_eq!(now.decision.value.comment.as_deref(), Some("ask Pablo"));
        assert!(now.decision.value.bookmarked);
        let after = session(&t.app, &at, Tool::TranslationNotes).await;
        assert_eq!(after.progress.decided, open.progress.decided, "{mark:?}");
        assert_eq!(act(DecideEdit::Unmark).await.stored, Stored::Unchanged);
    }
}

/// Words tapped on a check nobody has decided send the same unmark: it records nothing, so a
/// tap is never a change in the project's history.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unmark_of_a_check_with_no_decision_records_nothing() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let ack = post(&t.app, &decide(&at, 120, &view, DecideEdit::Unmark))
        .await
        .unwrap();
    assert_eq!(ack.stored, Stored::Unchanged);
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(now.decision.token, view.decision.token, "no new version");
    assert_eq!(now.decision.value, view.decision.value);
    let after = session(&t.app, &at, Tool::TranslationNotes).await;
    assert_eq!(after.progress.decided, open.progress.decided);
}

/// The server's half of `check_comment_saved_on_leaving_the_item` (the journey in
/// `parity/app/journeys/check-detail.test.mjs` types a comment, goes to the next check and finds
/// it stored on the first): a comment saved with the token of the item shown comes back with the
/// item, a bookmark and the comment change nothing of the decision, and an empty comment removes
/// it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_comment_and_a_bookmark_leave_the_decision_as_it_was() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    post(
        &t.app,
        &decide(&at, 5, &view, DecideEdit::Valid { words: vec![0] }),
    )
    .await
    .unwrap();
    let valid = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let ack = post(
        &t.app,
        &decide(
            &at,
            6,
            &valid,
            DecideEdit::Comment {
                text: "ask Pablo".into(),
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(ack.saved[0].text, "ask Pablo");
    let commented = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        commented.decision.value.comment.as_deref(),
        Some("ask Pablo")
    );
    assert_eq!(commented.decision.value.status, Some(DecisionStatus::Valid));
    assert_eq!(commented.target.selected, [0]);
    post(
        &t.app,
        &decide(&at, 7, &commented, DecideEdit::Bookmark { on: true }),
    )
    .await
    .unwrap();
    let marked = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert!(marked.decision.value.bookmarked);
    assert_eq!(marked.decision.value.comment.as_deref(), Some("ask Pablo"));
    post(
        &t.app,
        &decide(
            &at,
            8,
            &marked,
            DecideEdit::Comment {
                text: String::new(),
            },
        ),
    )
    .await
    .unwrap();
    let cleared = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(cleared.decision.value.comment, None);
    assert!(cleared.decision.value.bookmarked);
    // A bookmark or a comment is not a decision: progress is what the one valid mark made.
    let after = session(&t.app, &at, Tool::TranslationNotes).await;
    assert_eq!(after.progress.decided, open.progress.decided + 1);
}

/// The verse changed after the detail showed it: the words the person tapped are not those
/// words any more, so the mark is refused and nothing is written on the wrong text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn words_tapped_on_a_verse_that_changed_are_not_saved() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let minted = t
        .app
        .sessions()
        .reader(&at)
        .unwrap()
        .read()
        .mint(&tit(1, 1), None)
        .unwrap();
    post(
        &t.app,
        &SaveVerse {
            at: at.clone(),
            request: rid(9),
            shown: tc_app::wire::token::shown(&minted).unwrap(),
            words: "Otras palabras del todo.".into(),
        },
    )
    .await
    .unwrap();
    let reply = t
        .app
        .request(&decide(
            &at,
            10,
            &view,
            DecideEdit::Valid { words: vec![0, 1] },
        ))
        .await
        .unwrap();
    assert!(
        matches!(reply, Reply::Err(ApiError::NotSaved(NotSaved::LookAgain))),
        "{reply:?}"
    );
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(now.decision.value.status, None, "nothing was recorded");
}

/// H12 ("poetry - yes, everywhere"): a verse whose words start on a `\q1` line after its
/// `\v` marker is drafted in Check as on Home. Check shows its words, and a mark on them is
/// saved, so the store and the fold read it as Check does. tC4 4.0 leaves such a verse out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verse_on_poetry_lines_is_drafted_in_check_and_its_mark_is_saved() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let verse = view.target.verse.clone().expect("the verse is drafted");
    save_verse(
        &t,
        &at,
        12,
        &verse,
        "\n\\q1 Pablo, siervo de Dios,\n\\q2 para la fe de los escogidos de Dios.",
    )
    .await;
    let poem = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        poem.target.words.first().map(String::as_str),
        Some("Pablo"),
        "Check shows the poem's words: {:?}",
        poem.target
    );
    assert!(poem.target.verse.is_some(), "the verse is drafted");
    let ack = post(
        &t.app,
        &decide(&at, 13, &poem, DecideEdit::Valid { words: vec![0] }),
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(now.decision.value.status, Some(DecisionStatus::Valid));
    assert_eq!(now.target.selected, vec![0]);
    assert!(!now.decision.value.invalidated, "{:?}", now.decision.value);
}

/// A mark for a check the list no longer has at that place is `LookAgain`, not another check.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mark_for_another_check_is_look_again() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let mut mark = decide(&at, 11, &view, DecideEdit::Todo);
    mark.check_id = "zzzz".into();
    let reply = t.app.request(&mark).await.unwrap();
    assert!(
        matches!(reply, Reply::Err(ApiError::NotSaved(NotSaved::LookAgain))),
        "{reply:?}"
    );
}

// ---- the check comment's server draft (C4, A-10) --------------------------------------------

/// Waits until the draft writer has put every typed draft in the project's file. A draft is
/// best effort (STORAGE §5.14) and its reply comes before the write, so a crash right after
/// typing may lose it; these tests mean a draft that reached the file before the app ended.
fn drafts_written(t: &TestApp, at: &Scope) {
    let session = t.app.sessions().reader(at).unwrap();
    tokio::task::block_in_place(|| session.handle().wait_idle());
}

/// The next launch over the files an ended app left: a new app on `fs`'s crash image, with the
/// same app data (the installed resources).
async fn relaunch(dir: &tempfile::TempDir, fs: &FaultFs) -> TestApp {
    let (backend, watch) = backend_over(
        &fs.crash(false),
        APP,
        FakePlatform::default(),
        Arc::default(),
    );
    let projects = dir.path().join("projects");
    let mut t = TestApp::start_with(dir.path(), &Parts::new(), |config, deps| {
        config.projects = ProjectsFolder::Given(projects.clone());
        deps.store = StoreChoice::Given(Arc::new(backend));
    })
    .await;
    t.watch = Some(watch);
    t
}

/// A check comment's draft, as the comment editor sends it between saves (`editor/draft`).
fn comment_draft(t: &TestApp, at: &Scope, over: &tc_api::ShownToken, text: &str) -> Draft {
    Draft {
        at: at.clone(),
        request: rid(40),
        instance: t.app.instance(),
        field: DraftField::CheckComment,
        shown: vec![over.clone()],
        text: text.to_owned(),
        changed: WallMs(1_792_000_000_000),
    }
}

async fn offers(t: &TestApp, at: &Scope, request: u8) -> OfferedDrafts {
    post(
        &t.app,
        &Drafts {
            at: at.clone(),
            request: rid(request),
            buffered: Vec::new(),
            mirror: false,
        },
    )
    .await
    .unwrap()
}

/// RT-10, Q-25: the checker marks a check valid, types a comment and the app ends before the
/// comment is saved (a crash, a power cut, a kill). The next open offers the comment, and
/// *Keep* stores it on the decision the person made, beside the mark, with no conflict
/// against the person's own mark.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_comment_typed_before_the_app_ended_is_offered_and_kept_beside_the_mark() {
    let (dir, t, fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let ack = post(
        &t.app,
        &decide(&at, 1, &view, DecideEdit::Valid { words: vec![0] }),
    )
    .await
    .unwrap();
    let marked = ack.tokens[0].token.clone();
    post(
        &t.app,
        &comment_draft(&t, &at, &marked, "ask Pablo about faith"),
    )
    .await
    .unwrap();
    drafts_written(&t, &at);
    drop(t);

    let t = relaunch(&dir, &fs).await;
    let at = open_on_store(&t).await;
    let offered = offers(&t, &at, 41).await;
    let offer = offered
        .offers
        .iter()
        .find(|o| o.kind == DraftKind::CheckComment)
        .unwrap_or_else(|| panic!("the comment is offered: {offered:?}"));
    assert_eq!(offer.text, "ask Pablo about faith");
    assert_eq!(offer.place.as_str(), "TIT 1:1");
    let kept = post(
        &t.app,
        &KeepDraft {
            at: at.clone(),
            request: rid(42),
            kind: offer.kind,
            shown: offer.shown.clone(),
            text: offer.text.clone(),
            discard: offer.settles.stored.clone(),
        },
    )
    .await
    .unwrap();
    assert!(kept.new_conflicts.is_empty(), "{kept:?}");
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        now.decision.value.comment.as_deref(),
        Some("ask Pablo about faith")
    );
    assert_eq!(now.decision.value.status, Some(DecisionStatus::Valid));
    assert_eq!(now.target.selected, [0]);
    let again = offers(&t, &at, 43).await;
    assert!(
        again.offers.is_empty(),
        "answered once: {again:?} after {offered:?}"
    );
}

/// The other order: the checker types a comment, then bookmarks the check, and the app ends
/// a while later, before the comment is saved. The bookmark saves no comment, so the comment's
/// draft outlives it; the next open offers the comment and *Keep* stores it beside the mark and
/// the bookmark, with no conflict.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_comment_typed_before_a_bookmark_outlives_it_and_is_kept_beside_it() {
    let (dir, t, fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    post(
        &t.app,
        &decide(&at, 1, &view, DecideEdit::Valid { words: vec![0] }),
    )
    .await
    .unwrap();
    let marked = item(&t.app, &at, Tool::TranslationNotes, first).await;
    post(
        &t.app,
        &comment_draft(&t, &at, &marked.decision.token, "ask Pablo about faith"),
    )
    .await
    .unwrap();
    post(
        &t.app,
        &decide(&at, 2, &marked, DecideEdit::Bookmark { on: true }),
    )
    .await
    .unwrap();
    // Past the draft file's next write.
    drafts_written(&t, &at);
    drop(t);

    let t = relaunch(&dir, &fs).await;
    let at = open_on_store(&t).await;
    let offered = offers(&t, &at, 41).await;
    let offer = offered
        .offers
        .iter()
        .find(|o| o.kind == DraftKind::CheckComment)
        .unwrap_or_else(|| panic!("the comment is offered: {offered:?}"));
    assert_eq!(offer.text, "ask Pablo about faith");
    let kept = post(
        &t.app,
        &KeepDraft {
            at: at.clone(),
            request: rid(42),
            kind: offer.kind,
            shown: offer.shown.clone(),
            text: offer.text.clone(),
            discard: offer.settles.stored.clone(),
        },
    )
    .await
    .unwrap();
    assert!(kept.new_conflicts.is_empty(), "{kept:?}");
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        now.decision.value.comment.as_deref(),
        Some("ask Pablo about faith")
    );
    assert_eq!(now.decision.value.status, Some(DecisionStatus::Valid));
    assert!(now.decision.value.bookmarked);
    assert_eq!(now.decision.marker, None, "no conflict");
    assert!(offers(&t, &at, 43).await.offers.is_empty(), "answered once");
}

/// A comment typed on a check not marked yet, and the app ended before it was saved: *Keep*
/// stores it as the check's first decision, as Done would have, with no conflict, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_comment_typed_on_an_undecided_check_is_kept_as_its_first_decision() {
    let (dir, t, fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(view.decision.value.status, None);
    post(
        &t.app,
        &comment_draft(&t, &at, &view.decision.token, "ask Pablo about faith"),
    )
    .await
    .unwrap();
    drafts_written(&t, &at);
    drop(t);

    let t = relaunch(&dir, &fs).await;
    let at = open_on_store(&t).await;
    let offered = offers(&t, &at, 41).await;
    let offer = offered
        .offers
        .iter()
        .find(|o| o.kind == DraftKind::CheckComment)
        .unwrap_or_else(|| panic!("the comment is offered: {offered:?}"));
    let kept = post(
        &t.app,
        &KeepDraft {
            at: at.clone(),
            request: rid(42),
            kind: offer.kind,
            shown: offer.shown.clone(),
            text: offer.text.clone(),
            discard: offer.settles.stored.clone(),
        },
    )
    .await
    .unwrap();
    assert!(kept.new_conflicts.is_empty(), "{kept:?}");
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        now.decision.value.comment.as_deref(),
        Some("ask Pablo about faith")
    );
    assert_eq!(now.decision.value.status, None, "a comment is not a mark");
    assert_eq!(now.decision.marker, None);
    let after = session(&t.app, &at, Tool::TranslationNotes).await;
    assert_eq!(after.progress.decided, open.progress.decided);
    assert!(offers(&t, &at, 43).await.offers.is_empty(), "answered once");
}

/// A comment typed on a check not marked yet, then a mark, and the app ended before the page
/// drafted the comment again over the mark: the offer still names the check with no decision,
/// and *Keep* stores the comment beside the person's own mark, with no conflict, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_comment_typed_before_the_first_mark_is_kept_beside_it() {
    let (dir, t, fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(view.decision.value.status, None);
    post(
        &t.app,
        &comment_draft(&t, &at, &view.decision.token, "ask Pablo about faith"),
    )
    .await
    .unwrap();
    post(
        &t.app,
        &decide(&at, 1, &view, DecideEdit::Valid { words: vec![0] }),
    )
    .await
    .unwrap();
    drafts_written(&t, &at);
    drop(t);

    let t = relaunch(&dir, &fs).await;
    let at = open_on_store(&t).await;
    let offered = offers(&t, &at, 41).await;
    let offer = offered
        .offers
        .iter()
        .find(|o| o.kind == DraftKind::CheckComment)
        .unwrap_or_else(|| panic!("the comment is offered: {offered:?}"));
    let kept = post(
        &t.app,
        &KeepDraft {
            at: at.clone(),
            request: rid(42),
            kind: offer.kind,
            shown: offer.shown.clone(),
            text: offer.text.clone(),
            discard: offer.settles.stored.clone(),
        },
    )
    .await
    .unwrap();
    assert!(kept.new_conflicts.is_empty(), "{kept:?}");
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(
        now.decision.value.comment.as_deref(),
        Some("ask Pablo about faith")
    );
    assert_eq!(now.decision.value.status, Some(DecisionStatus::Valid));
    assert_eq!(now.decision.marker, None, "no conflict");
    let after = session(&t.app, &at, Tool::TranslationNotes).await;
    let row = &rows(&after)[first as usize];
    assert!(row.flags.commented, "{row:?}");
    assert_eq!(row.marker, None);
    assert!(offers(&t, &at, 43).await.offers.is_empty(), "answered once");
}

/// A comment whose save landed leaves no draft behind: the next open after the app ended
/// offers nothing, so a saved comment is never asked about again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_saved_check_comment_leaves_no_draft_to_offer() {
    let (dir, t, fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    post(
        &t.app,
        &comment_draft(&t, &at, &view.decision.token, "ask Pablo"),
    )
    .await
    .unwrap();
    post(
        &t.app,
        &decide(
            &at,
            2,
            &view,
            DecideEdit::Comment {
                text: "ask Pablo".into(),
            },
        ),
    )
    .await
    .unwrap();
    drop(t);

    let t = relaunch(&dir, &fs).await;
    let at = open_on_store(&t).await;
    assert!(offers(&t, &at, 41).await.offers.is_empty());
    let now = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert_eq!(now.decision.value.comment.as_deref(), Some("ask Pablo"));
}

/// A check comment's draft names its decision's record; any other token is refused, as for
/// every editor draft.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_comment_draft_over_another_record_is_refused() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    let verse = view.target.verse.clone().expect("the verse is drafted");
    let reply = t
        .app
        .request(&comment_draft(&t, &at, &verse, "on the verse"))
        .await
        .unwrap();
    assert!(
        matches!(reply, Reply::Err(ApiError::NotSaved(NotSaved::BadToken))),
        "{reply:?}"
    );
}

// ---- re-assessment after changes (C4) --------------------------------------------------------

/// The rail a page holds: the first open's rows, patched with each `check/rows { since }`.
struct HeldRail {
    tool: Tool,
    rows: Vec<RailRow>,
    since: RailSince,
}

impl HeldRail {
    async fn open(app: &App, at: &Scope, tool: Tool) -> HeldRail {
        let view = session(app, at, tool).await;
        HeldRail {
            tool,
            rows: rows(&view).to_vec(),
            since: RailSince {
                session: view.session,
                view: view.view,
            },
        }
    }

    /// What the page asks after a `Changed` that names the list.
    async fn refresh(&mut self, app: &App, at: &Scope) {
        match ok(
            app,
            &Rows {
                at: at.clone(),
                list: list(self.tool),
                since: self.since,
            },
        )
        .await
        {
            RowsView::Changed { view, rows, .. } => {
                assert!(tc_api::model::rail::patch(&mut self.rows, &rows));
                self.since.view = view;
            }
            RowsView::Reopen => panic!("the list was not derived again"),
        }
    }

    fn by_index(&self) -> std::collections::BTreeMap<u32, RailRow> {
        self.rows.iter().map(|r| (r.index, r.clone())).collect()
    }
}

/// The rails of both tools as a fresh open of the project derives and assesses them.
async fn fresh_rails(t: &TestApp, at: &Scope) -> (Scope, Vec<HeldRail>) {
    t.app.sessions().leave_screen(at).unwrap();
    t.app.sessions().settled(&folder(SAMPLE)).await;
    let at = open_on_store(t).await;
    let mut rails = Vec::new();
    for tool in [Tool::TranslationNotes, Tool::TranslationWords] {
        rails.push(HeldRail::open(&t.app, &at, tool).await);
    }
    (at, rails)
}

/// A verse saved with other words, as Translate saves it.
async fn save_verse(t: &TestApp, at: &Scope, request: u8, verse: &tc_api::ShownToken, words: &str) {
    post(
        &t.app,
        &SaveVerse {
            at: at.clone(),
            request: rid(request),
            shown: verse.clone(),
            words: words.to_owned(),
        },
    )
    .await
    .unwrap();
}

/// PERF:79-80, AD17: a mark re-assesses its own check and a verse edit the decided checks of
/// its chapter, and the rails the page holds, patched row by row, equal the rails a fresh open
/// derives and assesses: no row is left stale and none changes that should not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn marks_and_verse_edits_reassess_what_they_reach_and_the_rails_equal_a_fresh_open() {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let mut notes = HeldRail::open(&t.app, &at, Tool::TranslationNotes).await;
    let mut words = HeldRail::open(&t.app, &at, Tool::TranslationWords).await;
    let first = the_first(&notes.rows, "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;

    let before = t.app.counters();
    post(
        &t.app,
        &decide(
            &at,
            20,
            &view,
            DecideEdit::Valid {
                words: vec![11, 12],
            },
        ),
    )
    .await
    .unwrap();
    notes.refresh(&t.app, &at).await;
    let spent = t.app.counters().since(&before);
    assert_eq!(spent.checks_assessed, 1, "the mark's own check: {spent:?}");
    assert_eq!(spent.items_derived, 0);
    assert_eq!(spent.rows_serialized, 2, "the Ack's row and the refresh's");

    // More marks in the chapter: a comment, a bookmark, Invalid and To do on others.
    let undecided: Vec<u32> = notes
        .rows
        .iter()
        .filter(|r| !r.flags.decided && r.index != first)
        .map(|r| r.index)
        .take(3)
        .collect();
    let edits = [
        DecideEdit::Invalid,
        DecideEdit::Todo,
        DecideEdit::Comment {
            text: "ask Pablo".into(),
        },
    ];
    for (n, (index, edit)) in undecided.iter().zip(edits).enumerate() {
        let view = item(&t.app, &at, Tool::TranslationNotes, *index).await;
        post(&t.app, &decide(&at, 21 + n as u8, &view, edit))
            .await
            .unwrap();
        notes.refresh(&t.app, &at).await;
    }
    let marked = item(&t.app, &at, Tool::TranslationNotes, first).await;
    post(
        &t.app,
        &decide(&at, 25, &marked, DecideEdit::Bookmark { on: true }),
    )
    .await
    .unwrap();

    // The verse the first mark selected words in loses them: its decided checks are
    // re-assessed, and the mark shows invalidated.
    let verse = marked.target.verse.clone().expect("the verse is drafted");
    let before = t.app.counters();
    save_verse(&t, &at, 26, &verse, "Pablo, siervo de Dios.").await;
    notes.refresh(&t.app, &at).await;
    words.refresh(&t.app, &at).await;
    let spent = t.app.counters().since(&before);
    assert_eq!(spent.items_derived, 0);
    assert!(
        spent.checks_assessed > 0 && spent.checks_assessed < 100,
        "the decided checks of chapter 1 of both tools: {spent:?}"
    );
    let invalidated = item(&t.app, &at, Tool::TranslationNotes, first).await;
    assert!(invalidated.decision.value.invalidated);

    let (_, fresh) = fresh_rails(&t, &at).await;
    assert_eq!(notes.by_index(), fresh[0].by_index());
    assert_eq!(words.by_index(), fresh[1].by_index());
}

/// One act of a generated checking session.
#[derive(Debug, Clone)]
enum Act {
    /// A mark, a comment or a bookmark on the check at `pick` of a tool's rail.
    Mark { notes: bool, pick: usize, edit: u8 },
    /// The verse of the check at `pick` saved with other words, keeping or dropping the words
    /// the decisions there selected.
    Verse {
        notes: bool,
        pick: usize,
        keep: bool,
    },
    /// The page asks for the rows changed since its view.
    Refresh,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (any::<bool>(), 0usize..400, 0u8..6).prop_map(|(notes, pick, edit)| Act::Mark {
            notes,
            pick,
            edit
        }),
        (any::<bool>(), 0usize..400, any::<bool>()).prop_map(|(notes, pick, keep)| Act::Verse {
            notes,
            pick,
            keep
        }),
        Just(Act::Refresh),
    ]
}

async fn play(acts: Vec<Act>) {
    let (_dir, t, _fs) = on_the_store().await;
    let at = open_on_store(&t).await;
    let mut rails = vec![
        HeldRail::open(&t.app, &at, Tool::TranslationNotes).await,
        HeldRail::open(&t.app, &at, Tool::TranslationWords).await,
    ];
    for (n, act) in acts.into_iter().enumerate() {
        let request = 60 + n as u8;
        match act {
            Act::Mark { notes, pick, edit } => {
                let rail = &rails[usize::from(!notes)];
                let index = rail.rows[pick % rail.rows.len()].index;
                let view = ok(
                    &t.app,
                    &Item {
                        at: at.clone(),
                        list: list(rail.tool),
                        index,
                    },
                )
                .await;
                let edit = match edit {
                    0 => DecideEdit::Valid {
                        words: (!view.target.words.is_empty())
                            .then_some(0)
                            .into_iter()
                            .collect(),
                    },
                    1 => DecideEdit::Invalid,
                    2 => DecideEdit::Todo,
                    3 => DecideEdit::Comment {
                        text: format!("note {n}"),
                    },
                    4 => DecideEdit::Bookmark {
                        on: !view.decision.value.bookmarked,
                    },
                    _ => DecideEdit::Valid { words: vec![] },
                };
                let mut mark = decide(&at, request, &view, edit);
                mark.list = list(rail.tool);
                post(&t.app, &mark).await.unwrap();
            }
            Act::Verse { notes, pick, keep } => {
                let rail = &rails[usize::from(!notes)];
                let index = rail.rows[pick % rail.rows.len()].index;
                let view = ok(
                    &t.app,
                    &Item {
                        at: at.clone(),
                        list: list(rail.tool),
                        index,
                    },
                )
                .await;
                let Some(verse) = view.target.verse.clone() else {
                    continue;
                };
                let words = if keep {
                    format!("{} y más", view.target.words.join(" "))
                } else {
                    "Otras palabras del todo.".to_owned()
                };
                save_verse(&t, &at, request, &verse, &words).await;
            }
            Act::Refresh => {
                for rail in &mut rails {
                    rail.refresh(&t.app, &at).await;
                }
            }
        }
    }
    for rail in &mut rails {
        rail.refresh(&t.app, &at).await;
    }
    let (_, fresh) = fresh_rails(&t, &at).await;
    for (held, fresh) in rails.iter().zip(&fresh) {
        assert_eq!(held.by_index(), fresh.by_index(), "{:?}", held.tool);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// AD17 with C4's re-assessment: whatever marks, comments, bookmarks and verse edits come in
    /// whatever order, with the page asking for the changed rows at any point, the rails it holds
    /// equal the rails a fresh open derives and assesses.
    #[test]
    fn held_rails_equal_a_fresh_open_after_any_session(acts in proptest::collection::vec(act(), 1..10)) {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
            .block_on(play(acts));
    }
}

// ---- marks, on scripted outcomes ----------------------------------------------------------

/// A disk that refuses the write: the mark says so, keeps nothing, and the item reads as it
/// did (AD6's scripted outcome).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mark_the_disk_refuses_is_not_saved_and_changes_nothing() {
    let state = scenario("en-pins");
    let (backend, _) = MemoryBackend::from_scenario(state).unwrap();
    let backend = Arc::new(backend);
    let dir = tempfile::tempdir().unwrap();
    install_resources_into(&dir.path().join("app-data"), &state.resources().unwrap()).unwrap();
    let store = backend.clone();
    let t = TestApp::start_with(dir.path(), &Parts::new(), |_, deps| {
        deps.store = StoreChoice::Given(store);
    })
    .await;
    let at = opened(&t.app).await.session.at;
    let open = session(&t.app, &at, Tool::TranslationNotes).await;
    let first = the_first(rows(&open), "for the faith of the chosen people of God");
    let view = item(&t.app, &at, Tool::TranslationNotes, first).await;
    backend
        .script(
            &folder(SAMPLE),
            Scripted::NotWritten("the disk is full".into()),
        )
        .unwrap();
    let reply = t
        .app
        .request(&decide(
            &at,
            12,
            &view,
            DecideEdit::Comment {
                text: "kept in the editor".into(),
            },
        ))
        .await
        .unwrap();
    assert!(
        matches!(reply, Reply::Err(ApiError::NotSaved(NotSaved::Disk(_)))),
        "{reply:?}"
    );
    assert_eq!(item(&t.app, &at, Tool::TranslationNotes, first).await, view);
    // The write was scripted to succeed once: the same request goes through.
    backend.script(&folder(SAMPLE), Scripted::Written).unwrap();
    let ack = post(
        &t.app,
        &decide(
            &at,
            13,
            &view,
            DecideEdit::Comment {
                text: "kept in the editor".into(),
            },
        ),
    )
    .await
    .unwrap();
    assert_eq!(ack.stored, Stored::Written);
}

// ---- the selection a drag makes, held to the server's ---------------------------------------

proptest! {
    /// `drag_range` against `tc_check::selection::from_indices`: whatever words a press and a
    /// drag select, the server records exactly those words, whole, and reads the same indices
    /// back (#737).
    #[test]
    fn a_drag_selects_whole_words_and_mark_valid_saves_them(
        base in proptest::collection::btree_set(0u32..16, 0..4),
        from in 0u32..16,
        to in 0u32..16,
    ) {
        const VERSE: &str = "Pablo siervo de Dios y apóstol de Jesucristo, según la fe de los escogidos de Dios";
        let words = target_words(VERSE);
        prop_assert_eq!(words.len(), 16);
        let picked = drag_range(&base, from, to);
        let expected: BTreeSet<u32> = base
            .iter()
            .copied()
            .chain(from.min(to)..=from.max(to))
            .collect();
        prop_assert_eq!(&picked, &expected);
        let chosen: Vec<usize> = picked.iter().map(|&i| i as usize).collect();
        let text = TargetText::new(VERSE.to_owned());
        let selections = from_indices(&text, &chosen).unwrap();
        prop_assert_eq!(selections.len(), picked.len());
        let read: BTreeSet<u32> = indices(VERSE, &selections).into_iter().map(|i| i as u32).collect();
        prop_assert_eq!(read, picked);
    }
}

/// en-pins with Translation Notes for Jonah: v86's `JON.tsv` stands in for v91's, its checksum
/// and size recorded in the installed metadata. No English literal Bible holds Jonah here, so no
/// gateway words render a note's quote.
fn with_jonah_notes() -> ScenarioState {
    const NOTES: &str = "repos/_local_/_sideloaded_/en_tn/";
    let bytes = std::fs::read(
        super::common::repo_root().join("fixtures/tc4/test-fixtures/resources/en_tn@v86/JON.tsv"),
    )
    .unwrap();
    let mut files = scenario("en-pins").files().clone();
    let metadata_path = format!("{NOTES}metadata.json");
    let mut metadata: serde_json::Value = serde_json::from_slice(&files[&metadata_path]).unwrap();
    let ingredient = &mut metadata["ingredients"]["ingredients/JON.tsv"];
    ingredient["checksum"]["md5"] = tc_core::Md5::of(&bytes).to_hex().into();
    ingredient["size"] = bytes.len().into();
    files.insert(metadata_path, serde_json::to_vec_pretty(&metadata).unwrap());
    files.insert(format!("{NOTES}ingredients/JON.tsv"), bytes);
    ScenarioState::from_files(files).unwrap()
}

/// #1139 (J4): with no gateway words to render a quote, an Old Testament check's heading is the
/// original quote, in Hebrew, and comes as `hbo`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_heading_of_the_original_quote_is_hebrew_in_an_old_testament_book() {
    let hebrew_letter = |s: &str| s.chars().any(|c| ('\u{0590}'..='\u{05FF}').contains(&c));
    let (_dir, t) = start_over(&with_jonah_notes()).await;
    let at = opened(&t.app).await.session.at;
    let list = CheckListRef {
        tool: Tool::TranslationNotes,
        unit: CheckUnit::Book(BookId::Jonah),
    };
    let session: CheckSessionView = ok(
        &t.app,
        &Open {
            at: at.clone(),
            list,
            since: None,
        },
    )
    .await;
    assert!(!rows(&session).is_empty());
    for row in rows(&session) {
        let view: CheckItemView = ok(
            &t.app,
            &Item {
                at: at.clone(),
                list,
                index: row.index,
            },
        )
        .await;
        assert!(hebrew_letter(&view.title), "{}", view.title);
        assert_eq!(view.title_lang.as_deref(), Some("hbo"), "{}", view.title);
    }
}

/// #1139 (J2, J4) with #1048: on a book BSOJ's package lacks, the helps' simplified Bible,
/// Check's gateway card and its heading show the English Bible, and read as English.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_book_the_package_lacks_reads_its_english_fallback_as_english() {
    use tc_api::shown::Direction;
    let (dir, t) = start_over(&arabic_holding(true, "JON")).await;
    // The English literal Bible a gateway pane falls back to is the installer's (#1048).
    let store = tc_resources::ResourceStore::open(
        dir.path().join("app-data").join(tc_app::RESOURCES_FOLDER),
    )
    .unwrap();
    let (english_literal, _) = tc_resources::suite::english_bibles();
    // The bundle holds one export of each release, its version in the file's name.
    let export = std::fs::read_dir(super::common::repo_root().join("bundle/en"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("en_ult_") && name.ends_with(".sb.zip"))
        })
        .unwrap();
    let zip = std::fs::read(export).unwrap();
    tc_resources::install_dcs_zip(&store, english_literal, &zip, 1 << 30).unwrap();
    let at = opened(&t.app).await.session.at;
    let passage = ok(
        &t.app,
        &tc_api::helps::Passage {
            at: at.clone(),
            book: BookId::Titus,
            chapter: 1,
        },
    )
    .await;
    let tc_api::helps::Slot::Ready(simplified) = &passage.simplified else {
        panic!("{:?}", passage.simplified);
    };
    assert_eq!(
        (
            simplified.dir,
            passage.simplified_lang.as_deref(),
            passage.simplified_pin.as_deref()
        ),
        (Some(Direction::Ltr), Some("en"), Some("en_ust")),
        "the helps' simplified Bible"
    );

    let session = session(&t.app, &at, Tool::TranslationNotes).await;
    assert!(!rows(&session).is_empty());
    for row in rows(&session) {
        let view = item(&t.app, &at, Tool::TranslationNotes, row.index).await;
        let CheckSources::Verse {
            gateway,
            simplified,
            ..
        } = &view.sources
        else {
            panic!("{:?}", view.sources);
        };
        let GatewayView::Pane { dir, lang, .. } = gateway else {
            panic!("{gateway:?}");
        };
        assert_eq!(
            (*dir, lang.as_deref()),
            (Direction::Ltr, Some("en")),
            "the gateway card"
        );
        // Check's simplified card shows only the package's own simplified Bible: on this book
        // there is none to show.
        assert!(simplified.is_none(), "the simplified card: {simplified:?}");
        assert_eq!(view.title_lang.as_deref(), Some("en"), "{}", view.title);
    }
}
