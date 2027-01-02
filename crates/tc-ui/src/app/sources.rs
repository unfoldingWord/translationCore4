//! Project settings (M7) and Get source texts (M8 steps 1 and 2), unit B9a: tC4's `st` and
//! `src` forms (`tC4:src/views/modals/ProjectSettings.jsx`, `SourceTexts.jsx`). Pure; the reads
//! and the download are the server's.

use tc_api::home::{HomeCard, ProjectKind};
use tc_api::ids::{JobId, ProjectRef, RequestId, Scope};
use tc_api::resources::{
    Downloaded, DownloadedPackage, GatewayPackage, PackageId, PackageRow, PackagesView, SourcesView,
};
use tc_api::settings::{GatewayCard, Save, SettingsView, ShownValues};
use tc_api::shown::{Direction, Known};
use tc_core::BookId;

use crate::app::forms::SCRIPT_FONTS;

/// The Checking language card while its read is out, or as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayState {
    /// `settings.gatewayLoading`.
    Loading,
    Read(GatewayCard),
    /// The read failed with the rest of the form: the card leaves its loading text.
    Failed,
}

/// tC4's `st`: what the dialog shows of one project, and the direction and font being chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsForm {
    pub project: ProjectRef,
    pub name: String,
    pub lang_name: String,
    pub code: String,
    pub dir: Direction,
    pub font: String,
    pub book_count: usize,
    pub kind: ProjectKind,
    /// The project's values have come: until then Save is disabled, so a save can never write
    /// the defaults over the project's real direction and font (tC4's D30 sweep).
    pub loaded: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub gateway: GatewayState,
    /// The direction and font the project held when they were read: what Save says the dialog
    /// showed (AD14).
    pub shown: Option<ShownValues>,
    /// The id of the save in flight or lost (A-27); an edit or an answer ends it.
    pub request: Option<RequestId>,
}

impl SettingsForm {
    /// The dialog as a card's Settings opens it (tC4 `performOpenSettings`): the card's name,
    /// code, direction and books at once, the rest when the read lands.
    pub fn of(card: &HomeCard) -> Self {
        let book_count = match &card.books {
            Known::Known(books) => books.len(),
            Known::Unknown => 0,
        };
        Self {
            project: card.project.clone(),
            name: card.name.clone(),
            lang_name: String::new(),
            code: match &card.tag {
                Known::Known(tag) => tag.clone(),
                Known::Unknown => String::new(),
            },
            dir: card.dir,
            font: SCRIPT_FONTS[0].to_owned(),
            book_count,
            kind: card.kind,
            loaded: false,
            busy: false,
            error: None,
            gateway: GatewayState::Loading,
            shown: None,
            request: None,
        }
    }

    /// The read of `project` landed. A read for a project whose Settings are no longer the
    /// ones open changes nothing (tC4 #641: a reply never lands on another project's form).
    pub fn read(&mut self, project: &ProjectRef, view: SettingsView) {
        if *project != self.project {
            return;
        }
        self.shown = Some(ShownValues {
            direction: view.direction,
            font: view.font.clone(),
        });
        self.dir = view.direction;
        self.font = view.font.unwrap_or_else(|| SCRIPT_FONTS[0].to_owned());
        self.lang_name = view.language_name;
        self.gateway = GatewayState::Read(view.gateway);
        self.loaded = true;
        self.error = None;
    }

    /// Updates only the checking-language card after an in-place gateway refresh, keeping any
    /// unsaved direction or font edits untouched (#1119).
    pub fn update_gateways(
        &mut self,
        project: &ProjectRef,
        gateway: tc_api::settings::GatewayCard,
    ) {
        if *project != self.project || !self.loaded {
            return;
        }
        self.gateway = GatewayState::Read(gateway);
    }

    /// The read of `project` failed: the reason shows and Save stays disabled.
    pub fn failed(&mut self, project: &ProjectRef, reason: String) {
        if *project != self.project {
            return;
        }
        self.loaded = false;
        self.error = Some(reason);
        self.gateway = GatewayState::Failed;
    }

    pub fn save_disabled(&self) -> bool {
        self.busy || !self.loaded
    }

