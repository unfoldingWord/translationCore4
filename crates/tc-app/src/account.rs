//! The Door43 account (APP-DESIGN §4.7, §5.6, Q-3, unit A8): sign-in, its cancel, the resume
//! of a kept token, sign-out, the profile link, and the session the Door43 steps of later
//! units take ([`App::door43_session`], [`App::door43_refused`]).
//!
//! What is kept, and where (tC4's D85, #366):
//!
//! - The password travels once, in the body of `account/signIn`, and leaves this server only
//!   in the `Authorization` header of the token calls ([`tc_door43::Credentials`]).
//! - The token Door43 mints is held in memory for this app session, and with "Stay signed in"
//!   in the keychain, which receives the token and nothing else. It never reaches a view, an
//!   event, a report, a log line or a URL.
//! - A report names the step, whether the token was kept and the HTTP status, never the login,
//!   the username, the email, the password or Door43's message (which can name the account).
//!
//! The keychain is read once, at start ([`AccountMachine::at_start`]), because an operating
//! system's keychain can prompt the person; a resume uses the token that read found. Keychain
//! calls run on the blocking pool and never under a lock, for the same reason. The OS keychain
//! comes with unit E1a (`keyring`, behind [`Keychain`]); until then the product has none
//! ([`crate::AppDeps::production`]), and test builds a [`MemKeychain`].
//!
//! All state transitions live in [`machine::next`] (`INV-ACCOUNT-ONE-TRANSITION`). [`Account`]
//! runs the [`AccountEffect`]s it emits and feeds Door43 and keychain answers back as
//! [`AccountEvent`]s.

pub mod machine;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value, json};
use tc_api::account::{
    AccountView, CancelSignIn, LinkView, ProfileLink, Resume, ResumeOutcome, ResumeView, SignIn,
    SignOut, WebUrl,
};
use tc_api::error::SignInReason;
use tc_api::event::Event;
use tc_api::ids::RequestId;
use tc_api::refusal::{Message, SignInRefusal};
use tc_api::{ApiError, Refusal};
use tc_door43::{
    Credentials, Door43Client, Door43Error, Password, Session, Token, TokenName, TokenScope,
};
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

pub(crate) use machine::AccountMachine;
use machine::{
    AccountEffect, AccountEvent, AccountReport, CredentialsCheck, OpId, ResumeReply, SignInReply,
};

use crate::app::{App, lock};
use crate::dispatch::Handle;
use crate::reports::{ReportOp, ReportOutcome, facts};

// ---- the keychain ---------------------------------------------------------------------------

/// Where "Stay signed in" keeps a Door43 token.
pub trait Keychain: Send + Sync + 'static {
    /// Keeps the token. `NoKeychain` where this computer has none the app can use.
    fn keep(&self, token: &Token) -> Result<(), KeychainError>;

    /// The kept token. Bytes the keychain cannot open are removed and reported as
    /// `Unreadable`, as tC4's `readToken` does: they are no use to anyone. A computer with no
    /// keychain answers `NoKeychain`.
    fn read(&self) -> Result<Option<Token>, KeychainError>;

    fn forget(&self) -> Result<(), KeychainError>;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeychainError {
    #[error("this computer has no keychain the app can use")]
    NoKeychain,
    #[error("the kept token could not be read: {0}")]
    Unreadable(String),
    #[error("the keychain refused: {0}")]
    Failed(String),
}

/// The computer's own credential store (ruling H11): Windows Credential Manager, the macOS
/// Keychain or the Secret Service, through `keyring`. One entry holds the token's secret.
pub struct OsKeychain {
    service: String,
    user: String,
    /// Install `keyring`'s platform store before the first call; `false` for a test's mock.
    platform: bool,
}

impl OsKeychain {
    /// The production keychain: `keyring`'s store for this platform, installed once. A computer
    /// whose store cannot start answers `NoKeychain` on every call.
    pub fn platform() -> Self {
        Self {
            platform: true,
            ..Self::over_default_store()
        }
    }

