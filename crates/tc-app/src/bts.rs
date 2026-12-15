//! BT Servant application service (J33, #1116): consent gate, single in-flight ask,
//! SSE streaming, and lifecycle cancellation.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tc_api::ApiError;
use tc_api::bts::{
    ActiveAskView, Ask, AskStarted, BtsAskId, BtsEvent, BtsFailureKind, BtsPlace, BtsScope,
    BtsStatusView, BtsTurn, BtsTurnOutcome, BtsUnfinishedReason, Clear, ClearView, Stop, StopView,
    ThreadNotice, ThreadQuery, ThreadView,
};
use tc_api::event::Event;
use tc_api::ids::ProjectId;
use tc_api::refusal::{BtsRefusal, Refusal};
use tc_bts::{
    AskStream, Bts, BtsClient, BtsError, BtsKey, BtsUserId, Place, Question, StreamEvent,
};
use tc_core::{ChapterNo, FrameNo, VerseNo};
use tc_door43::InternetSwitch;
use tc_journal::fold::ProjectKind;
use tokio::sync::{oneshot, watch};

use crate::app::{App, BtsSource, lock};
use crate::bts_threads::{
    ClearOutcome, FinalOutcome, LoadNotice, Outcome, ThreadKey, ThreadScope, ThreadStore,
    TurnTicket, UnfinishedReason,
};
use crate::clock::Clock;
use crate::events::EventBus;
use crate::prefs::{AppDataFiles, AppDataPath, write_file};
use crate::reports::{ReportLog, ReportOp, ReportOutcome, facts};

const NOTICE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoticeFile {
    v: u32,
    told: bool,
    at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelReason {
    Stop,
    Clear,
    Offline,
    SessionClosed,
    Quit,
}

struct ActiveSlot {
    ask: BtsAskId,
    project: ProjectId,
    scope: BtsScope,
    place: BtsPlace,
    question: String,
    so_far: String,
    queued: bool,
    cancel: Option<oneshot::Sender<CancelReason>>,
    done: watch::Receiver<bool>,
}

/// Releases the active ask slot and notifies waiters if the task exits or panics.
struct ActiveGuard {
    service: Arc<BtsState>,
    ask: BtsAskId,
    done_tx: watch::Sender<bool>,
}

impl ActiveGuard {
    fn release_slot(&self) {
        let mut active = lock(&self.service.active);
        if active.as_ref().is_some_and(|slot| slot.ask == self.ask) {
            *active = None;
        }
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.release_slot();
        self.done_tx.send_replace(true);
    }
}

struct BtsState {
    client: Bts,
    stories_enabled: bool,
    files: Arc<dyn AppDataFiles>,
    reports: ReportLog,
    clock: Arc<dyn Clock>,
    bus: EventBus,
    threads: ThreadStore,
    notice_told: AtomicBool,
    next_ask: AtomicU64,
    active: Mutex<Option<ActiveSlot>>,
}

/// Application-wide BT Servant service owned by [`App`].
#[derive(Clone)]
pub struct BtsService {
    state: Arc<BtsState>,
}

impl BtsService {
    #[expect(
        clippy::too_many_arguments,
        reason = "wires BT Servant dependencies once at App::start"
    )]
    pub(crate) fn open(
        source: &BtsSource,
        stories_enabled: bool,
        installation_secret: &[u8; 32],
        internet: InternetSwitch,
        files: Arc<dyn AppDataFiles>,
        reports: &ReportLog,
        clock: &Arc<dyn Clock>,
        bus: EventBus,
        threads: ThreadStore,
    ) -> Self {
        let client = build_client(source, installation_secret, internet);
        let notice_told = read_notice_sync(files.as_ref(), reports, clock.as_ref());
        Self {
            state: Arc::new(BtsState {
                client,
                stories_enabled,
                files,
                reports: reports.clone(),
                clock: clock.clone(),
                bus,
                threads,
                notice_told: AtomicBool::new(notice_told),
                next_ask: AtomicU64::new(1),
                active: Mutex::new(None),
            }),
        }
    }

    pub fn status(&self) -> BtsStatusView {
        BtsStatusView {
            available: !matches!(self.state.client, Bts::NotSetUp),
            told: self.state.notice_told.load(Ordering::SeqCst),
            stories_enabled: self.state.stories_enabled,
        }
    }

    /// Signals any active ask to stop immediately when the internet switch turns off.
    pub fn cancel_offline(&self) {
        let mut active = lock(&self.state.active);
        if let Some(slot) = active.as_mut()
            && let Some(tx) = slot.cancel.take()
        {
            let _ = tx.send(CancelReason::Offline);
        }
    }

    /// Cancels an active ask if it belongs to `project` and waits for it to finish.
    pub async fn cancel_project(&self, project: &ProjectId) {
        self.cancel_where(|active_project| active_project == project)
            .await;
    }

    /// Cancels an active ask if it belongs to any project other than `keep` and waits for it to finish.
    pub async fn cancel_other_projects(&self, keep: &ProjectId) {
        self.cancel_where(|active_project| active_project != keep)
            .await;
    }

    async fn cancel_where(&self, matches: impl FnOnce(&ProjectId) -> bool) {
        let done = {
            let mut active = lock(&self.state.active);
            match active.as_mut() {
                Some(slot) if matches(&slot.project) => {
                    if let Some(tx) = slot.cancel.take() {
                        let _ = tx.send(CancelReason::SessionClosed);
                    }
                    Some(slot.done.clone())
                }
                _ => None,
            }
        };
        if let Some(mut done) = done {
            let _ = done.wait_for(|v| *v).await;
        }
    }

    /// Cancels any active ask on app shutdown and waits for persistence to settle.
    pub async fn cancel_and_wait_quit(&self) {
        let done = {
            let mut active = lock(&self.state.active);
            if let Some(slot) = active.as_mut() {
                if let Some(tx) = slot.cancel.take() {
                    let _ = tx.send(CancelReason::Quit);
                }
                Some(slot.done.clone())
            } else {
                None
            }
        };
        if let Some(mut done) = done {
            let _ = done.wait_for(|v| *v).await;
        }
    }

    #[cfg(feature = "test-hooks")]
    pub(crate) async fn reset(&self) {
        self.cancel_and_wait_quit().await;
        let _ = crate::prefs::remove_file(&self.state.files, AppDataPath::bts_notice()).await;
        self.state.notice_told.store(false, Ordering::SeqCst);
    }
}