    /// The press of Save changes (tC4 `saveSettings`): nothing while a save runs or before the
    /// project's values came; else the request, with the id of the attempt.
    pub fn press_save(&mut self, fresh: impl FnOnce() -> RequestId) -> Option<Save> {
        if self.save_disabled() {
            return None;
        }
        let shown = self.shown.clone()?;
        self.busy = true;
        self.error = None;
        Some(Save {
            request: *self.request.get_or_insert_with(fresh),
            project: self.project.clone(),
            shown,
            direction: self.dir,
            font: self.font.clone(),
        })
    }

    /// The server answered a save of `project`: a refusal's words stay in the dialog. A reply
    /// for another project's dialog changes nothing (tC4 #641).
    pub fn answered(&mut self, project: &ProjectRef, error: Option<String>) {
        if *project != self.project {
            return;
        }
        self.busy = false;
        self.request = None;
        self.error = error;
    }

    /// No answer came: the save may have been carried out, and the next press sends its id.
    pub fn lost(&mut self, project: &ProjectRef, error: String) {
        if *project == self.project {
            self.busy = false;
            self.error = Some(error);
        }
    }

    /// The direction or the font changed: a save of the new values is another request.
    pub fn edited(&mut self) {
        self.request = None;
    }

    /// The subtitle's book count is one book or many (`settings.subtitleOne`).
    pub fn one_book(&self) -> bool {
        self.book_count == 1
    }
}

/// What one download fetches, fixed at the press of Download
/// (INV-DOWNLOAD-NAMES-WHAT-IT-FETCHED): what the dialog shows afterwards never changes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The open the press was made in.
    pub at: Scope,
    pub gateway: GatewayPackage,
    pub book: BookId,
    pub repos: Vec<String>,
}

/// Where the computer's one download stands (tC4's `src.dl`). What it installs is for every
/// project, so it belongs to no open: the dialog of any project shows it and can cancel it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Dl {
    #[default]
    Idle,
    /// Download was pressed; the server has given no job yet.
    Starting { request: RequestId, what: Selection },
    /// `sources.progress` names the repository being fetched; before the first report,
    /// `sources.downloading`.
    Running {
        what: Selection,
        job: JobId,
        repo: Option<String>,
    },
    Finished {
        what: Selection,
        outcome: Downloaded,
    },
    /// The server's answer to the start was lost. The next press of the same selection sends
    /// `request` again, which the server's reply cache answers, so one job starts at most.
    Unanswered { request: RequestId, what: Selection },
}

/// How a download's job ended, when it did not fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DlEnd {
    Done(Downloaded),
    /// Cancelled, or the job is gone.
    Stopped,
}

/// One read of a package's rows: what it was started for, and its attempt
/// (INV-RESOURCE-ANSWER-HAS-AN-OWNER). Only the latest attempt's answer is shown, so an
/// earlier read of the same project, package and book never replaces a later one's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRead {
    pub project: ProjectRef,
    pub gateway: GatewayPackage,
    pub book: BookId,
    attempt: u64,
}

/// Active action on the computer's downloaded source packages (#1121).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PackageAction {
    #[default]
    Idle,
    Removing {
        request: RequestId,
        package: PackageId,
    },
    StartingUpdate {
        request: RequestId,
        package: PackageId,
    },
    Updating {
        package: PackageId,
        job: JobId,
    },
}

/// Latest outcome message for the downloaded source packages section (#1121).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageNotice {
    Removed { repo: String, version: String },
    Updated { repo: String },
    AlreadyLatest { repo: String },
    Error(String),
}

/// Computer-wide list of downloaded source packages and its active remove/update state (#1121).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DownloadedPackagesState {
    pub loaded: bool,
    pub list: Vec<DownloadedPackage>,
    pub unreadable: u32,
    pub action: PackageAction,
    pub notice: Option<PackageNotice>,
    read_seq: u64,
}

impl DownloadedPackagesState {
    #[must_use]
    pub fn busy(&self) -> bool {
        !matches!(self.action, PackageAction::Idle)
    }

    pub fn read_started(&mut self) -> u64 {
        self.read_seq += 1;
        self.read_seq
    }

    /// Stores a list reply only if it matches the latest request started.
    pub fn read_finished(&mut self, seq: u64, view: PackagesView) {
        if seq != self.read_seq {
            return;
        }
        self.loaded = true;
        self.list = view.packages;
        self.unreadable = view.unreadable;
    }