    /// Over whatever store `keyring_core` has as its default (a test's mock).
    pub fn over_default_store() -> Self {
        Self {
            service: "translationCore 4".to_owned(),
            user: "Door43".to_owned(),
            platform: false,
        }
    }

    fn entry(&self) -> Result<keyring_core::Entry, KeychainError> {
        // The platform store starts at its first use (the read at launch, in a real build);
        // `keyring` installs it once and remembers how that went.
        if self.platform && keyring::Entry::store_status().is_err() {
            return Err(KeychainError::NoKeychain);
        }
        keyring_core::Entry::new(&self.service, &self.user).map_err(keychain_error)
    }
}

fn keychain_error(error: keyring_core::Error) -> KeychainError {
    use keyring_core::Error as E;
    match error {
        E::NoDefaultStore | E::NoStorageAccess(_) => KeychainError::NoKeychain,
        E::BadEncoding(_) | E::BadDataFormat(..) => {
            KeychainError::Unreadable("the kept bytes are not a token".to_owned())
        }
        other => KeychainError::Failed(other.to_string()),
    }
}

impl Keychain for OsKeychain {
    fn keep(&self, token: &Token) -> Result<(), KeychainError> {
        self.entry()?
            .set_password(token.expose_secret())
            .map_err(keychain_error)
    }

    fn read(&self) -> Result<Option<Token>, KeychainError> {
        let entry = self.entry()?;
        let unreadable = |entry: &keyring_core::Entry, why: String| {
            // As tC4's `readToken`: bytes that cannot be opened are no use to anyone.
            let _ = entry.delete_credential();
            KeychainError::Unreadable(why)
        };
        match entry.get_password() {
            Ok(secret) => Token::new(secret)
                .map(Some)
                .map_err(|e| unreadable(&entry, e.to_string())),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(error) => match keychain_error(error) {
                KeychainError::Unreadable(why) => Err(unreadable(&entry, why)),
                other => Err(other),
            },
        }
    }

    fn forget(&self) -> Result<(), KeychainError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(error) => Err(keychain_error(error)),
        }
    }
}

/// How a [`MemKeychain`] behaves, for tests of what the app does when the keychain does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemKeychainMode {
    Working,
    /// This computer has no keychain: nothing is kept, keeping is refused, a read answers
    /// that there is none, and forgetting has nothing to do.
    NoKeychain,
    /// Keeping fails; reading and forgetting work.
    FailingKeep,
    /// Forgetting fails; keeping and reading work.
    FailingForget,
    /// The kept bytes cannot be opened: the first read removes them and fails.
    Unreadable,
}

/// The calls a [`MemKeychain`] was asked, whatever its mode answered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeychainCalls {
    pub keeps: u32,
    pub reads: u32,
    pub forgets: u32,
}

/// A keychain in memory: the tests' keychain. The product uses [`OsKeychain`].
pub struct MemKeychain {
    token: Mutex<Option<Token>>,
    mode: Mutex<MemKeychainMode>,
    keeps: AtomicU32,
    reads: AtomicU32,
    forgets: AtomicU32,
}

