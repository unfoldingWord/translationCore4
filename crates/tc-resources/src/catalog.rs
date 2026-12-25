//! The kept list of Door43 source-text versions and their books (epic #1017, issue #1224).
//!
//! Pure domain types, boundary classification, merging, ordering, and Door43 catalog fetching.
//! Persistence lives in `tc-app::catalog` (`catalog.json` in app data, never in a project).
//!
//! - [`VersionBooks`] and [`BookFit`] make reporting an unknown version as having zero books
//!   unrepresentable (`INV-UNKNOWN-IS-NOT-MISSING`).
//! - [`RefreshScope`] encodes the exact moments and history depth that may ask Door43
//!   (`INV-VERSIONS-ASKED-ONLY-WHEN-TOLD`).
//! - Unknown top-level JSON fields in [`CatalogList`] are kept across rewrites so #1119 can
//!   store gateway languages in the same file.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use tc_core::BookId;
use tc_door43::{
    AccountName, CatalogEntry, CatalogQuery, CatalogRef, Door43Client, Door43Error, GitOid,
    RepoRef, Stage, TagName,
};

use crate::gateways::{self, StoredGateway};
use crate::pin::{BookCoverage, ResourcePin};
use crate::sets::ProjectPins;
use crate::updates::{LatestReleases, ReleaseInfo};

/// Current format version of `catalog.json`.
pub const CATALOG_SCHEMA_VERSION: u32 = 1;

/// Suffixes that mark a gateway-language package repository (as opposed to original-language
/// texts like `ugnt`/`uhb` or lexicons like `ugl`/`uhal`).
///
/// The first suffix that matches wins, so `obs-tn` must come before `tn`: otherwise
/// `pt-br_obs-tn` reads as language `pt-br_obs`.
const GATEWAY_SUFFIXES: &[&str] = &[
    "obs-tn", "obs-twl", "obs-tq", "tn", "tw", "twl", "ta", "tq", "ult", "glt", "ust", "gst", "obs",
];

/// Suffixes of repositories that are never divided by Bible book.
const NON_BOOK_SUFFIXES: &[&str] = &["_tw", "_ta", "_obs", "_ugl", "_uhl", "_uhal"];

/// Suffixes of lexicon repositories, which are not gateway-language packages.
const LEXICON_SUFFIXES: &[&str] = &["_ugl", "_uhl", "_uhal"];

/// Error returned when parsing a persisted `catalog.json` file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogFormatError {
    #[error("catalog file is not valid JSON: {0}")]
    Json(String),
    #[error("catalog file is not a JSON object")]
    NotObject,
    #[error("unsupported catalog schema version {0}")]
    UnsupportedVersion(u32),
    #[error("catalog entry {repo} is invalid: {reason}")]
    InvalidEntry { repo: String, reason: String },
}

/// Which Bible books one released version of a repository contains.
///
/// `Books` is always non-empty; an empty or missing book list on a book-scoped repository
/// reads as [`VersionBooks::Unknown`], never as an empty set (`INV-UNKNOWN-IS-NOT-MISSING`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionBooks {
    Books(BTreeSet<BookId>),
    /// Resources not divided by Bible book (translationWords, translationAcademy, OBS, etc.).
    NotBookScoped,
    Unknown,
}

impl VersionBooks {
    /// Constructs [`VersionBooks::Books`] if non-empty, otherwise [`VersionBooks::Unknown`].
    #[must_use]
    pub fn books(items: impl IntoIterator<Item = BookId>) -> Self {
        let set: BTreeSet<BookId> = items.into_iter().collect();
        if set.is_empty() {
            Self::Unknown
        } else {
            Self::Books(set)
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
enum WireVersionBooks {
    Books(Vec<BookId>),
    NotBookScoped,
    Unknown,
}

impl Serialize for VersionBooks {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let wire = match self {
            Self::Books(set) if !set.is_empty() => {
                WireVersionBooks::Books(set.iter().copied().collect())
            }
            Self::Books(_) | Self::Unknown => WireVersionBooks::Unknown,
            Self::NotBookScoped => WireVersionBooks::NotBookScoped,
        };
        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for VersionBooks {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match WireVersionBooks::deserialize(deserializer)? {
            WireVersionBooks::Books(list) => Ok(Self::books(list)),
            WireVersionBooks::NotBookScoped => Ok(Self::NotBookScoped),
            WireVersionBooks::Unknown => Ok(Self::Unknown),
        }
    }
}

/// Whether a repository is not divided by Bible book, judging from its name, subject, and
/// flavor.
#[must_use]
pub fn is_not_book_scoped_repo(name: &str, subject: &str, flavor: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if NON_BOOK_SUFFIXES.iter().any(|s| lower.ends_with(s)) || lower.contains("_obs-") {
        return true;
    }
    let flavor_lower = flavor.to_ascii_lowercase();
    if matches!(
        flavor_lower.as_str(),
        "x-obsimages"
            | "x-lexicon"
            | "textstories"
            | "x-peripheralarticles"
            | "peripheral/x-peripheralarticles"
            | "gloss/textstories"
    ) || flavor_lower.ends_with("/x-obsimages")
        || flavor_lower.ends_with("/x-lexicon")
        || flavor_lower.ends_with("/x-peripheralarticles")
    {
        return true;
    }
    let subject_lower = subject.to_ascii_lowercase();
    matches!(
        subject_lower.as_str(),
        "translation words" | "translation academy" | "open bible stories"
    ) || subject_lower.starts_with("tsv obs")
        || subject_lower.starts_with("obs ")
}

/// Classifies the books reported by a Door43 catalog entry at the boundary.
#[must_use]
pub fn version_books_of(entry: &CatalogEntry) -> VersionBooks {
    if is_not_book_scoped_repo(entry.repo.name.as_str(), &entry.subject, &entry.flavor) {
        return VersionBooks::NotBookScoped;
    }
    if entry.books.is_empty() {
        return VersionBooks::Unknown;
    }
    let parsed: BTreeSet<BookId> = entry
        .books
        .iter()
        .filter_map(|code| code.parse::<BookId>().ok())
        .collect();
    if parsed.is_empty() {
        // Catalog lists non-book identifiers such as ["bible"] or ["intro", "process", ...].
        VersionBooks::NotBookScoped
    } else {
        VersionBooks::Books(parsed)
    }
}

/// One released production version of a Door43 repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogVersion {
    pub tag: TagName,
    pub sha: GitOid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
    pub books: VersionBooks,
}

/// Every cached released production version of one Door43 repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoCatalog {
    pub repo: RepoRef,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub flavor: String,
    /// Sorted newest-first (`released` descending, then `tag` descending, then `sha` ascending).
    #[serde(default)]
    pub versions: Vec<CatalogVersion>,
}

impl RepoCatalog {
    /// The newest known production release for this repository.
    #[must_use]
    pub fn latest(&self) -> Option<&CatalogVersion> {
        self.versions.first()
    }