    pub fn remove_pressed(&mut self, pkg: PackageId, request: RequestId) -> bool {
        if self.busy() {
            return false;
        }
        self.notice = None;
        self.action = PackageAction::Removing {
            request,
            package: pkg,
        };
        true
    }

    pub fn remove_finished(
        &mut self,
        request: RequestId,
        result: Result<(String, String), String>,
    ) {
        if !matches!(&self.action, PackageAction::Removing { request: r, .. } if *r == request) {
            return;
        }
        self.action = PackageAction::Idle;
        self.notice = Some(match result {
            Ok((repo, version)) => PackageNotice::Removed { repo, version },
            Err(reason) => PackageNotice::Error(reason),
        });
    }

    pub fn update_pressed(&mut self, pkg: PackageId, request: RequestId) -> bool {
        if self.busy() {
            return false;
        }
        self.notice = None;
        self.action = PackageAction::StartingUpdate {
            request,
            package: pkg,
        };
        true
    }

    #[must_use]
    pub fn starting_update(&self) -> Option<(RequestId, PackageId)> {
        match &self.action {
            PackageAction::StartingUpdate { request, package } => Some((*request, package.clone())),
            PackageAction::Idle
            | PackageAction::Removing { .. }
            | PackageAction::Updating { .. } => None,
        }
    }

    pub fn update_not_sent(&mut self) {
        if matches!(self.action, PackageAction::StartingUpdate { .. }) {
            self.action = PackageAction::Idle;
        }
    }

    pub fn update_asked_again(&mut self, request: RequestId, next: RequestId) {
        if let PackageAction::StartingUpdate { request: sent, .. } = &mut self.action
            && *sent == request
        {
            *sent = next;
        }
    }

    pub fn update_started(&mut self, request: RequestId, job: JobId) {
        if let PackageAction::StartingUpdate {
            request: sent,
            package,
        } = &self.action
            && *sent == request
        {
            self.action = PackageAction::Updating {
                package: package.clone(),
                job,
            };
        }
    }

    pub fn update_refused(&mut self, request: RequestId, reason: Option<String>) {
        if matches!(&self.action, PackageAction::StartingUpdate { request: sent, .. } if *sent == request)
        {
            self.action = PackageAction::Idle;
            if let Some(reason) = reason {
                self.notice = Some(PackageNotice::Error(reason));
            }
        }
    }

    pub fn update_failed(&mut self, job: JobId, retry: RequestId) {
        if let PackageAction::Updating {
            package,
            job: running,
        } = &self.action
            && *running == job
        {
            self.action = PackageAction::StartingUpdate {
                request: retry,
                package: package.clone(),
            };
        }
    }

    pub fn update_ended(&mut self, job: JobId, end: &DlEnd) {
        let PackageAction::Updating {
            package,
            job: running,
        } = &self.action
        else {
            return;
        };
        if *running != job {
            return;
        }
        let repo = package.repo.clone();
        self.action = PackageAction::Idle;
        self.notice = match end {
            DlEnd::Done(Downloaded::Fetched) => Some(PackageNotice::Updated { repo }),
            DlEnd::Done(Downloaded::AlreadyHere) => Some(PackageNotice::AlreadyLatest { repo }),
            DlEnd::Stopped => None,
        };
    }

    #[must_use]
    pub fn updating_job(&self) -> Option<JobId> {
        match &self.action {
            PackageAction::Updating { job, .. } => Some(*job),
            PackageAction::Idle
            | PackageAction::Removing { .. }
            | PackageAction::StartingUpdate { .. } => None,
        }
    }
}

/// tC4's `src`: kept across the dialog's openings, as tC4 keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcesForm {
    /// The open the dialog was last opened in. A package's rows depend on the project (a
    /// Bible's differ from a story project's), so they are kept only for this one.
    open: Option<Scope>,
    /// Step 1's packages, with the open they were read for
    /// (INV-RESOURCE-ANSWER-HAS-AN-OWNER): another open never reads them as its own.
    packages: Option<(Scope, SourcesView)>,
    /// Computer-wide downloaded source packages (#1121).
    pub downloaded: DownloadedPackagesState,
    /// Step 2's package, once one is chosen.
    pub gateway: Option<GatewayPackage>,
    pub book: BookId,
    pub rows: Vec<PackageRow>,
    /// The row keys the person turned off.
    pub exclude: std::collections::BTreeSet<String>,
    pub loading: bool,
    pub error: Option<String>,
    /// The person answered Not now to the internet question: the catalog was not read.
    pub needs_internet: bool,
    /// The attempt of the latest read of the rows (`CatalogRead`).
    read: u64,
    dl: Dl,
}