impl Default for MemKeychain {
    fn default() -> Self {
        Self::new()
    }
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every change under these locks stores a whole value.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MemKeychain {
    pub fn new() -> Self {
        Self::with_mode(MemKeychainMode::Working)
    }

    pub fn holding(token: Token) -> Self {
        let keychain = Self::new();
        keychain.seed(token);
        keychain
    }

    pub fn with_mode(mode: MemKeychainMode) -> Self {
        Self {
            token: Mutex::new(None),
            mode: Mutex::new(mode),
            keeps: AtomicU32::new(0),
            reads: AtomicU32::new(0),
            forgets: AtomicU32::new(0),
        }
    }

    /// Puts a token in as if an earlier session had kept it, in whatever mode this is.
    pub fn seed(&self, token: Token) {
        *guard(&self.token) = Some(token);
    }

    /// Forgets what it holds, without counting a call.
    pub fn clear(&self) {
        *guard(&self.token) = None;
    }

    pub fn mode(&self) -> MemKeychainMode {
        *guard(&self.mode)
    }

    pub fn set_mode(&self, mode: MemKeychainMode) {
        *guard(&self.mode) = mode;
    }

    /// Whether it holds a token, without counting a call.
    pub fn holds(&self) -> bool {
        guard(&self.token).is_some()
    }

    pub fn calls(&self) -> KeychainCalls {
        KeychainCalls {
            keeps: self.keeps.load(Ordering::SeqCst),
            reads: self.reads.load(Ordering::SeqCst),
            forgets: self.forgets.load(Ordering::SeqCst),
        }
    }

    /// Working, empty, and no calls counted: a computer the app has not run on.
    pub fn reset(&self) {
        self.set_mode(MemKeychainMode::Working);
        self.clear();
        for count in [&self.keeps, &self.reads, &self.forgets] {
            count.store(0, Ordering::SeqCst);
        }
    }
}

impl Keychain for MemKeychain {
    fn keep(&self, token: &Token) -> Result<(), KeychainError> {
        self.keeps.fetch_add(1, Ordering::SeqCst);
        match self.mode() {
            MemKeychainMode::NoKeychain => Err(KeychainError::NoKeychain),
            MemKeychainMode::FailingKeep => {
                Err(KeychainError::Failed("the keychain is locked".to_owned()))
            }
            MemKeychainMode::Working
            | MemKeychainMode::FailingForget
            | MemKeychainMode::Unreadable => {
                *guard(&self.token) = Some(token.clone());
                Ok(())
            }
        }
    }

    fn read(&self) -> Result<Option<Token>, KeychainError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let mut slot = guard(&self.token);
        match self.mode() {
            MemKeychainMode::NoKeychain => Err(KeychainError::NoKeychain),
            MemKeychainMode::Unreadable => {
                if slot.take().is_some() {
                    Err(KeychainError::Unreadable("damaged".to_owned()))
                } else {
                    Ok(None)
                }
            }
            MemKeychainMode::Working
            | MemKeychainMode::FailingKeep
            | MemKeychainMode::FailingForget => Ok(slot.clone()),
        }
    }

    fn forget(&self) -> Result<(), KeychainError> {
        self.forgets.fetch_add(1, Ordering::SeqCst);
        if self.mode() == MemKeychainMode::FailingForget {
            return Err(KeychainError::Failed("the keychain is locked".to_owned()));
        }
        *guard(&self.token) = None;
        Ok(())
    }
}

// ---- the executor ---------------------------------------------------------------------------

/// tC4's token name and scopes (`tC4:src/data/share/door43Api.ts:47-60`). Door43 refuses a
/// second token of one name, so a sign-in replaces the one an earlier sign-in made, on this
/// computer or another; tC4 does the same.
const TOKEN_NAME: &str = "translationCore";

enum PendingReply {
    SignIn(oneshot::Sender<Result<AccountView, ApiError>>, SignInReply),
    Cancel(oneshot::Sender<()>),
    SignOut(oneshot::Sender<AccountView>, AccountView),
    Resume(
        oneshot::Sender<Result<ResumeOutcome, ApiError>>,
        ResumeReply,
    ),
    Refused(oneshot::Sender<()>),
    Relaunch(oneshot::Sender<()>),
}

struct Runtime {
    machine: AccountMachine,
    next_op: u64,
    pending_credentials: HashMap<RequestId, Credentials>,
    door43_task: Option<AbortHandle>,
    sign_in_waiters: HashMap<RequestId, oneshot::Sender<Result<AccountView, ApiError>>>,
    cancel_waiters: HashMap<OpId, oneshot::Sender<()>>,
    sign_out_waiters: HashMap<OpId, oneshot::Sender<AccountView>>,
    resume_waiters: HashMap<OpId, oneshot::Sender<Result<ResumeOutcome, ApiError>>>,
    refused_waiters: HashMap<OpId, oneshot::Sender<()>>,
    relaunch_waiters: HashMap<OpId, oneshot::Sender<()>>,
}

impl Runtime {
    fn next_op_id(&mut self) -> OpId {
        let id = OpId(self.next_op);
        self.next_op = self.next_op.wrapping_add(1);
        id
    }
}

