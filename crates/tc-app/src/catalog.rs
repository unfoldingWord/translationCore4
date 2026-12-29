//! Computer-wide kept list of Door43 source-text versions and their books (issue #1224).
//!
//! Stored in `catalog.json` under app data (never in a project), written atomically through
//! [`AppDataFiles`].
//!
//! - [`CatalogStore::refresh`] is the one entry point that asks Door43 for this list, only
//!   at the moments allowed by #1224 (`INV-VERSIONS-ASKED-ONLY-WHEN-TOLD`).
//! - Concurrent identical refreshes join the running request rather than sending a second one.
//! - A failed, cancelled, or offline refresh leaves both memory and `catalog.json` untouched
//!   (`INV-FAILED-REFRESH-KEEPS-THE-LIST`).
//! - [`CatalogStore::answer`] answers synchronously from memory (and pin records), never
//!   waiting on Door43 (`INV-UNKNOWN-IS-NOT-MISSING`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tc_api::endpoint::NetKind;
use tc_api::refusal::{Refusal, ResourceRefusal, UpdateCheckFailure};
use tc_api::resources::{
    BookFitView, CatalogVersionView, GatewayListItem, Gateways, GatewaysView, RefreshGateways,
    RefreshVersions, RepoVersionsView, VersionBooksView, Versions, VersionsTarget, VersionsView,
};
use tc_api::{ApiError, Scope};
use tc_door43::{AccountName, CatalogEntry, Door43Client, Door43Error, GitOid, RepoRef};
use tc_resources::catalog::{
    AnsweredVersion, BookFit, CatalogList, ProjectContext, RefreshScope, VersionBooks,
    VersionsAnswer, VersionsQuery, fetch_catalog, installed_gateway_languages, order_project_books,
};
use tc_resources::gateways::{
    self, BUNDLED_GATEWAYS_FILE, Gateway, StoredGateway, discover_gateways, effective_gateways,
    parse_bundled_gateways,
};
use tc_resources::{ResourcePin, ResourceStore};
use tokio::sync::{Notify, watch};

use crate::app::lock;
use crate::clock::Clock;
use crate::dispatch::Handle;
use crate::prefs::{AppDataError, AppDataFiles, AppDataPath, Written, write_file};
use crate::reports::{ReportLog, ReportOp, ReportOutcome, facts};

/// File name under app data root (`docs/STORAGE.md` §3.7).
pub(crate) const CATALOG_FILE: &str = "catalog.json";

/// Why a catalog refresh did not complete.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CatalogError {
    #[error("the internet is off for this session")]
    Offline,
    #[error("door43 client unavailable: {0}")]
    ClientUnavailable(String),
    #[error("could not write catalog.json: {0}")]
    Disk(#[from] AppDataError),
    #[error("could not read installed resources: {0}")]
    Resources(String),
    #[error("door43 error ({why:?}): {reason}")]
    Remote {
        why: UpdateCheckFailure,
        reason: String,
    },
}

impl CatalogError {
    fn from_door43(error: &Door43Error) -> Self {
        match error {
            Door43Error::Offline { .. } => Self::Offline,
            other => Self::Remote {
                why: crate::upgrades::check_failure(other),
                reason: other.to_string(),
            },
        }
    }

    pub(crate) fn update_failure(&self) -> UpdateCheckFailure {
        match self {
            Self::Offline => UpdateCheckFailure::Unreachable,
            Self::Remote { why, .. } => *why,
            Self::ClientUnavailable(_) | Self::Disk(_) | Self::Resources(_) => {
                UpdateCheckFailure::Server
            }
        }
    }

    pub(crate) fn into_api_error(self) -> ApiError {
        match self {
            Self::Offline => ApiError::NeedsInternet(NetKind::Sources),
            other => ApiError::Refused(Refusal::Resources(ResourceRefusal::UpdateCheckFailed {
                why: other.update_failure(),
            })),
        }
    }
}

type RefreshResult = Result<Vec<CatalogEntry>, CatalogError>;

struct InFlightEntry {
    run_id: u64,
    epoch: u64,
    done: watch::Receiver<Option<RefreshResult>>,
}

type InFlightMap = Arc<Mutex<HashMap<RefreshScope, InFlightEntry>>>;

struct TaskGuard {
    active: Arc<AtomicUsize>,
    idle: Arc<Notify>,
    in_flight: Option<(InFlightMap, RefreshScope, u64)>,
}