impl Default for SourcesForm {
    fn default() -> Self {
        Self {
            open: None,
            packages: None,
            downloaded: DownloadedPackagesState::default(),
            gateway: None,
            book: BookId::Titus,
            rows: Vec::new(),
            exclude: std::collections::BTreeSet::new(),
            loading: false,
            error: None,
            needs_internet: false,
            read: 0,
            dl: Dl::Idle,
        }
    }
}

impl SourcesForm {
    /// The dialog opens in `at` (INV-RESOURCE-ANSWER-HAS-AN-OWNER). In another project than
    /// last time it starts at step 1: the package, its rows and what was left out were read and
    /// chosen for the other one. In another open of the same project the choices stay, as tC4
    /// keeps them, but no read started before is answered (#982 requirement 8): true when the
    /// chosen package's rows were still being read, so this open reads them again. A download
    /// under way is the computer's and stays.
    pub fn opened(&mut self, at: &Scope) -> bool {
        let before = self.open.replace(at.clone());
        if before.as_ref() == Some(at) {
            return false;
        }
        self.read += 1;
        if before.is_some_and(|open| open.project == at.project) {
            return self.loading && self.gateway.is_some();
        }
        self.gateway = None;
        self.rows.clear();
        self.exclude.clear();
        self.loading = false;
        self.error = None;
        self.needs_internet = false;
        self.chose();
        false
    }

    /// Whether a row is in the download: a fixed row always is.
    pub fn on(&self, row: &PackageRow) -> bool {
        row.role.fixed() || !self.exclude.contains(&row.key())
    }

    /// A row's card was clicked (tC4 `toggleSourceRow`). A fixed row is not a choice.
    pub fn toggle(&mut self, row: &PackageRow) {
        if row.role.fixed() {
            return;
        }
        let key = row.key();
        if !self.exclude.remove(&key) {
            self.exclude.insert(key);
        }
        self.chose();
    }