fn build_client(source: &BtsSource, secret: &[u8; 32], internet: InternetSwitch) -> Bts {
    match source {
        BtsSource::FromBuild => Bts::from_build(secret, internet),
        BtsSource::NotSetUp => Bts::NotSetUp,
        BtsSource::Override(over) => {
            let Some(key) = BtsKey::new(&over.key) else {
                return Bts::NotSetUp;
            };
            let user = BtsUserId::from_installation_secret(secret);
            match BtsClient::new(over.api.clone(), key, user, internet) {
                Ok(client) => Bts::Ready(client),
                Err(_) => Bts::NotSetUp,
            }
        }
    }
}

fn read_notice_sync(files: &dyn AppDataFiles, reports: &ReportLog, clock: &dyn Clock) -> bool {
    let path = AppDataPath::bts_notice();
    match files.read(&path) {
        Ok(Some(bytes)) => match serde_json::from_slice::<NoticeFile>(&bytes) {
            Ok(file) if file.v == NOTICE_VERSION && file.told => true,
            Ok(_) | Err(_) => {
                let now = clock.now();
                reports.add(
                    ReportOp::PrefsWrite,
                    ReportOutcome::Failed {
                        reason: format!("{} could not be read", path.as_str()),
                    },
                    facts(json!({ "file": path.as_str() })),
                    now,
                    now,
                );
                false
            }
        },
        Ok(None) => false,
        Err(err) => {
            let now = clock.now();
            reports.add(
                ReportOp::PrefsWrite,
                ReportOutcome::Failed {
                    reason: format!("{} {err}", path.as_str()),
                },
                facts(json!({ "file": path.as_str() })),
                now,
                now,
            );
            false
        }
    }
}