fn remove_in_flight(map: &InFlightMap, scope: &RefreshScope, run_id: u64) {
    let mut guard = lock(map);
    if guard.get(scope).is_some_and(|e| e.run_id == run_id) {
        guard.remove(scope);
    }
}

impl Drop for TaskGuard {
    fn drop(&mut self) {
        if let Some((map, scope, run_id)) = self.in_flight.take() {
            remove_in_flight(&map, &scope, run_id);
        }
        if self.active.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.idle.notify_waiters();
        }
    }
}

/// Computer-wide kept list of Door43 source-text versions.
#[derive(Clone)]
pub struct CatalogStore {
    inner: Arc<CatalogInner>,
}

struct CatalogInner {
    files: Arc<dyn AppDataFiles>,
    reports: ReportLog,
    clock: Arc<dyn Clock>,
    internet: tc_door43::InternetSwitch,
    client: Result<Door43Client, String>,
    resources: ResourceStore,
    bundled_gateways: Vec<StoredGateway>,
    list: Mutex<CatalogList>,
    write_lock: Arc<tokio::sync::Mutex<()>>,
    in_flight: InFlightMap,
    next_run_id: AtomicU64,
    active_tasks: Arc<AtomicUsize>,
    idle_notify: Arc<Notify>,
    cancel_epoch: watch::Sender<u64>,
}

impl CatalogStore {
    /// Loads `catalog.json` from app data (copying aside unreadable bytes if present) and
    /// the optional build-time `gateways.json` from `bundle`.
    pub(crate) fn open(
        files: Arc<dyn AppDataFiles>,
        reports: ReportLog,
        clock: Arc<dyn Clock>,
        internet: tc_door43::InternetSwitch,
        client: Result<Door43Client, String>,
        resources: ResourceStore,
        bundle: Option<&Path>,
    ) -> Self {
        let list = load_initial(files.as_ref(), &reports, clock.as_ref());
        let bundled_gateways = load_bundled_gateways(bundle, &reports, clock.as_ref());
        let (cancel_epoch, _) = watch::channel(0u64);
        Self {
            inner: Arc::new(CatalogInner {
                files,
                reports,
                clock,
                internet,
                client,
                resources,
                bundled_gateways,
                list: Mutex::new(list),
                write_lock: Arc::new(tokio::sync::Mutex::new(())),
                in_flight: Arc::new(Mutex::new(HashMap::new())),
                next_run_id: AtomicU64::new(1),
                active_tasks: Arc::new(AtomicUsize::new(0)),
                idle_notify: Arc::new(Notify::new()),
                cancel_epoch,
            }),
        }
    }

    /// One owner: refresh the kept list of Door43 source-text versions (catalog refresh, version list, check updates)
    ///
    /// Concurrent identical requests join the running refresh rather than sending a second
    /// request. Errors, cancellations, and turning the internet switch off leave the kept
    /// list unchanged (`INV-FAILED-REFRESH-KEEPS-THE-LIST`).
    pub async fn refresh(&self, scope: RefreshScope) -> Result<Vec<CatalogEntry>, CatalogError> {
        if !self.inner.internet.is_on() {
            return Err(CatalogError::Offline);
        }
        if is_empty_scope(&scope) {
            return Ok(Vec::new());
        }
        let cur_epoch = *self.inner.cancel_epoch.borrow();
        let mut rx = {
            let mut running = lock(&self.inner.in_flight);
            if let Some(entry) = running.get(&scope).filter(|e| e.epoch == cur_epoch) {
                entry.done.clone()
            } else {
                let run_id = self.inner.next_run_id.fetch_add(1, Ordering::SeqCst);
                let (done_tx, done_rx) = watch::channel(None);
                running.insert(
                    scope.clone(),
                    InFlightEntry {
                        run_id,
                        epoch: cur_epoch,
                        done: done_rx.clone(),
                    },
                );
                self.inner.active_tasks.fetch_add(1, Ordering::SeqCst);
                let inner = Arc::clone(&self.inner);
                let task_scope = scope.clone();
                tokio::spawn(async move {
                    let _guard = TaskGuard {
                        active: Arc::clone(&inner.active_tasks),
                        idle: Arc::clone(&inner.idle_notify),
                        in_flight: Some((Arc::clone(&inner.in_flight), task_scope.clone(), run_id)),
                    };
                    let outcome = run_refresh(&inner, &task_scope).await;
                    // Remove from in_flight before waking waiters so an immediate retry starts
                    // a fresh request instead of observing the completed stale result.
                    remove_in_flight(&inner.in_flight, &task_scope, run_id);
                    let _ = done_tx.send(Some(outcome));
                });
                done_rx
            }
        };
        match rx.wait_for(Option::is_some).await {
            Ok(val) => match val.clone() {
                Some(res) => res,
                None => Err(CatalogError::Offline),
            },
            Err(_) => Err(CatalogError::Offline),
        }
    }