    /// The repositories a download fetches, in the rows' order.
    pub fn chosen(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|row| self.on(row))
            .map(|row| row.repo.clone())
            .collect()
    }

    /// A package was chosen (tC4 `pickGateway`).
    pub fn pick(&mut self, gateway: GatewayPackage) {
        self.gateway = Some(gateway);
        self.chose();
        self.reading();
    }

    /// "Change language" (tC4 `changeGateway`): back to step 1.
    pub fn change_gateway(&mut self) {
        self.gateway = None;
        self.rows.clear();
        self.error = None;
        self.chose();
    }

    /// Another book (tC4 `setSourceBook`).
    pub fn set_book(&mut self, book: BookId) {
        self.book = book;
        self.chose();
        self.reading();
    }

    fn reading(&mut self) {
        self.loading = true;
        self.error = None;
        self.rows.clear();
        self.needs_internet = false;
    }

    /// The rows of the chosen package and book are read now, for `project`: the read to answer
    /// with, or `None` when no package is chosen. Every earlier read's answer is dropped from
    /// here on.
    pub fn catalog_started(&mut self, project: ProjectRef) -> Option<CatalogRead> {
        let gateway = self.gateway.clone()?;
        self.read += 1;
        self.loading = true;
        self.needs_internet = false;
        Some(CatalogRead {
            project,
            gateway,
            book: self.book,
            attempt: self.read,
        })
    }

    /// Whether the answer to `read` is what the dialog waits for now: the project, package
    /// and book it shows, and its latest read of them.
    fn reads(&self, read: &CatalogRead) -> bool {
        self.open.as_ref().map(|open| &open.project) == Some(&read.project)
            && self.gateway.as_ref() == Some(&read.gateway)
            && self.book == read.book
            && self.read == read.attempt
    }

    /// The rows of `read` came. Rows for a project, a package or a book the person has left
    /// meanwhile, or for a read a later one has replaced, are not shown.
    pub fn rows_read(&mut self, read: &CatalogRead, rows: Vec<PackageRow>) {
        if !self.reads(read) {
            return;
        }
        self.loading = false;
        self.rows = rows;
    }

    /// The catalog could not be read for `read`: `sources.catalogError`'s reason.
    pub fn rows_failed(&mut self, read: &CatalogRead, reason: String) {
        if !self.reads(read) {
            return;
        }
        self.loading = false;
        self.error = Some(reason);
    }

    /// Not now to the internet question: nothing was read (tC4's `needsInternet`).
    pub fn not_read(&mut self) {
        self.loading = false;
        self.rows.clear();
        self.needs_internet = true;
    }

    /// What Download would fetch now, pressed in `at`: nothing without a package or a row.
    fn selection(&self, at: &Scope) -> Option<Selection> {
        let repos = self.chosen();
        let gateway = self.gateway.clone().filter(|_| !repos.is_empty())?;
        Some(Selection {
            at: at.clone(),
            gateway,
            book: self.book,
            repos,
        })
    }

    /// Where the download stands.
    pub fn dl(&self) -> &Dl {
        &self.dl
    }

    /// Whether a download is under way (INV-BUSY-ENDS-WITH-ITS-WORK): from the press until its
    /// job ends, whatever the dialog shows meanwhile.
    pub fn downloading(&self) -> bool {
        matches!(self.dl, Dl::Starting { .. } | Dl::Running { .. })
    }

    /// Whether the download has a line to show: under way, or finished and not yet followed
    /// by a choice. Step 1 keeps its footer for it, so a download that ends there is still
    /// named (#982 requirement 5).
    pub fn has_line(&self) -> bool {
        matches!(
            self.dl,
            Dl::Starting { .. } | Dl::Running { .. } | Dl::Finished { .. }
        ) || matches!(
            self.downloaded.action,
            PackageAction::StartingUpdate { .. } | PackageAction::Updating { .. }
        )
    }

    /// Whether the footer offers Download in `here`: a package with rows, no download under
    /// way, and not the selection that just finished in this open. A download fetches at the
    /// open project's pins, so one that finished in another open says nothing about this one.
    pub fn can_download(&self, here: Option<&Scope>) -> bool {
        let Some(now) = here.and_then(|at| self.selection(at)) else {
            return false;
        };
        match &self.dl {
            Dl::Idle | Dl::Unanswered { .. } => true,
            Dl::Starting { .. } | Dl::Running { .. } => false,
            Dl::Finished { what, .. } => *what != now,
        }
    }

    /// Download was pressed in `at`: the selection it fetches and the request to send it as,
    /// or `None` when it is not offered. `fresh` is the request of a new attempt; a press that
    /// follows a lost answer for the same selection sends that attempt's request again.
    pub fn download_pressed(
        &mut self,
        at: &Scope,
        fresh: RequestId,
    ) -> Option<(RequestId, Selection)> {
        if !self.can_download(Some(at)) {
            return None;
        }
        let what = self.selection(at)?;
        let request = match &self.dl {
            Dl::Unanswered {
                request,
                what: lost,
            } if *lost == what => *request,
            Dl::Idle
            | Dl::Unanswered { .. }
            | Dl::Starting { .. }
            | Dl::Running { .. }
            | Dl::Finished { .. } => fresh,
        };
        self.error = None;
        self.dl = Dl::Starting {
            request,
            what: what.clone(),
        };
        Some((request, what))
    }

    /// The press that waits to be sent, once the internet is on.
    pub fn starting(&self) -> Option<(RequestId, Selection)> {
        match &self.dl {
            Dl::Starting { request, what } => Some((*request, what.clone())),
            Dl::Idle | Dl::Running { .. } | Dl::Finished { .. } | Dl::Unanswered { .. } => None,
        }
    }

    /// Whether `what` is the package and book the dialog shows.
    fn shows(&self, what: &Selection) -> bool {
        self.gateway.as_ref() == Some(&what.gateway) && self.book == what.book
    }

    /// Not now at the internet question: nothing was sent.
    pub fn download_not_sent(&mut self) {
        if matches!(self.dl, Dl::Starting { .. }) {
            self.dl = Dl::Idle;
        }
    }

    /// The internet question was asked again for `request`: the same selection waits for its
    /// answer, to be sent as `next`.
    pub fn download_asked_again(&mut self, request: RequestId, next: RequestId) {
        if let Dl::Starting { request: sent, .. } = &mut self.dl
            && *sent == request
        {
            *sent = next;
        }
    }

    /// The server started `job` for `request`.
    pub fn download_started(&mut self, request: RequestId, job: JobId) {
        if let Dl::Starting {
            request: sent,
            what,
        } = &self.dl
            && *sent == request
        {
            self.dl = Dl::Running {
                what: what.clone(),
                job,
                repo: None,
            };
        }
    }

    /// The server refused `request`: `reason` in tC4's words, or `None` when the open it was
    /// pressed in is not on screen. The next press is a new attempt.
    pub fn download_refused(&mut self, request: RequestId, reason: Option<String>) {
        if let Dl::Starting {
            request: sent,
            what,
        } = &self.dl
            && *sent == request
        {
            if self.shows(what) && reason.is_some() {
                self.error = reason;
            }
            self.dl = Dl::Idle;
        }
    }

    /// No answer came for `request`: it may have reached the server.
    pub fn download_unanswered(&mut self, request: RequestId, reason: Option<String>) {
        if let Dl::Starting {
            request: sent,
            what,
        } = &self.dl
            && *sent == request
        {
            if self.shows(what) && reason.is_some() {
                self.error = reason;
            }
            self.dl = Dl::Unanswered {
                request,
                what: what.clone(),
            };
        }
    }

    /// `job` installs `repo` now.
    pub fn download_progress(&mut self, job: JobId, repo: String) {
        if let Dl::Running {
            job: running,
            repo: shown,
            ..
        } = &mut self.dl
            && *running == job
        {
            *shown = Some(repo);
        }
    }

    /// `job` ended without a failure: the download is under way no more.
    pub fn download_ended(&mut self, job: JobId, end: DlEnd) {
        let Dl::Running {
            what, job: running, ..
        } = &self.dl
        else {
            return;
        };
        if *running != job {
            return;
        }
        let what = what.clone();
        self.dl = match end {
            DlEnd::Done(outcome) => Dl::Finished { what, outcome },
            DlEnd::Stopped => Dl::Idle,
        };
    }

    /// `job` failed. Its selection waits as `retry` until the failure is sorted, which the
    /// caller does at once: the internet question sends it again or drops it
    /// (`download_not_sent`), and any other failure refuses it (`download_refused`). No path
    /// leaves it waiting.
    pub fn download_failed(&mut self, job: JobId, retry: RequestId) {
        if let Dl::Running {
            what, job: running, ..
        } = &self.dl
            && *running == job
        {
            self.dl = Dl::Starting {
                request: retry,
                what: what.clone(),
            };
        }
    }

    /// The person chose again: a finished download's line goes, and Download is offered for
    /// what is chosen now. A download under way is not touched.
    fn chose(&mut self) {
        if matches!(self.dl, Dl::Finished { .. }) {
            self.dl = Dl::Idle;
        }
    }

    /// Step 1's packages of `here`, the open on screen: none until its own read comes.
    pub fn packages(&self, here: Option<&Scope>) -> Option<&SourcesView> {
        self.packages
            .as_ref()
            .filter(|(at, _)| Some(at) == here)
            .map(|(_, view)| view)
    }

    /// The packages of `at` were read. Reads of two opens can come in either order: each
    /// keeps its owner, so the later one never passes for the open on screen.
    pub fn packages_read(&mut self, at: Scope, view: SourcesView) {
        self.packages = Some((at, view));
    }

    /// Whether `gateway` is the checking language of `here`.
    pub fn is_current(&self, here: Option<&Scope>, gateway: &GatewayPackage) -> bool {
        self.packages(here)
            .and_then(|p| p.current.as_ref())
            .is_some_and(|current| current.is_same_package(&gateway.gateway))
    }

    /// Whether this computer holds `gateway`'s whole suite (tC4 `isCheckableGateway`).
    pub fn is_checkable(&self, here: Option<&Scope>, gateway: &GatewayPackage) -> bool {
        self.packages(here).is_some_and(|p| match &p.checkable {
            tc_api::resources::FromInstalls::Listed(keys) => keys.contains(&gateway.gateway),
            tc_api::resources::FromInstalls::Failed { .. } => false,
        })
    }
}