/// The account service's state machine and what it talks to.
pub(crate) struct Account {
    runtime: Mutex<Runtime>,
    keychain: Arc<dyn Keychain>,
    /// The client is built at start; one that cannot be built (no TLS backend) does not stop
    /// the app, whose work needs no Door43: each step that needs Door43 reports why.
    door43: Result<Door43Client, String>,
}

impl Account {
    pub(crate) fn new(
        machine: AccountMachine,
        keychain: Arc<dyn Keychain>,
        door43: Result<Door43Client, String>,
    ) -> Self {
        Self {
            runtime: Mutex::new(Runtime {
                machine,
                next_op: 0,
                pending_credentials: HashMap::new(),
                door43_task: None,
                sign_in_waiters: HashMap::new(),
                cancel_waiters: HashMap::new(),
                sign_out_waiters: HashMap::new(),
                resume_waiters: HashMap::new(),
                refused_waiters: HashMap::new(),
                relaunch_waiters: HashMap::new(),
            }),
            keychain,
            door43,
        }
    }

    pub(crate) fn view(&self) -> AccountView {
        let mut rt = lock(&self.runtime);
        for effect in rt.machine.apply(AccountEvent::State) {
            if let AccountEffect::AnswerState(view) = effect {
                return view;
            }
        }
        rt.machine.view()
    }
}

/// A keychain call on the blocking pool: an operating system's keychain can wait on a prompt.
async fn on_keychain<T: Send + 'static>(
    keychain: &Arc<dyn Keychain>,
    call: impl FnOnce(&dyn Keychain) -> Result<T, KeychainError> + Send + 'static,
) -> Result<T, KeychainError> {
    let keychain = keychain.clone();
    tokio::task::spawn_blocking(move || call(keychain.as_ref()))
        .await
        .unwrap_or_else(|stopped| Err(KeychainError::Failed(stopped.to_string())))
}

/// The refusal a failed token call shows, in tC4's codes (`refusalForSignIn`). Only 401 and
/// 403 are about the password. Never `error.to_string()`: a `Door43Error` starts with its
/// route, and the token routes hold the account name.
fn sign_in_refusal(error: &Door43Error) -> SignInRefusal {
    match error {
        Door43Error::Offline { .. } | Door43Error::Unreachable { .. } => SignInRefusal::Offline,
        Door43Error::AuthFailed { .. } => SignInRefusal::AuthFailed,
        Door43Error::Server { .. } => SignInRefusal::ServerUnavailable,
        Door43Error::Rejected { message, .. }
        | Door43Error::NotFound { message, .. }
        | Door43Error::NameExists { message, .. } => SignInRefusal::Rejected {
            reason: message.clone(),
        },
        Door43Error::UnexpectedResponse { reason, .. } => SignInRefusal::Rejected {
            reason: reason.clone(),
        },
        Door43Error::RateLimited { .. } => SignInRefusal::Rejected {
            reason: "too many requests".to_owned(),
        },
        Door43Error::TooLarge { .. } => SignInRefusal::Rejected {
            reason: "the answer is too large".to_owned(),
        },
        // A token call is no push, so the push refusals cannot come from it.
        Door43Error::NoWriteAccess { .. }
        | Door43Error::RefRejected { .. }
        | Door43Error::RefMoved { .. }
        | Door43Error::Verification { .. }
        | Door43Error::Cancelled { .. }
        | Door43Error::Disk { .. }
        | Door43Error::Setup { .. } => SignInRefusal::Rejected {
            reason: "the sign-in could not be completed".to_owned(),
        },
    }
}

/// The HTTP status Door43 answered, for a report.
fn status_of(error: &Door43Error) -> Option<u16> {
    match error {
        Door43Error::AuthFailed { status, .. } => Some(match status {
            tc_door43::AuthStatus::Unauthorized => 401,
            tc_door43::AuthStatus::Forbidden => 403,
        }),
        Door43Error::Server { status, .. } | Door43Error::Rejected { status, .. } => Some(*status),
        Door43Error::RateLimited { .. } => Some(429),
        Door43Error::NotFound { .. } => Some(404),
        Door43Error::NameExists { .. } => Some(409),
        _ => None,
    }
}