    /// One owner: answer source-text versions and book coverage from the kept list (catalog versions, book fit, recent book order)
    ///
    /// Reads synchronously from memory and pin records without touching the network.
    #[must_use]
    pub fn answer(
        &self,
        query: &VersionsQuery,
        project: Option<&ProjectContext<'_>>,
    ) -> VersionsAnswer {
        lock(&self.inner.list).answer(query, project)
    }

    /// One owner: list the effective gateway languages from built-in floor, build-time bundle, refreshed catalog and local installs (gateway list, effective gateways, dynamic gateways)
    #[must_use]
    pub fn gateways(&self, installed: &[ResourcePin]) -> Vec<Gateway> {
        let list = lock(&self.inner.list);
        effective_gateways(&self.inner.bundled_gateways, list.gateways(), installed)
    }

    /// Returns the effective gateway list without scanning local installs (for synchronous
    /// lookups that already have a pin or set in hand).
    #[must_use]
    pub fn known_gateways(&self) -> Vec<Gateway> {
        self.gateways(&[])
    }

    /// Finds a gateway language by `(language, owner)` in the effective list.
    #[must_use]
    pub fn find_gateway(
        &self,
        language: &str,
        owner: &str,
        installed: &[ResourcePin],
    ) -> Option<Gateway> {
        let list = self.gateways(installed);
        gateways::find_in(&list, language, owner).cloned()
    }

    /// Finds a gateway language by `(language, owner)` from the built-in, bundled, and
    /// refreshed layers without scanning local installs.
    #[must_use]
    pub fn find_known_gateway(&self, language: &str, owner: &str) -> Option<Gateway> {
        let list = self.known_gateways();
        gateways::find_in(&list, language, owner).cloned()
    }

    /// Computes how well `(repo, sha)` covers `project`'s books from the kept list and pin
    /// records.
    #[must_use]
    pub fn book_fit(&self, repo: &RepoRef, sha: &GitOid, project: &ProjectContext<'_>) -> BookFit {
        lock(&self.inner.list).book_fit(repo, sha, project)
    }

    /// Called when the internet switch transitions from off to on: checks newest releases
    /// only for gateway languages downloaded on this computer, silently.
    pub(crate) fn on_internet_on(&self) {
        if !self.inner.internet.is_on() || !self.inner.resources.has_dcs_installs() {
            return;
        }
        let start_epoch = *self.inner.cancel_epoch.borrow();
        let store = self.clone();
        self.inner.active_tasks.fetch_add(1, Ordering::SeqCst);
        let active = Arc::clone(&self.inner.active_tasks);
        let idle = Arc::clone(&self.inner.idle_notify);
        tokio::spawn(async move {
            let _guard = TaskGuard {
                active,
                idle,
                in_flight: None,
            };
            let resources = store.inner.resources.clone();
            let Ok(Ok(installed)) =
                tokio::task::spawn_blocking(move || resources.installed_dcs_pins()).await
            else {
                return;
            };
            if !store.inner.internet.is_on() || *store.inner.cancel_epoch.borrow() != start_epoch {
                return;
            }
            let gateways = installed_gateway_languages(&installed);
            if gateways.is_empty() {
                return;
            }
            // Requirement 2: the switch-on check shows only as the mark, with no message.
            let _ = store
                .refresh(RefreshScope::InstalledGateways(gateways))
                .await;
        });
    }

    /// Cancels all in-flight refreshes when the internet switch turns off.
    pub(crate) fn cancel_offline(&self) {
        self.inner.cancel_epoch.send_modify(|e| *e += 1);
    }

    /// Cancels in-flight refreshes and waits for them to stop before shutdown.
    pub(crate) async fn cancel_and_wait_quit(&self) {
        self.cancel_offline();
        self.wait_idle().await;
    }