    fn sort_and_dedup(&mut self) {
        self.versions.sort_by(|a, b| {
            b.released
                .as_deref()
                .unwrap_or("")
                .cmp(a.released.as_deref().unwrap_or(""))
                .then_with(|| b.tag.as_str().cmp(a.tag.as_str()))
                .then_with(|| a.sha.cmp(&b.sha))
        });
        let mut seen = BTreeSet::new();
        self.versions.retain(|v| seen.insert(v.tag.clone()));
    }
}

/// The computer-wide kept list of Door43 source-text versions and gateway languages
/// (`catalog.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogList {
    repos: BTreeMap<RepoRef, RepoCatalog>,
    /// Refreshed gateway languages discovered from Door43 (#1119). `None` until the first
    /// gateway refresh runs; older `catalog.json` files without this key parse cleanly.
    gateways: Option<Vec<StoredGateway>>,
    /// Top-level fields this version does not know, kept unchanged on rewrite.
    extra: Map<String, Value>,
}

impl Default for CatalogList {
    fn default() -> Self {
        Self::new()
    }
}

impl CatalogList {
    #[must_use]
    pub fn new() -> Self {
        Self {
            repos: BTreeMap::new(),
            gateways: None,
            extra: Map::new(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.repos.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.repos.is_empty()
    }

    #[must_use]
    pub fn get(&self, repo: &RepoRef) -> Option<&RepoCatalog> {
        self.repos.get(repo)
    }

    /// The last refreshed list of gateway languages from Door43, if any.
    #[must_use]
    pub fn gateways(&self) -> Option<&[StoredGateway]> {
        self.gateways.as_deref()
    }

    /// Replaces the refreshed gateway language list with `fresh`, keeping metadata for any
    /// previously refreshed gateway whose lowercase `(language, owner)` key is in
    /// `installed_keys` even when Door43 no longer lists it (#1119).
    pub fn replace_gateways(
        &mut self,
        fresh: Vec<StoredGateway>,
        installed_keys: &BTreeSet<(String, String)>,
    ) {
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut merged = Vec::with_capacity(fresh.len());
        for entry in fresh {
            if seen.insert(entry.key_lower()) {
                merged.push(entry);
            }
        }
        if let Some(previous) = &self.gateways {
            for entry in previous {
                let key = entry.key_lower();
                if installed_keys.contains(&key) && seen.insert(key) {
                    merged.push(entry.clone());
                }
            }
        }
        merged.sort_by_key(StoredGateway::key_lower);
        self.gateways = Some(merged);
    }

    /// Parses `catalog.json` from disk bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CatalogFormatError> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|e| CatalogFormatError::Json(e.to_string()))?;
        let Value::Object(mut obj) = value else {
            return Err(CatalogFormatError::NotObject);
        };
        let version = obj
            .remove("schemaVersion")
            .and_then(|v| v.as_u64())
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(CatalogFormatError::UnsupportedVersion(0))?;
        if version != CATALOG_SCHEMA_VERSION {
            return Err(CatalogFormatError::UnsupportedVersion(version));
        }
        let repos_value = obj
            .remove("repos")
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let raw_repos: Vec<RepoCatalog> =
            serde_json::from_value(repos_value).map_err(|e| CatalogFormatError::InvalidEntry {
                repo: "repos".to_owned(),
                reason: e.to_string(),
            })?;
        let mut repos = BTreeMap::new();
        for mut repo_cat in raw_repos {
            repo_cat.sort_and_dedup();
            repos.insert(repo_cat.repo.clone(), repo_cat);
        }
        let gateways = match obj.remove("gateways") {
            None | Some(Value::Null) => None,
            Some(value) => Some(serde_json::from_value::<Vec<StoredGateway>>(value).map_err(
                |e| CatalogFormatError::InvalidEntry {
                    repo: "gateways".to_owned(),
                    reason: e.to_string(),
                },
            )?),
        };
        Ok(Self {
            repos,
            gateways,
            extra: obj,
        })
    }

    /// Serializes this list to compact JSON with a trailing newline.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut obj = Map::new();
        obj.insert(
            "schemaVersion".to_owned(),
            Value::from(CATALOG_SCHEMA_VERSION),
        );
        let repos: Vec<&RepoCatalog> = self.repos.values().collect();
        obj.insert(
            "repos".to_owned(),
            serde_json::to_value(repos).unwrap_or_else(|_| Value::Array(Vec::new())),
        );
        if let Some(ref gateways) = self.gateways {
            obj.insert(
                "gateways".to_owned(),
                serde_json::to_value(gateways).unwrap_or_else(|_| Value::Array(Vec::new())),
            );
        }
        for (k, v) in &self.extra {
            obj.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut bytes = serde_json::to_vec(&Value::Object(obj)).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }

    /// Merges newest-only catalog entries without dropping previously cached older releases.
    pub fn merge_latest(&mut self, entries: &[CatalogEntry]) {
        for entry in entries {
            if !is_prod_tag(entry) {
                continue;
            }
            let Some(version) = catalog_version_of(entry) else {
                continue;
            };
            let repo_cat = self
                .repos
                .entry(entry.repo.clone())
                .or_insert_with(|| RepoCatalog {
                    repo: entry.repo.clone(),
                    language: entry.language.clone(),
                    title: entry.title.clone(),
                    subject: entry.subject.clone(),
                    flavor: entry.flavor.clone(),
                    versions: Vec::new(),
                });
            update_repo_metadata(repo_cat, entry);
            if let Some(existing) = repo_cat.versions.iter_mut().find(|v| v.tag == version.tag) {
                *existing = version;
            } else {
                repo_cat.versions.push(version);
            }
            repo_cat.sort_and_dedup();
        }
    }

    /// Replaces the full version list of every repository present in `entries`, leaving all
    /// other repositories untouched.
    pub fn merge_history(&mut self, entries: &[CatalogEntry]) {
        for (repo, mut repo_cat) in group_history_entries(entries) {
            repo_cat.sort_and_dedup();
            self.repos.insert(repo, repo_cat);
        }
    }

    /// Reconciles a complete history response against `scope`: removes cached repositories
    /// matching `scope` that returned zero production releases, keeps unrelated repositories
    /// untouched, and replaces every repository present in `entries`.
    pub fn merge_history_for_scope(&mut self, scope: &RefreshScope, entries: &[CatalogEntry]) {
        let grouped = group_history_entries(entries);
        match scope {
            RefreshScope::ReposHistory(repos) => {
                for repo in repos {
                    if !grouped.contains_key(repo) {
                        self.repos.remove(repo);
                    }
                }
            }
            RefreshScope::LanguageHistory { language, owner } => {
                self.repos.retain(|repo, cat| {
                    grouped.contains_key(repo)
                        || !(cat.language.eq_ignore_ascii_case(language)
                            && owner.as_ref().is_none_or(|o| repo.owner == *o))
                });
            }
            RefreshScope::InstalledGateways(_)
            | RefreshScope::ReposLatest(_)
            | RefreshScope::Gateways => {}
        }
        for (repo, mut repo_cat) in grouped {
            repo_cat.sort_and_dedup();
            self.repos.insert(repo, repo_cat);
        }
    }

    /// Computes how well `(repo, sha)` covers `project`'s books, falling back to any matching
    /// pin's own `books` record when the catalog entry is missing or unknown.
    #[must_use]
    pub fn book_fit(&self, repo: &RepoRef, sha: &GitOid, project: &ProjectContext<'_>) -> BookFit {
        let catalog_books = self
            .repos
            .get(repo)
            .and_then(|cat| cat.versions.iter().find(|v| v.sha == *sha))
            .map(|v| &v.books);
        if let Some(books @ (VersionBooks::Books(_) | VersionBooks::NotBookScoped)) = catalog_books
        {
            return fit_from_version_books(books, project.ordered_books);
        }
        // Fallback to the project's own pin record for this exact (repo, sha).
        if let Some(pin) = project.pins.and_then(|pins| {
            pins.all_pins()
                .into_iter()
                .find(|p| p.is_repo(repo) && p.sha == *sha)
        }) {
            return fit_from_pin(pin, project.ordered_books);
        }
        BookFit::Unknown
    }

    /// Answers a version-list query from this kept list without touching the network.
    #[must_use]
    pub fn answer(
        &self,
        query: &VersionsQuery,
        project: Option<&ProjectContext<'_>>,
    ) -> VersionsAnswer {
        let project_books = project
            .map(|p| p.ordered_books.to_vec())
            .unwrap_or_default();
        let repos: Vec<AnsweredRepo> = match query {
            VersionsQuery::Language { language, owner } => {
                let pins: Vec<&ResourcePin> = project
                    .and_then(|p| p.pins)
                    .map(ProjectPins::all_pins)
                    .unwrap_or_default();
                let mut repos: Vec<AnsweredRepo> = self
                    .repos
                    .values()
                    .filter(|cat| {
                        cat.language.eq_ignore_ascii_case(language)
                            && owner.as_ref().is_none_or(|o| cat.repo.owner == *o)
                    })
                    .map(|cat| {
                        let matching: Vec<&ResourcePin> = pins
                            .iter()
                            .copied()
                            .filter(|p| p.is_repo(&cat.repo))
                            .collect();
                        self.answered_repo(cat, project, &matching)
                    })
                    .collect();
                if let Some(p) = project {
                    // Pinned repositories the kept list has never seen still answer from
                    // their pins' own books records (#1224 requirement 3).
                    let mut absent: BTreeMap<RepoRef, Vec<&ResourcePin>> = BTreeMap::new();
                    for &pin in &pins {
                        let repo = pin.repo.repo();
                        if !self.repos.contains_key(repo)
                            && owner.as_ref().is_none_or(|o| repo.owner == *o)
                            && language_of_repo_name(repo).eq_ignore_ascii_case(language)
                        {
                            absent.entry(repo.clone()).or_default().push(pin);
                        }
                    }
                    repos.extend(absent.iter().filter_map(|(repo, matching)| {
                        synthesize_repo_from_pins(repo, matching, p.ordered_books)
                    }));
                }
                repos
            }
            VersionsQuery::Repos(repos) => {
                let mut seen = BTreeSet::new();
                let pins = project.and_then(|p| p.pins);
                repos
                    .iter()
                    .filter(|r| seen.insert((*r).clone()))
                    .filter_map(|repo| {
                        let matching_pins: Vec<&ResourcePin> = pins
                            .map(|ps| {
                                ps.all_pins()
                                    .into_iter()
                                    .filter(|p| p.is_repo(repo))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if let Some(cat) = self.repos.get(repo) {
                            Some(self.answered_repo(cat, project, &matching_pins))
                        } else if let Some(p) = project {
                            synthesize_repo_from_pins(repo, &matching_pins, p.ordered_books)
                        } else {
                            None
                        }
                    })
                    .collect()
            }
        };
        VersionsAnswer {
            project_books,
            repos,
        }
    }

    fn answered_repo(
        &self,
        cat: &RepoCatalog,
        project: Option<&ProjectContext<'_>>,
        pins: &[&ResourcePin],
    ) -> AnsweredRepo {
        let mut seen_shas = BTreeSet::new();
        let mut versions: Vec<AnsweredVersion> = cat
            .versions
            .iter()
            .map(|v| {
                seen_shas.insert(v.sha);
                AnsweredVersion {
                    tag: v.tag.clone(),
                    sha: v.sha,
                    released: v.released.clone(),
                    books: v.books.clone(),
                    fit: project.map(|p| {
                        if matches!(v.books, VersionBooks::Unknown) {
                            self.book_fit(&cat.repo, &v.sha, p)
                        } else {
                            fit_from_version_books(&v.books, p.ordered_books)
                        }
                    }),
                }
            })
            .collect();
        if let Some(p) = project {
            for pin in pins {
                if seen_shas.insert(pin.sha)
                    && let Some(version) = answered_version_from_pin(pin, p.ordered_books)
                {
                    versions.push(version);
                }
            }
        }
        AnsweredRepo {
            repo: cat.repo.clone(),
            language: cat.language.clone(),
            title: cat.title.clone(),
            subject: cat.subject.clone(),
            flavor: cat.flavor.clone(),
            versions,
        }
    }
}

fn answered_version_from_pin(
    pin: &ResourcePin,
    ordered_books: &[BookId],
) -> Option<AnsweredVersion> {
    let tag: TagName = pin.version.as_ref()?.as_str().parse().ok()?;
    let books = version_books_from_pin(pin);
    Some(AnsweredVersion {
        tag,
        sha: pin.sha,
        released: None,
        fit: Some(fit_from_version_books(&books, ordered_books)),
        books,
    })
}

fn synthesize_repo_from_pins(
    repo: &RepoRef,
    pins: &[&ResourcePin],
    ordered_books: &[BookId],
) -> Option<AnsweredRepo> {
    let mut seen_shas = BTreeSet::new();
    let mut versions = Vec::new();
    let mut flavor = String::new();
    for pin in pins {
        if seen_shas.insert(pin.sha)
            && let Some(version) = answered_version_from_pin(pin, ordered_books)
        {
            if flavor.is_empty()
                && let Some(f) = &pin.flavor
            {
                flavor.clone_from(f);
            }
            versions.push(version);
        }
    }
    if versions.is_empty() {
        return None;
    }
    Some(AnsweredRepo {
        repo: repo.clone(),
        language: language_of_repo_name(repo).to_owned(),
        title: String::new(),
        subject: String::new(),
        flavor,
        versions,
    })
}

/// The language a pinned repository's name starts with (`es-419_glt` → `es-419`), for a repo
/// the kept list holds no catalog entry for.
fn language_of_repo_name(repo: &RepoRef) -> &str {
    repo.name
        .as_str()
        .split_once('_')
        .map_or("", |(lang, _)| lang)
}

fn is_prod_tag(entry: &CatalogEntry) -> bool {
    matches!(entry.git_ref, CatalogRef::Tag(_)) && entry.stage.eq_ignore_ascii_case("prod")
}

fn group_history_entries(entries: &[CatalogEntry]) -> BTreeMap<RepoRef, RepoCatalog> {
    let mut grouped: BTreeMap<RepoRef, RepoCatalog> = BTreeMap::new();
    for entry in entries {
        if !is_prod_tag(entry) {
            continue;
        }
        let Some(version) = catalog_version_of(entry) else {
            continue;
        };
        let repo_cat = grouped
            .entry(entry.repo.clone())
            .or_insert_with(|| RepoCatalog {
                repo: entry.repo.clone(),
                language: entry.language.clone(),
                title: entry.title.clone(),
                subject: entry.subject.clone(),
                flavor: entry.flavor.clone(),
                versions: Vec::new(),
            });
        update_repo_metadata(repo_cat, entry);
        repo_cat.versions.push(version);
    }
    grouped
}

fn catalog_version_of(entry: &CatalogEntry) -> Option<CatalogVersion> {
    let CatalogRef::Tag(ref tag) = entry.git_ref else {
        return None;
    };
    Some(CatalogVersion {
        tag: tag.clone(),
        sha: entry.commit,
        released: entry.released.clone(),
        books: version_books_of(entry),
    })
}

fn update_repo_metadata(repo_cat: &mut RepoCatalog, entry: &CatalogEntry) {
    if !entry.language.is_empty() {
        repo_cat.language.clone_from(&entry.language);
    }
    if !entry.title.is_empty() {
        repo_cat.title.clone_from(&entry.title);
    }
    if !entry.subject.is_empty() {
        repo_cat.subject.clone_from(&entry.subject);
    }
    if !entry.flavor.is_empty() {
        repo_cat.flavor.clone_from(&entry.flavor);
    }
}

fn fit_from_version_books(books: &VersionBooks, ordered_books: &[BookId]) -> BookFit {
    match books {
        VersionBooks::Books(available) => {
            let missing: Vec<BookId> = ordered_books
                .iter()
                .copied()
                .filter(|b| !available.contains(b))
                .collect();
            let have = ordered_books.len().saturating_sub(missing.len());
            BookFit::Counted {
                have,
                total: ordered_books.len(),
                missing,
            }
        }
        VersionBooks::NotBookScoped => BookFit::NotBookScoped,
        VersionBooks::Unknown => BookFit::Unknown,
    }
}

fn version_books_from_pin(pin: &ResourcePin) -> VersionBooks {
    match &pin.books {
        Some(BookCoverage::Books(list)) => VersionBooks::books(list.iter().copied()),
        Some(BookCoverage::WholeCollection) => VersionBooks::NotBookScoped,
        None if is_not_book_scoped_repo(
            pin.repo.name().as_str(),
            "",
            pin.flavor.as_deref().unwrap_or(""),
        ) =>
        {
            VersionBooks::NotBookScoped
        }
        None => VersionBooks::Unknown,
    }
}

fn fit_from_pin(pin: &ResourcePin, ordered_books: &[BookId]) -> BookFit {
    fit_from_version_books(&version_books_from_pin(pin), ordered_books)
}

/// How well a version fills a project's books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookFit {
    Counted {
        have: usize,
        total: usize,
        /// Missing books in the project's recent-then-Bible order.
        missing: Vec<BookId>,
    },
    NotBookScoped,
    Unknown,
}

/// What a caller asks from the kept catalog list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionsQuery {
    Language {
        language: String,
        owner: Option<AccountName>,
    },
    Repos(Vec<RepoRef>),
}

/// Project context used to compute book coverage and book ordering.
#[derive(Debug, Clone, Copy)]
pub struct ProjectContext<'a> {
    pub ordered_books: &'a [BookId],
    pub pins: Option<&'a ProjectPins>,
}