impl App {
    fn account(&self) -> &Account {
        &self.inner.account
    }

    pub(crate) fn door43(&self) -> Result<&Door43Client, ApiError> {
        self.account().door43.as_ref().map_err(|reason| {
            self.internal(
                "the Door43 client could not start",
                facts(json!({ "reason": reason })),
            )
        })
    }

    fn report_account(&self, op: ReportOp, outcome: ReportOutcome, facts: Map<String, Value>) {
        let now = self.inner.clock.now();
        self.inner.reports.add(op, outcome, facts, now, now);
    }

    fn record_report(&self, report: AccountReport) {
        match report {
            AccountReport::SignInOk {
                kept,
                keep_error,
                forget_error,
            } => {
                let mut f = facts(json!({ "step": "sign-in", "kept": kept }));
                if let Some(err) = keep_error {
                    f.insert("keepError".to_owned(), json!(err));
                }
                if let Some(err) = forget_error {
                    f.insert("forgetError".to_owned(), json!(err));
                }
                self.report_account(ReportOp::Share, ReportOutcome::Ok, f);
            }
            AccountReport::SignInRefused { refusal, status } => {
                self.report_account(
                    ReportOp::Share,
                    ReportOutcome::Refused {
                        code: refusal.code().map(str::to_owned),
                        key: refusal.key().to_owned(),
                    },
                    facts(json!({ "step": "sign-in", "status": status })),
                );
            }
            AccountReport::KeychainFailed { step, reason } => {
                let f = match step {
                    Some(s) => facts(json!({ "step": s })),
                    None => Map::new(),
                };
                self.report_account(ReportOp::Keychain, ReportOutcome::Failed { reason }, f);
            }
        }
    }

    fn client_error(&self, reason: &str) -> ApiError {
        self.internal(
            "the Door43 client could not start",
            facts(json!({ "reason": reason })),
        )
    }

    /// Feeds one event through [`AccountMachine::apply`] under the lock, publishes `Account`
    /// frames in exact transition order before any reply, spawns Door43 or keychain effects, and
    /// writes reports and replies once the lock is released.
    fn step_account(&self, initial_event: AccountEvent) {
        let mut reports = Vec::new();
        let mut replies = Vec::new();

        {
            let account = self.account();
            let mut rt = lock(&account.runtime);
            let mut pending = VecDeque::from([initial_event]);
            while let Some(event) = pending.pop_front() {
                for effect in rt.machine.apply(event) {
                    self.handle_effect(&mut rt, effect, &mut pending, &mut reports, &mut replies);
                }
            }
        }

        for report in reports {
            self.record_report(report);
        }
        for reply in replies {
            match reply {
                PendingReply::SignIn(tx, result) => {
                    let mapped = match result {
                        SignInReply::Ok(view) => Ok(view),
                        SignInReply::Refused(refusal) => {
                            Err(ApiError::Refused(Refusal::SignIn(refusal)))
                        }
                        SignInReply::ClientError(reason) => Err(self.client_error(&reason)),
                    };
                    let _ = tx.send(mapped);
                }
                PendingReply::Cancel(tx)
                | PendingReply::Refused(tx)
                | PendingReply::Relaunch(tx) => {
                    let _ = tx.send(());
                }
                PendingReply::SignOut(tx, view) => {
                    let _ = tx.send(view);
                }
                PendingReply::Resume(tx, result) => {
                    let mapped = match result {
                        ResumeReply::Ok(outcome) => Ok(outcome),
                        ResumeReply::ClientError(reason) => Err(self.client_error(&reason)),
                    };
                    let _ = tx.send(mapped);
                }
            }
        }
    }