    /// Number of refresh tasks currently running.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.inner.active_tasks.load(Ordering::SeqCst)
    }

    /// Waits until no refresh task is running.
    pub async fn wait_idle(&self) {
        loop {
            let notified = self.inner.idle_notify.notified();
            if self.in_flight() == 0 {
                return;
            }
            notified.await;
        }
    }

    /// Resets the kept list for `test/reset`.
    #[cfg(feature = "test-hooks")]
    pub(crate) async fn reset(&self) {
        self.cancel_offline();
        self.wait_idle().await;
        let _write = self.inner.write_lock.lock().await;
        *lock(&self.inner.list) = CatalogList::new();
        let path = AppDataPath::catalog();
        let _ = crate::prefs::remove_file(&self.inner.files, path).await;
    }
}

fn is_empty_scope(scope: &RefreshScope) -> bool {
    match scope {
        RefreshScope::InstalledGateways(by_owner) => by_owner.values().all(BTreeSet::is_empty),
        RefreshScope::ReposLatest(repos) | RefreshScope::ReposHistory(repos) => repos.is_empty(),
        RefreshScope::LanguageHistory { .. } | RefreshScope::Gateways => false,
    }
}

async fn run_refresh(inner: &CatalogInner, scope: &RefreshScope) -> RefreshResult {
    if !inner.internet.is_on() {
        return Err(CatalogError::Offline);
    }
    let client = inner
        .client
        .clone()
        .map_err(CatalogError::ClientUnavailable)?;
    let start_epoch = *inner.cancel_epoch.borrow();
    let mut cancel_rx = inner.cancel_epoch.subscribe();
    let fetched = tokio::select! {
        res = fetch_catalog(&client, scope) => res,
        _ = cancel_rx.wait_for(|e| *e != start_epoch) => {
            return Err(CatalogError::Offline);
        }
    };
    let fetched = fetched.map_err(|e| CatalogError::from_door43(&e))?;
    // Do not reconcile cached history against an incomplete listing with skipped entries.
    if scope.includes_history() && fetched.skipped > 0 {
        return Err(CatalogError::Remote {
            why: UpdateCheckFailure::Server,
            reason: format!(
                "door43 returned {} unreadable catalog entries",
                fetched.skipped
            ),
        });
    }
    let entries = fetched.entries;
    if !inner.internet.is_on() || *inner.cancel_epoch.borrow() != start_epoch {
        return Err(CatalogError::Offline);
    }
    let (discovered_gateways, installed_keys) = if matches!(scope, RefreshScope::Gateways) {
        let discovered = discover_gateways(&entries);
        // Never wipe the kept gateway list on a degraded empty catalog answer.
        if discovered.is_empty() {
            return Err(CatalogError::Remote {
                why: UpdateCheckFailure::Server,
                reason: "door43 catalog search discovered zero gateway languages".to_owned(),
            });
        }
        let resources = inner.resources.clone();
        let installed = tokio::task::spawn_blocking(move || resources.installed_dcs_pins())
            .await
            .map_err(|e| CatalogError::Resources(e.to_string()))?
            .map_err(|e| CatalogError::Resources(e.to_string()))?;
        (Some(discovered), installed_gateway_keys(&installed))
    } else {
        (None, BTreeSet::new())
    };
    let _write = inner.write_lock.lock().await;
    if !inner.internet.is_on() || *inner.cancel_epoch.borrow() != start_epoch {
        return Err(CatalogError::Offline);
    }
    let mut candidate = lock(&inner.list).clone();
    if let Some(discovered) = discovered_gateways {
        candidate.replace_gateways(discovered, &installed_keys);
    } else if scope.includes_history() {
        candidate.merge_history_for_scope(scope, &entries);
    } else {
        candidate.merge_latest(&entries);
    }
    let bytes = candidate.to_bytes();
    let path = AppDataPath::catalog();
    let written = write_file(&inner.files, path.clone(), bytes).await;
    report_write(&inner.reports, inner.clock.as_ref(), &path, &written);
    written?;
    *lock(&inner.list) = candidate;
    Ok(entries)
}

fn installed_gateway_keys(installed: &[ResourcePin]) -> BTreeSet<(String, String)> {
    installed_gateway_languages(installed)
        .into_iter()
        .flat_map(|(owner, langs)| {
            let owner_lower = owner.as_str().to_ascii_lowercase();
            langs
                .into_iter()
                .map(move |lang| (lang.to_ascii_lowercase(), owner_lower.clone()))
        })
        .collect()
}