impl App {
    /// Single entry point for asking BT Servant (`INV-BTS-TOLD-BEFORE-FIRST-SEND`,
    /// `INV-BTS-ONE-ASK-AT-A-TIME`, `INV-BTS-STORIES-WAIT-FOR-THE-GATE`).
    pub async fn bts_ask(&self, req: Ask) -> Result<AskStarted, ApiError> {
        let session = self.read(&req.at)?;
        let project_id = session.id().clone();
        let project_kind = session.handle().facts().kind;
        let bts = &self.inner.bts.state;

        validate_place_for_project(req.place, project_kind, bts.stories_enabled)?;
        if matches!(bts.client, Bts::NotSetUp) {
            return Err(ApiError::Refused(Refusal::Bts(BtsRefusal::NotSetUp)));
        }
        let needs_notice_write = !bts.notice_told.load(Ordering::SeqCst);
        if needs_notice_write && !req.told {
            return Err(ApiError::Refused(Refusal::Bts(BtsRefusal::NeedsNotice)));
        }

        let place = to_bts_place(req.place)?;
        let question = Question::new(req.question.as_str()).map_err(|e| ApiError::BadRequest {
            field: "question".to_owned(),
            reason: e.to_string(),
        })?;
        let scope = req.place.scope();

        // Reserve the single active ask slot before any async write or network send.
        let ask_id = BtsAskId::new(bts.next_ask.fetch_add(1, Ordering::SeqCst));
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let (done_tx, done_rx) = watch::channel(false);
        {
            let mut active = lock(&bts.active);
            if active.is_some() {
                return Err(ApiError::Refused(Refusal::Bts(BtsRefusal::Busy)));
            }
            *active = Some(ActiveSlot {
                ask: ask_id,
                project: project_id.clone(),
                scope,
                place: req.place,
                question: req.question.as_str().to_owned(),
                so_far: String::new(),
                queued: false,
                cancel: Some(cancel_tx),
                done: done_rx,
            });
        }
        let guard = ActiveGuard {
            service: bts.clone(),
            ask: ask_id,
            done_tx,
        };

        if needs_notice_write {
            persist_notice(bts).await;
        }

        let key = ThreadKey::for_place(project_id.clone(), &place);
        let loaded = bts.threads.load(&key).await;
        let history = loaded.thread.history();
        let added = bts
            .threads
            .add(&key, place, question.clone())
            .await
            .map_err(|e| {
                self.internal(
                    "could not add BT Servant question to thread",
                    facts(json!({ "reason": e.to_string() })),
                )
            })?;
        let kept = added.kept.is_kept();
        let notice = added.notice.or(loaded.notice).as_ref().map(map_notice);

        let bts_ask = tc_bts::Ask {
            place,
            question,
            history,
        };
        tokio::spawn(run_ask(
            bts.clone(),
            guard,
            ask_id,
            project_id,
            scope,
            bts_ask,
            added.ticket,
            cancel_rx,
        ));

        Ok(AskStarted {
            ask: ask_id,
            kept,
            notice,
        })
    }
}