    fn handle_effect(
        &self,
        rt: &mut Runtime,
        effect: AccountEffect,
        pending: &mut VecDeque<AccountEvent>,
        reports: &mut Vec<AccountReport>,
        replies: &mut Vec<PendingReply>,
    ) {
        let account = self.account();
        match effect {
            AccountEffect::AnswerState(_) => {}
            AccountEffect::Publish(view) => {
                self.inner.bus.publish(Event::Account(view));
            }
            AccountEffect::Report(report) => reports.push(report),
            AccountEffect::AbortDoor43 => {
                if let Some(task) = rt.door43_task.take() {
                    task.abort();
                }
            }
            AccountEffect::MintToken { id } => {
                let credentials = rt.pending_credentials.remove(&id);
                match (&account.door43, credentials) {
                    (Ok(client), Some(credentials)) => {
                        let app = self.clone();
                        let client = client.clone();
                        let handle = tokio::spawn(async move {
                            let event = match TOKEN_NAME.parse::<TokenName>() {
                                Ok(name) => {
                                    match client
                                        .mint_token(&credentials, &name, &TokenScope::FOR_SHARING)
                                        .await
                                    {
                                        Ok(session) => AccountEvent::Minted { id, session },
                                        Err(error) => AccountEvent::MintFailed {
                                            id,
                                            refusal: sign_in_refusal(&error),
                                            status: status_of(&error),
                                        },
                                    }
                                }
                                Err(_) => AccountEvent::MintClientFailed {
                                    id,
                                    reason: "the token name does not parse".to_owned(),
                                },
                            };
                            app.step_account(event);
                        });
                        rt.door43_task = Some(handle.abort_handle());
                    }
                    (Err(reason), _) => pending.push_back(AccountEvent::MintClientFailed {
                        id,
                        reason: reason.clone(),
                    }),
                    (Ok(_), None) => pending.push_back(AccountEvent::MintClientFailed {
                        id,
                        reason: "missing credentials".to_owned(),
                    }),
                }
            }
            AccountEffect::CheckToken { token } => match &account.door43 {
                Ok(client) => {
                    let app = self.clone();
                    let client = client.clone();
                    let handle = tokio::spawn(async move {
                        let event = match client.session_for_token(token.clone()).await {
                            Ok(session) => AccountEvent::ResumeAccepted { token, session },
                            Err(Door43Error::AuthFailed { .. }) => {
                                AccountEvent::ResumeRefused { token }
                            }
                            Err(_) => AccountEvent::ResumeUnanswered { token },
                        };
                        app.step_account(event);
                    });
                    rt.door43_task = Some(handle.abort_handle());
                }
                Err(reason) => pending.push_back(AccountEvent::ResumeClientFailed {
                    token,
                    reason: reason.clone(),
                }),
            },
            AccountEffect::KeychainKeep { token } => {
                let app = self.clone();
                let keychain = account.keychain.clone();
                tokio::spawn(async move {
                    let event = match on_keychain(&keychain, move |k| k.keep(&token)).await {
                        Ok(()) => AccountEvent::Kept,
                        Err(KeychainError::NoKeychain) => AccountEvent::NoKeychain,
                        Err(error) => AccountEvent::KeepFailed {
                            reason: error.to_string(),
                        },
                    };
                    app.step_account(event);
                });
            }
            AccountEffect::KeychainForget => {
                let app = self.clone();
                let keychain = account.keychain.clone();
                tokio::spawn(async move {
                    let event = match on_keychain(&keychain, Keychain::forget).await {
                        Ok(()) => AccountEvent::Forgot,
                        Err(KeychainError::NoKeychain) => AccountEvent::NoKeychain,
                        Err(error) => AccountEvent::ForgetFailed {
                            reason: error.to_string(),
                        },
                    };
                    app.step_account(event);
                });
            }
            AccountEffect::KeychainRead => {
                let app = self.clone();
                let keychain = account.keychain.clone();
                tokio::spawn(async move {
                    let result = on_keychain(&keychain, Keychain::read).await;
                    app.step_account(AccountEvent::KeychainRead { result });
                });
            }
            AccountEffect::ReplySignIn { id, result } => {
                rt.pending_credentials.remove(&id);
                if let Some(tx) = rt.sign_in_waiters.remove(&id) {
                    replies.push(PendingReply::SignIn(tx, result));
                }
            }
            AccountEffect::ReplyCancel { op } => {
                if let Some(tx) = rt.cancel_waiters.remove(&op) {
                    replies.push(PendingReply::Cancel(tx));
                }
            }
            AccountEffect::ReplySignOut { op, view } => {
                if let Some(tx) = rt.sign_out_waiters.remove(&op) {
                    replies.push(PendingReply::SignOut(tx, view));
                }
            }
            AccountEffect::ReplyResume { op, result } => {
                if let Some(tx) = rt.resume_waiters.remove(&op) {
                    replies.push(PendingReply::Resume(tx, result));
                }
            }
            AccountEffect::ReplyRefused { op } => {
                if let Some(tx) = rt.refused_waiters.remove(&op) {
                    replies.push(PendingReply::Refused(tx));
                }
            }
            AccountEffect::ReplyRelaunch { op } => {
                if let Some(tx) = rt.relaunch_waiters.remove(&op) {
                    replies.push(PendingReply::Relaunch(tx));
                }
            }
        }
    }