fn load_bundled_gateways(
    bundle: Option<&Path>,
    reports: &ReportLog,
    clock: &dyn Clock,
) -> Vec<StoredGateway> {
    let Some(bundle) = bundle else {
        return Vec::new();
    };
    let path = bundle.join(BUNDLED_GATEWAYS_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            report_catalog(
                reports,
                clock,
                &AppDataPath::catalog(),
                &format!("bundled {BUNDLED_GATEWAYS_FILE} could not be read: {error}"),
            );
            return Vec::new();
        }
    };
    match parse_bundled_gateways(&bytes) {
        Ok(gateways) => gateways,
        Err(error) => {
            report_catalog(
                reports,
                clock,
                &AppDataPath::catalog(),
                &format!("bundled {BUNDLED_GATEWAYS_FILE} could not be parsed: {error}"),
            );
            Vec::new()
        }
    }
}

fn load_initial(files: &dyn AppDataFiles, reports: &ReportLog, clock: &dyn Clock) -> CatalogList {
    let path = AppDataPath::catalog();
    let bytes = match files.read(&path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return CatalogList::new(),
        Err(error) => {
            report_catalog(
                reports,
                clock,
                &path,
                &format!("could not be read: {error}"),
            );
            return CatalogList::new();
        }
    };
    match CatalogList::from_bytes(&bytes) {
        Ok(list) => list,
        Err(error) => {
            let copy = path.unreadable_copy();
            let kept = match files.read(&copy) {
                Ok(Some(_)) => Ok(()),
                _ => files.write(&copy, &bytes).map(|_| ()),
            };
            let detail = match kept {
                Ok(()) => format!(
                    "could not be parsed ({error}); its bytes are kept in {}",
                    copy.as_str()
                ),
                Err(copy_err) => {
                    format!(
                        "could not be parsed ({error}), and its bytes could not be kept: {copy_err}"
                    )
                }
            };
            report_catalog(reports, clock, &path, &detail);
            CatalogList::new()
        }
    }
}

fn report_write(
    reports: &ReportLog,
    clock: &dyn Clock,
    path: &AppDataPath,
    outcome: &Result<Written, AppDataError>,
) {
    match outcome {
        Ok(Written::Durable) => {}
        Ok(Written::NotDurable(reason)) => report_catalog(
            reports,
            clock,
            path,
            &format!("was written, but the disk reported an error after it: {reason}"),
        ),
        Err(error) => report_catalog(
            reports,
            clock,
            path,
            &format!("could not be written: {error}"),
        ),
    }
}

fn report_catalog(reports: &ReportLog, clock: &dyn Clock, path: &AppDataPath, what: &str) {
    let now = clock.now();
    reports.add(
        ReportOp::PrefsWrite,
        ReportOutcome::Failed {
            reason: format!("{} {what}", path.as_str()),
        },
        facts(serde_json::json!({ "file": path.as_str() })),
        now,
        now,
    );
}

fn parse_target(target: &VersionsTarget) -> Result<(VersionsQuery, RefreshScope), ApiError> {
    match target {
        VersionsTarget::Language { language, owner } => {
            let language = language.trim().to_ascii_lowercase();
            if language.is_empty() {
                return Err(ApiError::BadRequest {
                    field: "target.language".to_owned(),
                    reason: "language must not be empty".to_owned(),
                });
            }
            let owner = match owner.as_deref() {
                Some(raw) => {
                    Some(
                        raw.parse::<AccountName>()
                            .map_err(|e| ApiError::BadRequest {
                                field: "target.owner".to_owned(),
                                reason: e.to_string(),
                            })?,
                    )
                }
                None => None,
            };
            Ok((
                VersionsQuery::Language {
                    language: language.clone(),
                    owner: owner.clone(),
                },
                RefreshScope::LanguageHistory { language, owner },
            ))
        }
        VersionsTarget::Repos { repos } => {
            let mut parsed = Vec::with_capacity(repos.len());
            for raw in repos {
                let repo = raw.parse::<RepoRef>().map_err(|e| ApiError::BadRequest {
                    field: "target.repos".to_owned(),
                    reason: e.to_string(),
                })?;
                parsed.push(repo);
            }
            let set: BTreeSet<RepoRef> = parsed.iter().cloned().collect();
            Ok((
                VersionsQuery::Repos(parsed),
                RefreshScope::ReposHistory(set),
            ))
        }
    }
}