/// One version in a [`VersionsAnswer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsweredVersion {
    pub tag: TagName,
    pub sha: GitOid,
    pub released: Option<String>,
    pub books: VersionBooks,
    pub fit: Option<BookFit>,
}

/// One repository in a [`VersionsAnswer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsweredRepo {
    pub repo: RepoRef,
    pub language: String,
    pub title: String,
    pub subject: String,
    pub flavor: String,
    pub versions: Vec<AnsweredVersion>,
}

/// The answer to a [`VersionsQuery`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionsAnswer {
    pub project_books: Vec<BookId>,
    pub repos: Vec<AnsweredRepo>,
}

/// The exact scope of a catalog refresh request.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RefreshScope {
    /// Internet-switch-on check: newest release only for gateway languages installed here.
    InstalledGateways(BTreeMap<AccountName, BTreeSet<String>>),
    /// Check for updates: newest release only for the named repositories.
    ReposLatest(BTreeSet<RepoRef>),
    /// Opening a language's version list online: full history of released versions.
    LanguageHistory {
        language: String,
        owner: Option<AccountName>,
    },
    /// Opening a list of specific repositories or asking from a pane label: full history.
    ReposHistory(BTreeSet<RepoRef>),
    /// Opening a gateway list online: discover released tN/tW/tA/(tWL) packages (#1119).
    Gateways,
}