    /// `account/signIn`, whose `NET` check dispatch made.
    async fn sign_in(&self, req: SignIn) -> Result<AccountView, ApiError> {
        let id = req.request;
        // tC4's state layer trims the login (`si.login.trim()`); the password is sent as typed.
        let login = req.login.trim();
        let credentials = (!login.is_empty() && !req.password.is_empty())
            .then(|| Credentials::new(login, Password::new(req.password)).ok())
            .flatten();

        let (tx, rx) = oneshot::channel();
        let check = {
            let mut rt = lock(&self.account().runtime);
            rt.sign_in_waiters.insert(id, tx);
            if let Some(creds) = credentials {
                rt.pending_credentials.insert(id, creds);
                CredentialsCheck::Valid
            } else {
                CredentialsCheck::Invalid
            }
        };
        self.step_account(AccountEvent::SignIn {
            id,
            credentials: check,
            stay: req.stay,
        });
        rx.await.unwrap_or_else(|e| {
            Err(self.internal(
                "sign-in channel closed",
                facts(json!({ "reason": e.to_string() })),
            ))
        })
    }

    /// `account/cancelSignIn`.
    async fn cancel_sign_in(&self, req: CancelSignIn) {
        let (op, rx) = {
            let mut rt = lock(&self.account().runtime);
            let op = rt.next_op_id();
            let (tx, rx) = oneshot::channel();
            rt.cancel_waiters.insert(op, tx);
            (op, rx)
        };
        self.step_account(AccountEvent::CancelSignIn {
            op,
            sign_in: req.sign_in,
        });
        let _ = rx.await;
    }

    /// `account/signOut`: the token leaves memory and the keychain, with no request. A keychain
    /// that cannot forget is said, never hidden: the sign-in then stays saved (tC4 D88).
    async fn sign_out(&self) -> AccountView {
        let (op, rx) = {
            let mut rt = lock(&self.account().runtime);
            let op = rt.next_op_id();
            let (tx, rx) = oneshot::channel();
            rt.sign_out_waiters.insert(op, tx);
            (op, rx)
        };
        self.step_account(AccountEvent::SignOut { op });
        match rx.await {
            Ok(view) => view,
            Err(_) => self.account().view(),
        }
    }

    /// Resumes the session from the token the start's keychain read found (tC4's
    /// `resumeKeptSession`). Never reads the keychain.
    async fn resume_kept(&self) -> Result<ResumeOutcome, ApiError> {
        let (op, rx) = {
            let mut rt = lock(&self.account().runtime);
            let op = rt.next_op_id();
            let (tx, rx) = oneshot::channel();
            rt.resume_waiters.insert(op, tx);
            (op, rx)
        };
        self.step_account(AccountEvent::Resume { op });
        rx.await.unwrap_or_else(|e| {
            Err(self.internal(
                "resume channel closed",
                facts(json!({ "reason": e.to_string() })),
            ))
        })
    }