fn to_api_view(answer: VersionsAnswer) -> VersionsView {
    let repos = answer
        .repos
        .into_iter()
        .map(|repo| RepoVersionsView {
            owner: repo.repo.owner.to_string(),
            name: repo.repo.name.to_string(),
            language: repo.language,
            title: repo.title,
            subject: repo.subject,
            flavor: repo.flavor,
            versions: repo.versions.into_iter().map(to_api_version).collect(),
        })
        .collect();
    VersionsView {
        project_books: answer.project_books,
        repos,
    }
}

fn to_api_version(version: AnsweredVersion) -> CatalogVersionView {
    let books = match version.books {
        VersionBooks::Books(set) => VersionBooksView::Books(set.into_iter().collect()),
        VersionBooks::NotBookScoped => VersionBooksView::NotBookScoped,
        VersionBooks::Unknown => VersionBooksView::Unknown,
    };
    let fit = version.fit.map(|fit| match fit {
        BookFit::Counted {
            have,
            total,
            missing,
        } => BookFitView::Counted {
            have: u32::try_from(have).unwrap_or(u32::MAX),
            total: u32::try_from(total).unwrap_or(u32::MAX),
            missing,
        },
        BookFit::NotBookScoped => BookFitView::NotBookScoped,
        BookFit::Unknown => BookFitView::Unknown,
    });
    CatalogVersionView {
        tag: version.tag.to_string(),
        sha: version.sha.to_hex(),
        released: version.released,
        books,
        fit,
    }
}

impl crate::app::App {
    fn answer_versions(
        &self,
        query: &VersionsQuery,
        at: Option<&Scope>,
    ) -> Result<VersionsView, ApiError> {
        let answer = if let Some(scope) = at {
            let session = self.read(scope)?;
            let read = session.read();
            let pins = crate::resources::project_pins(&read)?;
            let last_opened: BTreeMap<_, _> = self
                .inner
                .prefs
                .book_places(session.id())
                .into_iter()
                .map(|(book, wall)| (book, wall.0))
                .collect();
            let ordered_books = order_project_books(&read.projected_books(), &last_opened);
            let ctx = ProjectContext {
                ordered_books: &ordered_books,
                pins: pins.as_ref(),
            };
            self.inner.catalog.answer(query, Some(&ctx))
        } else {
            self.inner.catalog.answer(query, None)
        };
        Ok(to_api_view(answer))
    }
}

impl Handle<Versions> for crate::app::App {
    async fn handle(&self, req: Versions) -> Result<VersionsView, ApiError> {
        let (query, _) = parse_target(&req.target)?;
        self.answer_versions(&query, req.at.as_ref())
    }
}

impl crate::app::App {
    async fn gateways_view(&self, kind: Option<tc_api::home::ProjectKind>) -> GatewaysView {
        let installed = self.installed_pins().await.unwrap_or_default();
        let resource_kind = kind.map(|kind| match kind {
            tc_api::home::ProjectKind::Bible => tc_resources::ProjectKind::Bible,
            tc_api::home::ProjectKind::Stories => tc_resources::ProjectKind::Obs,
        });
        let list = self.inner.catalog.gateways(&installed);
        GatewaysView {
            gateways: list
                .into_iter()
                .map(|g| {
                    let downloaded = gateways::is_downloaded(&installed, &g, resource_kind);
                    GatewayListItem {
                        package: crate::resources::package(&g),
                        downloaded,
                    }
                })
                .collect(),
        }
    }
}

impl Handle<Gateways> for crate::app::App {
    async fn handle(&self, req: Gateways) -> Result<GatewaysView, ApiError> {
        Ok(self.gateways_view(req.kind).await)
    }
}

impl Handle<RefreshGateways> for crate::app::App {
    async fn handle(&self, req: RefreshGateways) -> Result<GatewaysView, ApiError> {
        self.inner
            .catalog
            .refresh(RefreshScope::Gateways)
            .await
            .map_err(CatalogError::into_api_error)?;
        Ok(self.gateways_view(req.kind).await)
    }
}

impl Handle<RefreshVersions> for crate::app::App {
    async fn handle(&self, req: RefreshVersions) -> Result<VersionsView, ApiError> {
        let (query, scope) = parse_target(&req.target)?;
        self.inner
            .catalog
            .refresh(scope)
            .await
            .map_err(CatalogError::into_api_error)?;
        self.answer_versions(&query, req.at.as_ref())
    }
}