impl RefreshScope {
    /// Whether this refresh asks Door43 for older released versions (`includeHistory=true`).
    #[must_use]
    pub fn includes_history(&self) -> bool {
        matches!(self, Self::LanguageHistory { .. } | Self::ReposHistory(_))
    }
}

/// Entries and skipped-entry count returned by [`fetch_catalog`].
#[derive(Debug, Clone, Default)]
pub struct FetchedCatalog {
    pub entries: Vec<CatalogEntry>,
    pub skipped: usize,
}

/// Sends the Door43 catalog search requests required by `scope`.
///
/// # Errors
///
/// Returns [`Door43Error`] if any catalog search request fails.
pub async fn fetch_catalog(
    client: &Door43Client,
    scope: &RefreshScope,
) -> Result<FetchedCatalog, Door43Error> {
    let queries = match scope {
        RefreshScope::InstalledGateways(by_owner) => by_owner
            .iter()
            .filter(|(_, langs)| !langs.is_empty())
            .map(|(owner, langs)| CatalogQuery {
                owners: vec![owner.clone()],
                languages: langs.iter().cloned().collect(),
                stage: Some(Stage::Prod),
                include_history: false,
                ..CatalogQuery::default()
            })
            .collect::<Vec<_>>(),
        RefreshScope::ReposLatest(repos) => repo_queries(repos, false),
        RefreshScope::LanguageHistory { language, owner } => vec![CatalogQuery {
            languages: vec![language.clone()],
            owners: owner.iter().cloned().collect(),
            stage: Some(Stage::Prod),
            include_history: true,
            ..CatalogQuery::default()
        }],
        RefreshScope::ReposHistory(repos) => repo_queries(repos, true),
        RefreshScope::Gateways => vec![CatalogQuery {
            subjects: vec![
                "TSV Translation Notes".to_owned(),
                "Translation Words".to_owned(),
                "Translation Academy".to_owned(),
                "TSV Translation Words Links".to_owned(),
            ],
            stage: Some(Stage::Prod),
            include_history: false,
            ..CatalogQuery::default()
        }],
    };
    let mut fetched = FetchedCatalog::default();
    for query in queries {
        let listing = client.catalog_search(&query).await?;
        fetched.skipped += listing.skipped.len();
        fetched.entries.extend(listing.items);
    }
    Ok(fetched)
}