    /// The Door43 session a step of a later unit (share, sync, open) takes: the one held, or
    /// the kept token resumed (§5.6 item 6), or `NeedsSignIn`, after which the UI shows the
    /// sign-in step and runs the step again. Check the internet switch before calling it, as
    /// dispatch does for an endpoint that declares `NET`.
    pub async fn door43_session(&self) -> Result<Session, ApiError> {
        if let Some(session) = self.held_session() {
            return Ok(session);
        }
        match self.resume_kept().await? {
            ResumeOutcome::Resumed => self
                .held_session()
                .ok_or(ApiError::NeedsSignIn(SignInReason::NotSignedIn)),
            ResumeOutcome::Refused => Err(ApiError::NeedsSignIn(SignInReason::TokenRejected)),
            ResumeOutcome::NoneKept | ResumeOutcome::Unavailable => {
                Err(ApiError::NeedsSignIn(SignInReason::NotSignedIn))
            }
        }
    }

    pub(crate) fn held_session(&self) -> Option<Session> {
        lock(&self.account().runtime).machine.held_session()
    }

    /// What a step calls when Door43 answered 401 to `session`'s token: both copies of that
    /// token are forgotten, in memory and in the keychain (DELTA-10-16 §3.15.1 item 6), and the
    /// step answers the returned `NeedsSignIn(TokenRejected)`.
    pub async fn door43_refused(&self, session: &Session) -> ApiError {
        let (op, rx) = {
            let mut rt = lock(&self.account().runtime);
            let op = rt.next_op_id();
            let (tx, rx) = oneshot::channel();
            rt.refused_waiters.insert(op, tx);
            (op, rx)
        };
        self.step_account(AccountEvent::TokenRefused {
            op,
            token: session.token.clone(),
        });
        let _ = rx.await;
        ApiError::NeedsSignIn(SignInReason::TokenRejected)
    }

    /// The account as a launch finds it, read again from the keychain: every sign-in in
    /// flight cancelled, the session and the notice gone, and an `Account` frame (the test
    /// hooks' `test/reset` and `test/keychain`).
    #[cfg(feature = "test-hooks")]
    pub(crate) async fn relaunch_account(&self) {
        let (op, rx) = {
            let mut rt = lock(&self.account().runtime);
            let op = rt.next_op_id();
            let (tx, rx) = oneshot::channel();
            rt.relaunch_waiters.insert(op, tx);
            (op, rx)
        };
        self.step_account(AccountEvent::Relaunch { op });
        let _ = rx.await;
    }
}

impl Handle<tc_api::account::State> for App {
    /// From memory: it reaches neither Door43 nor the keychain.
    async fn handle(&self, _req: tc_api::account::State) -> Result<AccountView, ApiError> {
        Ok(self.account().view())
    }
}

impl Handle<SignIn> for App {
    async fn handle(&self, req: SignIn) -> Result<AccountView, ApiError> {
        self.sign_in(req).await
    }
}

impl Handle<CancelSignIn> for App {
    async fn handle(&self, req: CancelSignIn) -> Result<(), ApiError> {
        self.cancel_sign_in(req).await;
        Ok(())
    }
}

impl Handle<Resume> for App {
    async fn handle(&self, _req: Resume) -> Result<ResumeView, ApiError> {
        let outcome = self.resume_kept().await?;
        Ok(ResumeView {
            outcome,
            account: self.account().view(),
        })
    }
}

impl Handle<SignOut> for App {
    async fn handle(&self, _req: SignOut) -> Result<AccountView, ApiError> {
        Ok(self.sign_out().await)
    }
}

impl Handle<ProfileLink> for App {
    /// Door43's page of the signed-in person: the server's address and the username, which
    /// the shell opens in the system browser. The internet check already ran.
    async fn handle(&self, _req: ProfileLink) -> Result<LinkView, ApiError> {
        let Some(session) = self.held_session() else {
            return Err(ApiError::NeedsSignIn(SignInReason::NotSignedIn));
        };
        let mut url = self.inner.config.door43.as_url().clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().push(session.username.as_str());
        }
        WebUrl::parse(url.as_str())
            .map_err(|e| {
                self.internal(
                    "the profile address is not a web address",
                    facts(json!({ "reason": e.to_string() })),
                )
            })
            .map(|url| LinkView { url })
    }
}