async fn persist_notice(bts: &BtsState) {
    let path = AppDataPath::bts_notice();
    let payload = NoticeFile {
        v: NOTICE_VERSION,
        told: true,
        at: tc_store::appdata::rfc3339(tc_journal::WallTime(bts.clock.now().0)),
    };
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    match write_file(&bts.files, path.clone(), bytes).await {
        Ok(_) => {
            bts.notice_told.store(true, Ordering::SeqCst);
            bts.bus.publish(Event::Bts(BtsEvent::NoticeAccepted));
        }
        Err(err) => {
            let now = bts.clock.now();
            bts.reports.add(
                ReportOp::PrefsWrite,
                ReportOutcome::Failed {
                    reason: format!("{} {err}", path.as_str()),
                },
                facts(json!({ "file": path.as_str() })),
                now,
                now,
            );
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "task owns the active slot guard, cancel receiver, and turn ticket"
)]
async fn run_ask(
    bts: Arc<BtsState>,
    guard: ActiveGuard,
    ask: BtsAskId,
    project: ProjectId,
    scope: BtsScope,
    request: tc_bts::Ask,
    ticket: TurnTicket,
    mut cancel_rx: oneshot::Receiver<CancelReason>,
) {
    let stream_res = tokio::select! {
        biased;
        reason = &mut cancel_rx => {
            let cancel = reason.unwrap_or(CancelReason::Stop);
            finish_cancelled(&bts, &guard, ask, project, scope, ticket, String::new(), None, cancel).await;
            return;
        }
        res = bts.client.ask(request) => res,
    };

    let mut stream = match stream_res {
        Ok(stream) => stream,
        Err(err) => {
            let failure = map_failure(&err);
            let finished = bts
                .threads
                .finish(
                    ticket,
                    FinalOutcome::Unfinished {
                        text: String::new(),
                        why: UnfinishedReason::from(&err),
                    },
                )
                .await;
            guard.release_slot();
            bts.bus.publish(Event::Bts(BtsEvent::Failed {
                ask,
                project,
                scope,
                so_far: String::new(),
                reason: failure,
                kept: finished.kept.is_kept(),
                notice: finished.notice.as_ref().map(map_notice),
            }));
            return;
        }
    };

    let mut so_far = String::new();
    loop {
        let next = tokio::select! {
            biased;
            reason = &mut cancel_rx => {
                let cancel = reason.unwrap_or(CancelReason::Stop);
                finish_cancelled(&bts, &guard, ask, project, scope, ticket, so_far, Some(stream), cancel).await;
                return;
            }
            ev = stream.next() => ev,
        };

        match next {
            Some(Ok(StreamEvent::Queued)) => {
                {
                    let mut active = lock(&bts.active);
                    if let Some(slot) = active.as_mut()
                        && slot.ask == ask
                    {
                        slot.queued = true;
                    }
                }
                bts.bus.publish(Event::Bts(BtsEvent::Queued {
                    ask,
                    project: project.clone(),
                    scope,
                }));
            }
            Some(Ok(StreamEvent::Working { .. })) => {
                {
                    let mut active = lock(&bts.active);
                    if let Some(slot) = active.as_mut()
                        && slot.ask == ask
                    {
                        slot.queued = false;
                    }
                }
                bts.bus.publish(Event::Bts(BtsEvent::Working {
                    ask,
                    project: project.clone(),
                    scope,
                }));
            }
            Some(Ok(StreamEvent::Piece(text))) => {
                so_far.push_str(&text);
                {
                    let mut active = lock(&bts.active);
                    if let Some(slot) = active.as_mut()
                        && slot.ask == ask
                    {
                        slot.queued = false;
                        slot.so_far.push_str(&text);
                    }
                }
                bts.bus.publish(Event::Bts(BtsEvent::Piece {
                    ask,
                    project: project.clone(),
                    scope,
                    text,
                }));
            }
            Some(Ok(StreamEvent::Complete(answer))) => {
                let finished = bts
                    .threads
                    .finish(ticket, FinalOutcome::Answered(answer.clone()))
                    .await;
                guard.release_slot();
                bts.bus.publish(Event::Bts(BtsEvent::Done {
                    ask,
                    project,
                    scope,
                    answer,
                    kept: finished.kept.is_kept(),
                    notice: finished.notice.as_ref().map(map_notice),
                }));
                return;
            }
            Some(Err(failure)) => {
                let text = if failure.so_far.is_empty() {
                    so_far
                } else {
                    failure.so_far
                };
                let finished = bts
                    .threads
                    .finish(
                        ticket,
                        FinalOutcome::Unfinished {
                            text: text.clone(),
                            why: UnfinishedReason::from(&failure.error),
                        },
                    )
                    .await;
                guard.release_slot();
                bts.bus.publish(Event::Bts(BtsEvent::Failed {
                    ask,
                    project,
                    scope,
                    so_far: text,
                    reason: map_failure(&failure.error),
                    kept: finished.kept.is_kept(),
                    notice: finished.notice.as_ref().map(map_notice),
                }));
                return;
            }
            None => return,
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "cancellation helper shares ask identity, ticket, partial text, and optional stream"
)]
async fn finish_cancelled(
    bts: &BtsState,
    guard: &ActiveGuard,
    ask: BtsAskId,
    project: ProjectId,
    scope: BtsScope,
    ticket: TurnTicket,
    so_far: String,
    stream: Option<AskStream>,
    cancel: CancelReason,
) {
    let so_far = match stream {
        Some(s) => {
            let state = s.stop();
            let stopped_text = state.so_far();
            if stopped_text.is_empty() {
                so_far
            } else {
                stopped_text.to_owned()
            }
        }
        None => so_far,
    };

    match cancel {
        CancelReason::Offline => {
            let finished = bts
                .threads
                .finish(
                    ticket,
                    FinalOutcome::Unfinished {
                        text: so_far.clone(),
                        why: UnfinishedReason::Offline,
                    },
                )
                .await;
            guard.release_slot();
            bts.bus.publish(Event::Bts(BtsEvent::Failed {
                ask,
                project,
                scope,
                so_far,
                reason: BtsFailureKind::Offline,
                kept: finished.kept.is_kept(),
                notice: finished.notice.as_ref().map(map_notice),
            }));
        }
        // Clear stops first (#1116): if removing the thread then fails, the partial answer is
        // still under its question, marked Stopped, instead of a bare `Asked` turn.
        CancelReason::Stop
        | CancelReason::SessionClosed
        | CancelReason::Quit
        | CancelReason::Clear => {
            let finished = bts
                .threads
                .finish(
                    ticket,
                    FinalOutcome::Unfinished {
                        text: so_far.clone(),
                        why: UnfinishedReason::Stopped,
                    },
                )
                .await;
            guard.release_slot();
            bts.bus.publish(Event::Bts(BtsEvent::Stopped {
                ask,
                project,
                scope,
                so_far,
                kept: finished.kept.is_kept(),
                notice: finished.notice.as_ref().map(map_notice),
            }));
        }
    }
}

impl crate::dispatch::Handle<ThreadQuery> for App {
    async fn handle(&self, req: ThreadQuery) -> Result<ThreadView, ApiError> {
        let session = self.read(&req.at)?;
        let project_id = session.id().clone();
        let project_kind = session.handle().facts().kind;
        let bts = &self.inner.bts.state;

        validate_scope_for_project(req.scope, project_kind, bts.stories_enabled)?;
        let key = ThreadKey {
            project: project_id.clone(),
            scope: to_thread_scope(req.scope),
        };
        let loaded = bts.threads.load(&key).await;
        let active = {
            let slot = lock(&bts.active);
            slot.as_ref()
                .filter(|s| s.project == project_id && s.scope == req.scope)
                .map(|s| ActiveAskView {
                    ask: s.ask,
                    project: s.project.clone(),
                    scope: s.scope,
                    place: s.place,
                    question: s.question.clone(),
                    so_far: s.so_far.clone(),
                    queued: s.queued,
                })
        };
        Ok(ThreadView {
            status: self.inner.bts.status(),
            turns: loaded.thread.turns().iter().map(map_turn).collect(),
            active,
            notice: loaded.notice.as_ref().map(map_notice),
        })
    }
}

impl crate::dispatch::Handle<Ask> for App {
    async fn handle(&self, req: Ask) -> Result<AskStarted, ApiError> {
        self.bts_ask(req).await
    }
}

impl crate::dispatch::Handle<Stop> for App {
    async fn handle(&self, req: Stop) -> Result<StopView, ApiError> {
        let bts = &self.inner.bts.state;
        let done = {
            let mut active = lock(&bts.active);
            match active.as_mut() {
                Some(slot) if req.ask.is_none_or(|id| id == slot.ask) => {
                    if let Some(tx) = slot.cancel.take() {
                        let _ = tx.send(CancelReason::Stop);
                    }
                    Some(slot.done.clone())
                }
                _ => None,
            }
        };
        let Some(mut done) = done else {
            return Ok(StopView { stopped: false });
        };
        let _ = done.wait_for(|v| *v).await;
        Ok(StopView { stopped: true })
    }
}

impl crate::dispatch::Handle<Clear> for App {
    async fn handle(&self, req: Clear) -> Result<ClearView, ApiError> {
        let session = self.read(&req.at)?;
        let project_id = session.id().clone();
        let project_kind = session.handle().facts().kind;
        let bts = &self.inner.bts.state;

        validate_scope_for_project(req.scope, project_kind, bts.stories_enabled)?;
        let done = {
            let mut active = lock(&bts.active);
            match active.as_mut() {
                Some(slot) if slot.project == project_id && slot.scope == req.scope => {
                    if let Some(tx) = slot.cancel.take() {
                        let _ = tx.send(CancelReason::Clear);
                    }
                    Some(slot.done.clone())
                }
                _ => None,
            }
        };
        if let Some(mut done) = done {
            let _ = done.wait_for(|v| *v).await;
        }

        let key = ThreadKey {
            project: project_id.clone(),
            scope: to_thread_scope(req.scope),
        };
        let outcome = bts.threads.clear(&key).await.map_err(|e| {
            ApiError::Refused(Refusal::Bts(BtsRefusal::ClearFailed {
                reason: e.to_string(),
            }))
        })?;
        bts.bus.publish(Event::Bts(BtsEvent::Cleared {
            project: project_id,
            scope: req.scope,
        }));
        Ok(ClearView {
            cleared: true,
            durable: matches!(outcome, ClearOutcome::Cleared),
        })
    }
}

fn validate_place_for_project(
    place: BtsPlace,
    kind: ProjectKind,
    stories_enabled: bool,
) -> Result<(), ApiError> {
    match (place, kind) {
        (BtsPlace::Verse { .. }, ProjectKind::Bible) => Ok(()),
        (BtsPlace::Frame { .. }, ProjectKind::Stories) => {
            if stories_enabled {
                Ok(())
            } else {
                Err(ApiError::Refused(Refusal::Bts(BtsRefusal::StoriesDisabled)))
            }
        }
        _ => Err(ApiError::Refused(Refusal::Bts(
            BtsRefusal::WrongProjectKind,
        ))),
    }
}

fn validate_scope_for_project(
    scope: BtsScope,
    kind: ProjectKind,
    stories_enabled: bool,
) -> Result<(), ApiError> {
    match (scope, kind) {
        (BtsScope::Book { .. }, ProjectKind::Bible) => Ok(()),
        (BtsScope::Stories, ProjectKind::Stories) => {
            if stories_enabled {
                Ok(())
            } else {
                Err(ApiError::Refused(Refusal::Bts(BtsRefusal::StoriesDisabled)))
            }
        }
        _ => Err(ApiError::Refused(Refusal::Bts(
            BtsRefusal::WrongProjectKind,
        ))),
    }
}

fn to_thread_scope(scope: BtsScope) -> ThreadScope {
    match scope {
        BtsScope::Book { book } => ThreadScope::Book(book),
        BtsScope::Stories => ThreadScope::Stories,
    }
}

fn to_bts_place(place: BtsPlace) -> Result<Place, ApiError> {
    match place {
        BtsPlace::Verse {
            book,
            chapter,
            verse,
        } => {
            let chapter = ChapterNo::new(chapter).ok_or_else(|| ApiError::BadRequest {
                field: "place.chapter".to_owned(),
                reason: "chapter must be 1 or higher".to_owned(),
            })?;
            let verse = VerseNo::new(verse).ok_or_else(|| ApiError::BadRequest {
                field: "place.verse".to_owned(),
                reason: "verse must be 1 or higher".to_owned(),
            })?;
            Ok(Place::Verse {
                book,
                chapter,
                verse,
            })
        }
        BtsPlace::Frame { story, frame } => Ok(Place::Frame {
            story,
            frame: FrameNo::new(frame),
        }),
    }
}

fn from_bts_place(place: &Place) -> BtsPlace {
    match *place {
        Place::Verse {
            book,
            chapter,
            verse,
        } => BtsPlace::Verse {
            book,
            chapter: chapter.get(),
            verse: verse.get(),
        },
        Place::Frame { story, frame } => BtsPlace::Frame {
            story,
            frame: frame.get(),
        },
    }
}

fn map_turn(turn: &crate::bts_threads::Turn) -> BtsTurn {
    let outcome = match turn.outcome() {
        Outcome::Asked => BtsTurnOutcome::Asked,
        Outcome::Answered(text) => BtsTurnOutcome::Answered { text: text.clone() },
        Outcome::Unfinished { text, why } => BtsTurnOutcome::Unfinished {
            text: text.clone(),
            why: match why {
                UnfinishedReason::Stopped => BtsUnfinishedReason::Stopped,
                UnfinishedReason::Dropped => BtsUnfinishedReason::Dropped,
                UnfinishedReason::Offline => BtsUnfinishedReason::Offline,
                UnfinishedReason::Refused => BtsUnfinishedReason::Refused,
                UnfinishedReason::Failed => BtsUnfinishedReason::Failed,
            },
        },
    };
    BtsTurn {
        place: from_bts_place(turn.place()),
        question: turn.question().as_str().to_owned(),
        outcome,
    }
}

fn map_notice(notice: &LoadNotice) -> ThreadNotice {
    match notice {
        LoadNotice::SetAside { .. } => ThreadNotice::SetAside,
        LoadNotice::UnreadableNotSaved { .. } => ThreadNotice::UnreadableNotSaved,
        LoadNotice::ReadFailed(_) => ThreadNotice::ReadFailed,
    }
}

fn map_failure(err: &BtsError) -> BtsFailureKind {
    match err {
        BtsError::Offline => BtsFailureKind::Offline,
        BtsError::NotSetUp => BtsFailureKind::NotSetUp,
        BtsError::KeyRefused => BtsFailureKind::KeyRefused,
        BtsError::Busy { .. } => BtsFailureKind::Busy,
        BtsError::TooLarge | BtsError::Malformed => BtsFailureKind::Unreadable,
        BtsError::Dropped => BtsFailureKind::Dropped,
        BtsError::Refused { .. } | BtsError::Server { .. } | BtsError::Failed => {
            BtsFailureKind::Failed
        }
    }
}