fn repo_queries(repos: &BTreeSet<RepoRef>, include_history: bool) -> Vec<CatalogQuery> {
    let mut by_owner: BTreeMap<AccountName, Vec<RepoRef>> = BTreeMap::new();
    for repo in repos {
        by_owner
            .entry(repo.owner.clone())
            .or_default()
            .push(repo.clone());
    }
    by_owner
        .into_iter()
        .map(|(owner, list)| CatalogQuery {
            owners: vec![owner],
            repos: list.into_iter().map(|r| r.name).collect(),
            stage: Some(Stage::Prod),
            include_history,
            ..CatalogQuery::default()
        })
        .collect()
}

/// Converts catalog entries returned by a [`RefreshScope::ReposLatest`] refresh into
/// [`LatestReleases`], matching `updates::latest_releases` without a second request.
#[must_use]
pub fn latest_releases_from_entries(
    wanted: &[RepoRef],
    entries: &[CatalogEntry],
) -> LatestReleases {
    let mut out = LatestReleases::default();
    let mut found = BTreeSet::new();
    for entry in entries {
        let CatalogRef::Tag(ref tag) = entry.git_ref else {
            continue;
        };
        let Some(repo) = wanted.iter().find(|r| **r == entry.repo) else {
            continue;
        };
        let newer = out.get(repo).is_none_or(|held| {
            entry.released.as_deref().unwrap_or("") > held.published.as_deref().unwrap_or("")
        });
        if newer {
            found.insert(repo.clone());
            out.insert(
                repo.clone(),
                ReleaseInfo {
                    tag: tag.clone(),
                    sha: entry.commit,
                    published: entry.released.clone(),
                },
            );
        }
    }
    for repo in wanted {
        if !found.contains(repo) && !out.not_in_catalog.contains(repo) {
            out.not_in_catalog.push(repo.clone());
        }
    }
    out
}

/// Determines which `(owner, language)` gateway languages are installed on this computer.
///
/// Original-language texts (`ugnt`, `uhb`) and lexicons (`ugl`, `uhal`) are excluded, and
/// bundled `unfoldingWord/en_twl` never implies `ml` or `ur-deva` under `Door43-Catalog`.
#[must_use]
pub fn installed_gateway_languages(
    installed: &[ResourcePin],
) -> BTreeMap<AccountName, BTreeSet<String>> {
    let mut out: BTreeMap<AccountName, BTreeSet<String>> = BTreeMap::new();
    for pin in installed {
        let owner = pin.repo.owner();
        let name = pin.repo.name().as_str();
        let lower_name = name.to_ascii_lowercase();
        if LEXICON_SUFFIXES.iter().any(|s| lower_name.ends_with(s))
            || pin.flavor.as_deref().is_some_and(|f| {
                f.eq_ignore_ascii_case("x-lexicon")
                    || f.to_ascii_lowercase().ends_with("/x-lexicon")
            })
        {
            continue;
        }
        let mut matched = false;
        for gateway in &gateways::GATEWAYS {
            if !owner.as_str().eq_ignore_ascii_case(&gateway.owner) {
                continue;
            }
            let prefix = format!("{}_", gateway.language.to_ascii_lowercase());
            let is_literal = gateway
                .literal
                .as_deref()
                .is_some_and(|lit| lit.eq_ignore_ascii_case(name));
            let is_simplified = gateway
                .simplified
                .as_deref()
                .is_some_and(|simp| simp.eq_ignore_ascii_case(name));
            if lower_name.starts_with(&prefix) || is_literal || is_simplified {
                out.entry(owner.clone())
                    .or_default()
                    .insert(gateway.language.as_ref().to_owned());
                matched = true;
            }
        }
        if !matched
            && let Some(lang) = GATEWAY_SUFFIXES.iter().find_map(|suffix| {
                let tail = format!("_{suffix}");
                lower_name
                    .strip_suffix(&tail)
                    .filter(|lang| !lang.is_empty())
            })
        {
            out.entry(owner.clone())
                .or_default()
                .insert(lang.to_owned());
        }
    }
    out
}

/// Orders a project's books with recently opened books first (newest timestamp first),
/// followed by books with no record in canonical Bible order.
#[must_use]
pub fn order_project_books(books: &[BookId], last_opened: &BTreeMap<BookId, i64>) -> Vec<BookId> {
    let unique: BTreeSet<BookId> = books.iter().copied().collect();
    let mut ordered: Vec<BookId> = unique.into_iter().collect();
    ordered.sort_by(|a, b| match (last_opened.get(a), last_opened.get(b)) {
        (Some(ta), Some(tb)) => tb.cmp(ta).then_with(|| a.cmp(b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.cmp(b),
    });
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(ch: char) -> GitOid {
        ch.to_string().repeat(40).parse().unwrap()
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "compact test fixture builder for CatalogEntry"
    )]
    fn entry(
        owner: &str,
        repo_name: &str,
        tag: &str,
        commit_char: char,
        released: &str,
        subject: &str,
        flavor: &str,
        books: &[&str],
    ) -> CatalogEntry {
        CatalogEntry {
            repo: format!("{owner}/{repo_name}").parse().unwrap(),
            title: repo_name.to_owned(),
            subject: subject.to_owned(),
            abbreviation: String::new(),
            language: repo_name
                .split_once('_')
                .map_or("en", |(l, _)| l)
                .to_owned(),
            language_title: String::new(),
            language_direction: "ltr".to_owned(),
            language_is_gl: true,
            stage: "prod".to_owned(),
            git_ref: CatalogRef::Tag(tag.parse().unwrap()),
            commit: sha(commit_char),
            released: Some(released.to_owned()),
            metadata_type: "rc".to_owned(),
            metadata_version: "0.2".to_owned(),
            flavor_type: "scripture".to_owned(),
            flavor: flavor.to_owned(),
            content_format: String::new(),
            books: books.iter().map(|b| (*b).to_owned()).collect(),
            ingredients: Vec::new(),
            topics: vec!["tc-ready".to_owned()],
        }
    }

    #[test]
    fn version_books_classifies_bible_books_articles_and_unknown() {
        let tn = entry(
            "unfoldingWord",
            "en_tn",
            "v91",
            'a',
            "2026-08-01T00:00:00Z",
            "TSV Translation Notes",
            "x-bcvnotes",
            &["tit", "mrk"],
        );
        assert_eq!(
            version_books_of(&tn),
            VersionBooks::books([BookId::Mark, BookId::Titus])
        );

        let tw = entry(
            "unfoldingWord",
            "en_tw",
            "v91",
            'b',
            "2026-08-01T00:00:00Z",
            "Translation Words",
            "x-peripheralArticles",
            &["bible"],
        );
        assert_eq!(version_books_of(&tw), VersionBooks::NotBookScoped);

        let ta = entry(
            "unfoldingWord",
            "en_ta",
            "v91",
            'c',
            "2026-08-01T00:00:00Z",
            "Translation Academy",
            "x-peripheralArticles",
            &["intro", "process", "translate", "checking"],
        );
        assert_eq!(version_books_of(&ta), VersionBooks::NotBookScoped);

        let empty_tn = entry(
            "unfoldingWord",
            "en_tn",
            "v85",
            'd',
            "2025-01-01T00:00:00Z",
            "TSV Translation Notes",
            "x-bcvnotes",
            &[],
        );
        assert_eq!(version_books_of(&empty_tn), VersionBooks::Unknown);
    }

    #[test]
    fn inv_unknown_is_not_missing_and_falls_back_to_pin_books() {
        let mut list = CatalogList::new();
        list.merge_latest(&[entry(
            "unfoldingWord",
            "en_tn",
            "v85",
            'a',
            "2025-01-01T00:00:00Z",
            "TSV Translation Notes",
            "x-bcvnotes",
            &[],
        )]);
        let repo: RepoRef = "unfoldingWord/en_tn".parse().unwrap();
        let books = [BookId::Mark, BookId::Titus];
        let no_pins = ProjectContext {
            ordered_books: &books,
            pins: None,
        };
        assert_eq!(
            list.book_fit(&repo, &sha('a'), &no_pins),
            BookFit::Unknown,
            "INV-UNKNOWN-IS-NOT-MISSING: unknown version must never report 0/2"
        );
        assert_eq!(
            list.book_fit(&repo, &sha('f'), &no_pins),
            BookFit::Unknown,
            "INV-UNKNOWN-IS-NOT-MISSING: absent version must never report 0/2"
        );

        let pins = ProjectPins {
            primary: Some(
                crate::sets::LanguageSet::new(crate::sets::GatewayLanguage {
                    language: "en".to_owned(),
                    owner: "unfoldingWord".parse().unwrap(),
                })
                .with(
                    crate::sets::SetSlot::TranslationNotes,
                    ResourcePin::new(
                        "git.door43.org/unfoldingWord/en_tn".parse().unwrap(),
                        sha('a'),
                    )
                    .with_version("v85".parse().unwrap())
                    .with_books(BookCoverage::Books(vec![BookId::Titus])),
                ),
            ),
            ..ProjectPins::default()
        };
        let with_pins = ProjectContext {
            ordered_books: &books,
            pins: Some(&pins),
        };
        assert_eq!(
            list.book_fit(&repo, &sha('a'), &with_pins),
            BookFit::Counted {
                have: 1,
                total: 2,
                missing: vec![BookId::Mark],
            }
        );
    }

    #[test]
    fn merge_latest_keeps_older_versions_and_merge_history_replaces_repo() {
        let mut list = CatalogList::new();
        let v40 = entry(
            "es-419_gl",
            "es-419_glt",
            "v40",
            '1',
            "2025-01-01T00:00:00Z",
            "Aligned Bible",
            "textTranslation",
            &["tit"],
        );
        let v41 = entry(
            "es-419_gl",
            "es-419_glt",
            "v41",
            '2',
            "2025-06-01T00:00:00Z",
            "Aligned Bible",
            "textTranslation",
            &["tit", "mrk"],
        );
        let v42 = entry(
            "es-419_gl",
            "es-419_glt",
            "v42",
            '3',
            "2026-01-01T00:00:00Z",
            "Aligned Bible",
            "textTranslation",
            &["tit", "mrk", "gen"],
        );
        list.merge_history(&[v40, v41]);
        list.merge_latest(&[v42]);
        let repo: RepoRef = "es-419_gl/es-419_glt".parse().unwrap();
        let tags: Vec<&str> = list
            .get(&repo)
            .unwrap()
            .versions
            .iter()
            .map(|v| v.tag.as_str())
            .collect();
        assert_eq!(tags, ["v42", "v41", "v40"]);

        let replacement = entry(
            "es-419_gl",
            "es-419_glt",
            "v42",
            '3',
            "2026-01-01T00:00:00Z",
            "Aligned Bible",
            "textTranslation",
            &["tit", "mrk", "gen"],
        );
        list.merge_history(&[replacement]);
        let tags_after: Vec<&str> = list
            .get(&repo)
            .unwrap()
            .versions
            .iter()
            .map(|v| v.tag.as_str())
            .collect();
        assert_eq!(tags_after, ["v42"]);
    }

    #[test]
    fn order_project_books_puts_recent_first_then_bible_order() {
        let books = [BookId::Titus, BookId::Genesis, BookId::Mark, BookId::Jonah];
        assert_eq!(
            order_project_books(&books, &BTreeMap::new()),
            [BookId::Genesis, BookId::Jonah, BookId::Mark, BookId::Titus]
        );
        let opened = BTreeMap::from([(BookId::Mark, 200), (BookId::Titus, 100)]);
        assert_eq!(
            order_project_books(&books, &opened),
            [BookId::Mark, BookId::Titus, BookId::Genesis, BookId::Jonah]
        );
    }

    #[test]
    fn installed_gateway_languages_ignores_original_lexicons_and_bundled_en_twl() {
        let mk = |path: &str| ResourcePin::new(path.parse().unwrap(), sha('a'));
        let installed = [
            mk("git.door43.org/unfoldingWord/en_tn"),
            mk("git.door43.org/unfoldingWord/en_twl"),
            mk("git.door43.org/unfoldingWord/el-x-koine_ugnt"),
            mk("git.door43.org/unfoldingWord/hbo_uhb"),
            mk("git.door43.org/unfoldingWord/en_ugl"),
            mk("git.door43.org/BSOJ/ar_avd"),
            mk("git.door43.org/new_org/pt-br_tn"),
        ];
        let found = installed_gateway_languages(&installed);
        assert_eq!(
            found.get(&"unfoldingWord".parse().unwrap()).unwrap(),
            &BTreeSet::from(["en".to_owned()])
        );
        // Lexicons alone must never mark a gateway language as installed.
        let lexicons_only = [
            mk("git.door43.org/unfoldingWord/en_ugl"),
            mk("git.door43.org/uW/en_uhl"),
            mk("git.door43.org/unfoldingWord/el-x-koine_ugnt"),
            mk("git.door43.org/unfoldingWord/hbo_uhb"),
        ];
        assert!(installed_gateway_languages(&lexicons_only).is_empty());
        assert_eq!(
            found.get(&"BSOJ".parse().unwrap()).unwrap(),
            &BTreeSet::from(["ar".to_owned()])
        );
        assert_eq!(
            found.get(&"new_org".parse().unwrap()).unwrap(),
            &BTreeSet::from(["pt-br".to_owned()])
        );
        assert!(!found.contains_key(&"Door43-Catalog".parse().unwrap()));
    }

    #[test]
    fn installed_gateway_languages_reads_obs_helps_as_their_language() {
        for name in ["pt-br_obs-tn", "pt-br_obs-twl", "pt-br_obs-tq"] {
            let pin = ResourcePin::new(
                format!("git.door43.org/new_org/{name}").parse().unwrap(),
                sha('a'),
            );
            let found = installed_gateway_languages(&[pin]);
            assert_eq!(
                found.get(&"new_org".parse().unwrap()),
                Some(&BTreeSet::from(["pt-br".to_owned()])),
                "{name} is a pt-br package"
            );
        }
    }

    #[test]
    fn a_language_answer_falls_back_to_pins_the_list_has_not_seen() {
        let mut list = CatalogList::new();
        list.merge_latest(&[entry(
            "unfoldingWord",
            "en_tn",
            "v86",
            'a',
            "2025-01-01T00:00:00Z",
            "TSV Translation Notes",
            "x-bcvnotes",
            &["tit"],
        )]);
        let pin = |name: &str, ch: char, tag: &str| {
            ResourcePin::new(
                format!("git.door43.org/unfoldingWord/{name}")
                    .parse()
                    .unwrap(),
                sha(ch),
            )
            .with_version(tag.parse().unwrap())
            .with_books(BookCoverage::Books(vec![BookId::Titus]))
        };
        let pins = ProjectPins {
            primary: Some(
                crate::sets::LanguageSet::new(crate::sets::GatewayLanguage {
                    language: "en".to_owned(),
                    owner: "unfoldingWord".parse().unwrap(),
                })
                // A version the list lacks, of a repo it holds.
                .with(
                    crate::sets::SetSlot::TranslationNotes,
                    pin("en_tn", 'b', "v85"),
                )
                // A repo the list has never seen.
                .with(
                    crate::sets::SetSlot::TranslationQuestions,
                    pin("en_tq", 'c', "v40"),
                ),
            ),
            ..ProjectPins::default()
        };
        let books = [BookId::Titus];
        let ctx = ProjectContext {
            ordered_books: &books,
            pins: Some(&pins),
        };
        let query = VersionsQuery::Language {
            language: "en".to_owned(),
            owner: Some("unfoldingWord".parse().unwrap()),
        };
        let answer = list.answer(&query, Some(&ctx));
        let found: Vec<(String, Vec<String>)> = answer
            .repos
            .iter()
            .map(|r| {
                (
                    r.repo.name.to_string(),
                    r.versions.iter().map(|v| v.tag.to_string()).collect(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("en_tn".to_owned(), vec!["v86".to_owned(), "v85".to_owned()]),
                ("en_tq".to_owned(), vec!["v40".to_owned()]),
            ]
        );
        // Another owner's filter keeps the pinned repos out.
        let other = VersionsQuery::Language {
            language: "en".to_owned(),
            owner: Some("es-419_gl".parse().unwrap()),
        };
        assert!(list.answer(&other, Some(&ctx)).repos.is_empty());
    }

    #[test]
    fn merge_history_for_scope_clears_stale_releases_on_empty_response() {
        let mut list = CatalogList::new();
        list.merge_latest(&[
            entry(
                "unfoldingWord",
                "en_stale",
                "v1",
                'a',
                "2025-01-01T00:00:00Z",
                "TSV Translation Notes",
                "x-bcvnotes",
                &["tit"],
            ),
            entry(
                "es-419_gl",
                "es-419_keep",
                "v2",
                'b',
                "2025-01-01T00:00:00Z",
                "Aligned Bible",
                "textTranslation",
                &["tit"],
            ),
            entry(
                "es-419_gl",
                "es-419_gone",
                "v3",
                'c',
                "2025-01-01T00:00:00Z",
                "TSV Translation Notes",
                "x-bcvnotes",
                &["tit"],
            ),
            entry(
                "other_org",
                "es-419_other",
                "v4",
                'd',
                "2025-01-01T00:00:00Z",
                "Aligned Bible",
                "textTranslation",
                &["tit"],
            ),
        ]);

        // Empty ReposHistory clears only the requested repo.
        let stale_repo: RepoRef = "unfoldingWord/en_stale".parse().unwrap();
        let keep_repo: RepoRef = "es-419_gl/es-419_keep".parse().unwrap();
        let gone_repo: RepoRef = "es-419_gl/es-419_gone".parse().unwrap();
        let other_repo: RepoRef = "other_org/es-419_other".parse().unwrap();
        list.merge_history_for_scope(
            &RefreshScope::ReposHistory(BTreeSet::from([stale_repo.clone()])),
            &[],
        );
        assert!(!list.repos.contains_key(&stale_repo));
        assert!(list.repos.contains_key(&keep_repo));

        // Project-pin fallback still answers for the cleared repo.
        let pins = ProjectPins {
            primary: Some(
                crate::sets::LanguageSet::new(crate::sets::GatewayLanguage {
                    language: "en".to_owned(),
                    owner: "unfoldingWord".parse().unwrap(),
                })
                .with(
                    crate::sets::SetSlot::TranslationNotes,
                    ResourcePin::new(
                        "git.door43.org/unfoldingWord/en_stale".parse().unwrap(),
                        sha('a'),
                    )
                    .with_version("v1".parse().unwrap())
                    .with_books(BookCoverage::Books(vec![BookId::Titus])),
                ),
            ),
            ..ProjectPins::default()
        };
        let books = [BookId::Titus];
        let ctx = ProjectContext {
            ordered_books: &books,
            pins: Some(&pins),
        };
        let fallback = list.answer(&VersionsQuery::Repos(vec![stale_repo]), Some(&ctx));
        assert_eq!(fallback.repos.len(), 1);
        assert_eq!(
            fallback.repos[0].versions[0].fit,
            Some(BookFit::Counted {
                have: 1,
                total: 1,
                missing: Vec::new(),
            })
        );

        // LanguageHistory returning only es-419_keep clears es-419_gone under es-419_gl
        // while keeping other_org/es-419_other untouched.
        let kept_entry = entry(
            "es-419_gl",
            "es-419_keep",
            "v5",
            'e',
            "2026-01-01T00:00:00Z",
            "Aligned Bible",
            "textTranslation",
            &["tit"],
        );
        list.merge_history_for_scope(
            &RefreshScope::LanguageHistory {
                language: "es-419".to_owned(),
                owner: Some("es-419_gl".parse().unwrap()),
            },
            &[kept_entry],
        );
        assert!(!list.repos.contains_key(&gone_repo));
        assert!(list.repos.contains_key(&other_repo));
        assert_eq!(
            list.repos[&keep_repo]
                .versions
                .iter()
                .map(|v| v.tag.as_str())
                .collect::<Vec<_>>(),
            ["v5"]
        );
    }

    #[test]
    fn catalog_list_round_trips_and_preserves_unknown_top_level_fields() {
        let mut list = CatalogList::from_bytes(
            br#"{"schemaVersion":1,"repos":[],"gateways":[{"language":"en","owner":"unfoldingWord"}],"futureField":{"ok":true}}"#,
        )
        .unwrap();
        assert_eq!(list.gateways().unwrap().len(), 1);
        assert_eq!(list.gateways().unwrap()[0].language, "en");
        list.merge_latest(&[entry(
            "unfoldingWord",
            "en_tn",
            "v91",
            'a',
            "2026-08-01T00:00:00Z",
            "TSV Translation Notes",
            "x-bcvnotes",
            &["tit"],
        )]);
        let bytes = list.to_bytes();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["futureField"], serde_json::json!({"ok": true}));
        assert_eq!(value["gateways"][0]["language"], "en");
        assert_eq!(value["gateways"][0]["owner"], "unfoldingWord");
        let back = CatalogList::from_bytes(&bytes).unwrap();
        assert_eq!(back, list);

        // Older #1224 catalog.json without a "gateways" key still parses with gateways = None.
        let older = CatalogList::from_bytes(br#"{"schemaVersion":1,"repos":[]}"#).unwrap();
        assert!(older.gateways().is_none());
    }

    #[test]
    fn replace_gateways_preserves_only_installed_dropouts() {
        let mut list = CatalogList::new();
        let gw = |lang: &str, owner: &str, autonym: &str| StoredGateway {
            language: lang.to_owned(),
            owner: owner.parse().unwrap(),
            name: String::new(),
            autonym: autonym.to_owned(),
            direction: gateways::Direction::Ltr,
            has_twl: true,
            seen_tn: "v1".to_owned(),
            seen_tw: "v1".to_owned(),
            seen_ta: "v1".to_owned(),
        };
        list.replace_gateways(
            vec![
                gw("zz", "KeepOrg", "Zed Kept"),
                gw("yy", "DropOrg", "Why Dropped"),
            ],
            &BTreeSet::new(),
        );
        let installed = BTreeSet::from([("zz".to_owned(), "keeporg".to_owned())]);
        list.replace_gateways(vec![gw("sw", "NewOrg", "Kiswahili")], &installed);
        let keys: Vec<(&str, &str)> = list
            .gateways()
            .unwrap()
            .iter()
            .map(|g| (g.language.as_str(), g.owner.as_str()))
            .collect();
        assert_eq!(keys, [("sw", "NewOrg"), ("zz", "KeepOrg")]);
    }
}
