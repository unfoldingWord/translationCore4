//! The Door43 account as one typed state machine (`docs/APP-DESIGN.md` §5.6, `INV-ACCOUNT-ONE-TRANSITION`).
//!
//! All transitions live in the pure function [`next`], owned by [`AccountMachine`]. No I/O,
//! locks, or async tasks appear here; [`super::Account`] runs the [`AccountEffect`]s it emits
//! and feeds their answers back as [`AccountEvent`]s.

use std::collections::VecDeque;

use tc_api::account::{AccountNotice, AccountView, KeepState, KeychainState, ResumeOutcome};
use tc_api::ids::RequestId;
use tc_api::refusal::SignInRefusal;
use tc_door43::{ServerUrl, Session, Token};

use super::KeychainError;

/// The cancels a sign-in may meet before it arrives that are remembered.
pub const EARLY_CANCELS: usize = 16;

/// Identifies an in-flight account call whose reply does not carry a `RequestId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpId(pub u64);

/// Whether the sign-in's login and password are valid for Basic auth before talking to Door43.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialsCheck {
    Valid,
    Invalid,
}

/// The signed-in session, and the sign-in that made it (`None`: a resume).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldSession {
    pub session: Session,
    pub by: Option<RequestId>,
}

/// What the keychain holds, as this run knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    Nothing,
    /// "Stay signed in" was asked and the keychain did not keep the token.
    Refused,
    /// A token, kept by a sign-in of this run (`by`) or found at start (`None`).
    Token {
        token: Token,
        by: Option<RequestId>,
    },
}

impl Kept {
    #[must_use]
    pub fn token(&self) -> Option<&Token> {
        match self {
            Self::Token { token, .. } => Some(token),
            Self::Nothing | Self::Refused => None,
        }
    }

    #[must_use]
    pub fn is_kept_by(&self, id: RequestId) -> bool {
        matches!(self, Self::Token { by: Some(by), .. } if *by == id)
    }

    #[must_use]
    pub fn keep_state(&self) -> KeepState {
        match self {
            Self::Nothing => KeepState::NotKept,
            Self::Refused => KeepState::NoKeychain,
            Self::Token { .. } => KeepState::Kept,
        }
    }
}

/// Shared account state carried across every lifecycle phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountData {
    pub kept: Kept,
    pub keychain: KeychainState,
    pub notice: Option<AccountNotice>,
    /// The host `signIn.server` names.
    pub server: String,
    pub queue: VecDeque<Queued>,
    /// Cancels that came before their sign-in, newest last.
    pub early_cancels: VecDeque<RequestId>,
}

impl AccountData {
    fn placeholder() -> Self {
        Self {
            kept: Kept::Nothing,
            keychain: KeychainState::Missing,
            notice: None,
            server: String::new(),
            queue: VecDeque::new(),
            early_cancels: VecDeque::new(),
        }
    }

    fn view(&self, session: Option<&HeldSession>) -> AccountView {
        AccountView {
            user: session.map(|held| held.session.username.as_str().to_owned()),
            kept: self.kept.keep_state(),
            notice: self.notice,
            server: self.server.clone(),
            keychain: self.keychain,
        }
    }

    fn record_early_cancel(&mut self, id: RequestId) {
        if self.early_cancels.contains(&id) {
            return;
        }
        if self.early_cancels.len() == EARLY_CANCELS {
            self.early_cancels.pop_front();
        }
        self.early_cancels.push_back(id);
    }

    fn take_early_cancel(&mut self, id: RequestId) -> bool {
        let Some(pos) = self.early_cancels.iter().position(|e| *e == id) else {
            return false;
        };
        self.early_cancels.remove(pos);
        true
    }
}

/// Account work waiting behind an in-flight Door43 or keychain step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Queued {
    SignIn { id: RequestId, stay: bool },
    Resume(OpId),
    SignOut(OpId),
    ForgetBy { by: RequestId, op: OpId },
    TokenRefused { op: OpId, token: Token },
    Relaunch(OpId),
}

/// What the sign-in's keychain write is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeychainWrite {
    Keeping,
    Forgetting,
    ForgettingAfterKeepFail { keep_error: String },
}

/// An interruption that arrived while a sign-in's keychain call was running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeychainInterrupt {
    Cancelled,
    SignedOut(Vec<ForgetWaiter>),
    Relaunched(Vec<OpId>),
}

/// Sub-phase of an active sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStep {
    TokenCalls,
    Keychain {
        session: Session,
        op: KeychainWrite,
        interrupted: Option<KeychainInterrupt>,
    },
    UndoingKeep {
        token: Token,
        report_step: &'static str,
        sign_outs: Vec<ForgetWaiter>,
    },
}

/// Sub-phase of an active resume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeStep {
    Door43 { token: Token },
    Forgetting,
}

/// What initiated an in-flight keychain forget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgetKind {
    SignOut,
    CancelSignIn,
    PostCommitCancel {
        by: RequestId,
        keep_session: Option<HeldSession>,
    },
    TokenRefused {
        token: Token,
        keep_session: Option<HeldSession>,
    },
}

impl ForgetKind {
    /// The session this forget puts back when it ends. The account stays signed in as it
    /// meanwhile: the keychain call can wait on an OS prompt, and share, sync and open read it.
    fn kept_session(&self) -> Option<&HeldSession> {
        match self {
            Self::PostCommitCancel { keep_session, .. }
            | Self::TokenRefused { keep_session, .. } => keep_session.as_ref(),
            Self::SignOut | Self::CancelSignIn => None,
        }
    }

    fn drop_kept_session(&mut self) {
        match self {
            Self::PostCommitCancel { keep_session, .. }
            | Self::TokenRefused { keep_session, .. } => *keep_session = None,
            Self::SignOut | Self::CancelSignIn => {}
        }
    }
}

/// Callers waiting on an in-flight keychain forget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgetWaiter {
    SignOut(OpId),
    SignIn(RequestId),
    Cancel(OpId),
    Refused(OpId),
}

/// Where the Door43 account is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountState {
    SignedOut {
        data: AccountData,
    },
    SignedIn {
        session: HeldSession,
        data: AccountData,
    },
    SigningIn {
        id: RequestId,
        stay: bool,
        step: SignInStep,
        prior: Option<HeldSession>,
        data: AccountData,
    },
    Resuming {
        step: ResumeStep,
        waiters: Vec<OpId>,
        data: AccountData,
    },
    Forgetting {
        kind: ForgetKind,
        waiters: Vec<ForgetWaiter>,
        data: AccountData,
    },
    Relaunching {
        waiters: Vec<OpId>,
        data: AccountData,
    },
}

impl AccountState {
    /// What the first read of the keychain means, and the reason to report when the read
    /// failed. A computer with no keychain, or an empty one, is not an error: the sign-in
    /// then lasts for this session only.
    #[must_use]
    pub fn at_start(
        read: Result<Option<Token>, KeychainError>,
        server: &ServerUrl,
    ) -> (Self, Option<String>) {
        let (kept, keychain, report) = interpret_keychain_read(read);
        let data = AccountData {
            kept,
            keychain,
            notice: None,
            server: host_of(server),
            queue: VecDeque::new(),
            early_cancels: VecDeque::new(),
        };
        (Self::SignedOut { data }, report)
    }

    #[must_use]
    pub fn view(&self) -> AccountView {
        match self {
            Self::SignedOut { data }
            | Self::Resuming { data, .. }
            | Self::Relaunching { data, .. } => data.view(None),
            Self::SignedIn { session, data } => data.view(Some(session)),
            Self::SigningIn { prior, data, .. } => data.view(prior.as_ref()),
            Self::Forgetting { kind, data, .. } => data.view(kind.kept_session()),
        }
    }

    #[must_use]
    pub fn held_session(&self) -> Option<Session> {
        match self {
            Self::SignedIn { session, .. }
            | Self::SigningIn {
                prior: Some(session),
                ..
            } => Some(session.session.clone()),
            Self::Forgetting { kind, .. } => kind.kept_session().map(|held| held.session.clone()),
            Self::SignedOut { .. }
            | Self::SigningIn { prior: None, .. }
            | Self::Resuming { .. }
            | Self::Relaunching { .. } => None,
        }
    }

    #[must_use]
    pub fn kept_token(&self) -> Option<&Token> {
        self.data().kept.token()
    }

    #[must_use]
    pub fn data(&self) -> &AccountData {
        match self {
            Self::SignedOut { data }
            | Self::SignedIn { data, .. }
            | Self::SigningIn { data, .. }
            | Self::Resuming { data, .. }
            | Self::Forgetting { data, .. }
            | Self::Relaunching { data, .. } => data,
        }
    }

    #[must_use]
    pub fn is_quiescent(&self) -> bool {
        matches!(self, Self::SignedOut { .. } | Self::SignedIn { .. })
    }
}

/// Single owner of [`AccountState`]: only [`AccountMachine::apply`] mutates it
/// (`INV-ACCOUNT-ONE-TRANSITION`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountMachine {
    state: AccountState,
}

impl AccountMachine {
    #[must_use]
    pub fn at_start(
        read: Result<Option<Token>, KeychainError>,
        server: &ServerUrl,
    ) -> (Self, Option<String>) {
        let (state, report) = AccountState::at_start(read, server);
        (Self { state }, report)
    }

    #[must_use]
    pub fn state(&self) -> &AccountState {
        &self.state
    }

    #[must_use]
    pub fn view(&self) -> AccountView {
        self.state.view()
    }

    #[must_use]
    pub fn held_session(&self) -> Option<Session> {
        self.state.held_session()
    }

    /// The single entry point that advances [`AccountState`].
    pub fn apply(&mut self, event: AccountEvent) -> Vec<AccountEffect> {
        let prev = std::mem::replace(
            &mut self.state,
            AccountState::SignedOut {
                data: AccountData::placeholder(),
            },
        );
        let (next_state, effects) = next(prev, event);
        self.state = next_state;
        effects
    }
}

/// Every input the account machine accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountEvent {
    State,
    SignIn {
        id: RequestId,
        credentials: CredentialsCheck,
        stay: bool,
    },
    CancelSignIn {
        op: OpId,
        sign_in: RequestId,
    },
    SignOut {
        op: OpId,
    },
    Resume {
        op: OpId,
    },
    TokenRefused {
        op: OpId,
        token: Token,
    },
    Relaunch {
        op: OpId,
    },
    Minted {
        id: RequestId,
        session: Session,
    },
    MintFailed {
        id: RequestId,
        refusal: SignInRefusal,
        status: Option<u16>,
    },
    MintClientFailed {
        id: RequestId,
        reason: String,
    },
    ResumeAccepted {
        token: Token,
        session: Session,
    },
    ResumeRefused {
        token: Token,
    },
    ResumeUnanswered {
        token: Token,
    },
    ResumeClientFailed {
        token: Token,
        reason: String,
    },
    Kept,
    KeepFailed {
        reason: String,
    },
    Forgot,
    ForgetFailed {
        reason: String,
    },
    NoKeychain,
    KeychainRead {
        result: Result<Option<Token>, KeychainError>,
    },
}

/// Reply payload for `account/signIn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInReply {
    Ok(AccountView),
    Refused(SignInRefusal),
    ClientError(String),
}

/// Reply payload for `account/resume` and `door43_session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeReply {
    Ok(ResumeOutcome),
    ClientError(String),
}

/// Operation report to append outside the state lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountReport {
    SignInOk {
        kept: bool,
        keep_error: Option<String>,
        forget_error: Option<String>,
    },
    SignInRefused {
        refusal: SignInRefusal,
        status: Option<u16>,
    },
    KeychainFailed {
        step: Option<&'static str>,
        reason: String,
    },
}

/// Side effects emitted by [`next`] for the executor to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountEffect {
    AnswerState(AccountView),
    Publish(AccountView),
    Report(AccountReport),
    AbortDoor43,
    MintToken { id: RequestId },
    CheckToken { token: Token },
    KeychainKeep { token: Token },
    KeychainForget,
    KeychainRead,
    ReplySignIn { id: RequestId, result: SignInReply },
    ReplyCancel { op: OpId },
    ReplySignOut { op: OpId, view: AccountView },
    ReplyResume { op: OpId, result: ResumeReply },
    ReplyRefused { op: OpId },
    ReplyRelaunch { op: OpId },
}

impl AccountEffect {
    fn is_reply(&self) -> bool {
        matches!(
            self,
            Self::ReplySignIn { .. }
                | Self::ReplyCancel { .. }
                | Self::ReplySignOut { .. }
                | Self::ReplyResume { .. }
                | Self::ReplyRefused { .. }
                | Self::ReplyRelaunch { .. }
        )
    }
}

/// `url`'s host, with its port when it is not the scheme's default, as JavaScript's
/// `URL.host` writes it (tC4's `new URL(door43.server).host`).
fn host_of(server: &ServerUrl) -> String {
    let url = server.as_url();
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

fn interpret_keychain_read(
    read: Result<Option<Token>, KeychainError>,
) -> (Kept, KeychainState, Option<String>) {
    match read {
        Ok(Some(token)) => (Kept::Token { token, by: None }, KeychainState::Works, None),
        Ok(None) => (Kept::Nothing, KeychainState::Works, None),
        Err(KeychainError::NoKeychain) => (Kept::Nothing, KeychainState::Missing, None),
        // The reason is the keychain's own text; a token is never in it (`Token` prints
        // redacted and the keychain returns bytes only when they open).
        Err(KeychainError::Unreadable(reason) | KeychainError::Failed(reason)) => (
            Kept::Nothing,
            KeychainState::Works,
            Some(format!("the kept sign-in could not be read: {reason}")),
        ),
    }
}

fn insert_publish(effects: &mut Vec<AccountEffect>, view: AccountView) {
    let at = effects
        .iter()
        .position(AccountEffect::is_reply)
        .unwrap_or(effects.len());
    effects.insert(at, AccountEffect::Publish(view));
}

/// The pure transition function: computes the next state and effects for `(state, event)`.
#[must_use]
pub fn next(state: AccountState, event: AccountEvent) -> (AccountState, Vec<AccountEffect>) {
    let before = state.view();
    let (mut cur, mut effects, force_publish) = step(state, event);
    let mut published = before.clone();
    let cur_view = cur.view();
    if force_publish || cur_view != before {
        insert_publish(&mut effects, cur_view.clone());
        published = cur_view;
    }

    while cur.is_quiescent()
        && let Some(queued) = pop_queue(&mut cur)
    {
        let step_before = cur.view();
        let (next_cur, mut more, drain_force) = run_queued(cur, queued);
        cur = next_cur;
        let step_after = cur.view();
        if drain_force || step_after != step_before || step_after != published {
            insert_publish(&mut more, step_after.clone());
            published = step_after;
        }
        effects.extend(more);
    }

    (cur, effects)
}

fn pop_queue(state: &mut AccountState) -> Option<Queued> {
    match state {
        AccountState::SignedOut { data } | AccountState::SignedIn { data, .. } => {
            data.queue.pop_front()
        }
        AccountState::SigningIn { .. }
        | AccountState::Resuming { .. }
        | AccountState::Forgetting { .. }
        | AccountState::Relaunching { .. } => None,
    }
}

fn run_queued(state: AccountState, queued: Queued) -> (AccountState, Vec<AccountEffect>, bool) {
    match queued {
        Queued::SignIn { id, stay } => start_sign_in(state, id, stay),
        Queued::Resume(op) => step_resume(state, op),
        Queued::SignOut(op) => step_sign_out(state, op),
        Queued::ForgetBy { by, op } => start_forget_by(state, by, op),
        Queued::TokenRefused { op, token } => step_token_refused(state, op, token),
        Queued::Relaunch(op) => step_relaunch(state, op),
    }
}

/// One owner: ignore obsolete Door43 resume replies (account, pending token)
fn step(state: AccountState, event: AccountEvent) -> (AccountState, Vec<AccountEffect>, bool) {
    match event {
        AccountEvent::State => {
            let view = state.view();
            (state, vec![AccountEffect::AnswerState(view)], false)
        }
        AccountEvent::SignIn {
            id,
            credentials,
            stay,
        } => step_sign_in(state, id, credentials, stay),
        AccountEvent::CancelSignIn { op, sign_in } => step_cancel(state, op, sign_in),
        AccountEvent::SignOut { op } => step_sign_out(state, op),
        AccountEvent::Resume { op } => step_resume(state, op),
        AccountEvent::TokenRefused { op, token } => step_token_refused(state, op, token),
        AccountEvent::Relaunch { op } => step_relaunch(state, op),
        AccountEvent::Minted { id, session } => step_minted(state, id, session),
        AccountEvent::MintFailed {
            id,
            refusal,
            status,
        } => step_mint_failed(state, id, refusal, status),
        AccountEvent::MintClientFailed { id, reason } => step_mint_client_failed(state, id, reason),
        AccountEvent::ResumeAccepted { token, session } => {
            step_resume_accepted(state, &token, session)
        }
        AccountEvent::ResumeRefused { token } => step_resume_refused(state, &token),
        AccountEvent::ResumeUnanswered { token } => step_resume_unanswered(state, &token),
        AccountEvent::ResumeClientFailed { token, reason } => {
            step_resume_client_failed(state, &token, &reason)
        }
        AccountEvent::Kept => step_keychain(state, KeychainOutcome::Kept),
        AccountEvent::KeepFailed { reason } => {
            step_keychain(state, KeychainOutcome::KeepFailed(reason))
        }
        AccountEvent::Forgot => step_keychain(state, KeychainOutcome::Forgot),
        AccountEvent::ForgetFailed { reason } => {
            step_keychain(state, KeychainOutcome::ForgetFailed(reason))
        }
        AccountEvent::NoKeychain => step_keychain(state, KeychainOutcome::NoKeychain),
        AccountEvent::KeychainRead { result } => step_keychain_read(state, result),
    }
}

enum KeychainOutcome {
    Kept,
    KeepFailed(String),
    Forgot,
    ForgetFailed(String),
    NoKeychain,
}

fn finish_or_restore(prior: Option<HeldSession>, data: AccountData) -> AccountState {
    match prior {
        Some(session) => AccountState::SignedIn { session, data },
        None => AccountState::SignedOut { data },
    }
}

fn data_mut(state: &mut AccountState) -> &mut AccountData {
    match state {
        AccountState::SignedOut { data }
        | AccountState::SignedIn { data, .. }
        | AccountState::SigningIn { data, .. }
        | AccountState::Resuming { data, .. }
        | AccountState::Forgetting { data, .. }
        | AccountState::Relaunching { data, .. } => data,
    }
}

fn step_sign_in(
    mut state: AccountState,
    id: RequestId,
    credentials: CredentialsCheck,
    stay: bool,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let was_early = data_mut(&mut state).take_early_cancel(id);
    if credentials == CredentialsCheck::Invalid {
        let refusal = SignInRefusal::AuthFailed;
        return (
            state,
            vec![
                AccountEffect::Report(AccountReport::SignInRefused {
                    refusal: refusal.clone(),
                    status: None,
                }),
                AccountEffect::ReplySignIn {
                    id,
                    result: SignInReply::Refused(refusal),
                },
            ],
            false,
        );
    }
    if was_early {
        let view = state.view();
        return (
            state,
            vec![AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(view),
            }],
            false,
        );
    }
    start_sign_in(state, id, stay)
}

fn start_sign_in(
    state: AccountState,
    id: RequestId,
    stay: bool,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SignedOut { data } => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::TokenCalls,
                prior: None,
                data,
            },
            vec![AccountEffect::MintToken { id }],
            false,
        ),
        AccountState::SignedIn { session, data } => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::TokenCalls,
                prior: Some(session),
                data,
            },
            vec![AccountEffect::MintToken { id }],
            false,
        ),
        mut busy => {
            push_queue(&mut busy, Queued::SignIn { id, stay });
            (busy, Vec::new(), false)
        }
    }
}

fn push_queue(state: &mut AccountState, item: Queued) {
    data_mut(state).queue.push_back(item);
}

fn commit_sign_in(
    id: RequestId,
    session: Session,
    kept: Kept,
    mut data: AccountData,
    keep_error: Option<String>,
    forget_error: Option<String>,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let was_kept = matches!(kept, Kept::Token { .. });
    data.kept = kept;
    data.notice = None;
    let next_state = AccountState::SignedIn {
        session: HeldSession {
            session,
            by: Some(id),
        },
        data,
    };
    let view = next_state.view();
    (
        next_state,
        vec![
            AccountEffect::Report(AccountReport::SignInOk {
                kept: was_kept,
                keep_error,
                forget_error,
            }),
            AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(view),
            },
        ],
        true,
    )
}

fn step_minted(
    state: AccountState,
    id: RequestId,
    session: Session,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::SigningIn {
        id: cur,
        stay,
        step: SignInStep::TokenCalls,
        prior,
        data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if cur != id {
        return (
            AccountState::SigningIn {
                id: cur,
                stay,
                step: SignInStep::TokenCalls,
                prior,
                data,
            },
            Vec::new(),
            false,
        );
    }
    if data.keychain == KeychainState::Missing {
        let kept = if stay { Kept::Refused } else { Kept::Nothing };
        return commit_sign_in(id, session, kept, data, None, None);
    }
    let token = session.token.clone();
    let (op, effect) = if stay {
        (
            KeychainWrite::Keeping,
            AccountEffect::KeychainKeep { token },
        )
    } else {
        (KeychainWrite::Forgetting, AccountEffect::KeychainForget)
    };
    (
        AccountState::SigningIn {
            id,
            stay,
            step: SignInStep::Keychain {
                session,
                op,
                interrupted: None,
            },
            prior,
            data,
        },
        vec![effect],
        false,
    )
}

fn step_mint_failed(
    state: AccountState,
    id: RequestId,
    refusal: SignInRefusal,
    status: Option<u16>,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::SigningIn {
        id: cur,
        stay,
        step: SignInStep::TokenCalls,
        prior,
        data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if cur != id {
        return (
            AccountState::SigningIn {
                id: cur,
                stay,
                step: SignInStep::TokenCalls,
                prior,
                data,
            },
            Vec::new(),
            false,
        );
    }
    (
        finish_or_restore(prior, data),
        vec![
            AccountEffect::Report(AccountReport::SignInRefused {
                refusal: refusal.clone(),
                status,
            }),
            AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Refused(refusal),
            },
        ],
        false,
    )
}

fn step_mint_client_failed(
    state: AccountState,
    id: RequestId,
    reason: String,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::SigningIn {
        id: cur,
        stay,
        step: SignInStep::TokenCalls,
        prior,
        data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if cur != id {
        return (
            AccountState::SigningIn {
                id: cur,
                stay,
                step: SignInStep::TokenCalls,
                prior,
                data,
            },
            Vec::new(),
            false,
        );
    }
    (
        finish_or_restore(prior, data),
        vec![AccountEffect::ReplySignIn {
            id,
            result: SignInReply::ClientError(reason),
        }],
        false,
    )
}

fn step_cancel(
    state: AccountState,
    op: OpId,
    sign_in: RequestId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SigningIn {
            id,
            stay,
            step,
            prior,
            data,
        } if id == sign_in => cancel_active_sign_in(id, stay, step, prior, data, op),
        AccountState::SignedIn { session, mut data } if session.by == Some(sign_in) => {
            if data.kept.is_kept_by(sign_in) && data.keychain == KeychainState::Works {
                (
                    AccountState::Forgetting {
                        kind: ForgetKind::PostCommitCancel {
                            by: sign_in,
                            keep_session: None,
                        },
                        waiters: vec![ForgetWaiter::Cancel(op)],
                        data,
                    },
                    vec![AccountEffect::KeychainForget],
                    true,
                )
            } else {
                if data.kept.is_kept_by(sign_in) {
                    data.kept = Kept::Nothing;
                }
                (
                    AccountState::SignedOut { data },
                    vec![AccountEffect::ReplyCancel { op }],
                    true,
                )
            }
        }
        // A forget that would put this sign-in's session back: the cancel ends that session
        // here, as it does a committed one, and leaves no early cancel behind.
        AccountState::Forgetting {
            mut kind,
            waiters,
            mut data,
        } if kind
            .kept_session()
            .is_some_and(|held| held.by == Some(sign_in)) =>
        {
            kind.drop_kept_session();
            let mut effects = Vec::new();
            if data.kept.is_kept_by(sign_in) && data.keychain == KeychainState::Works {
                data.queue.push_back(Queued::ForgetBy { by: sign_in, op });
            } else {
                if data.kept.is_kept_by(sign_in) {
                    data.kept = Kept::Nothing;
                }
                effects.push(AccountEffect::ReplyCancel { op });
            }
            (
                AccountState::Forgetting {
                    kind,
                    waiters,
                    data,
                },
                effects,
                true,
            )
        }
        other => cancel_queued_or_prior_or_early(other, op, sign_in),
    }
}

fn start_forget_by(
    state: AccountState,
    by: RequestId,
    op: OpId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SignedOut { mut data } => {
            if data.kept.is_kept_by(by) && data.keychain == KeychainState::Works {
                (
                    AccountState::Forgetting {
                        kind: ForgetKind::PostCommitCancel {
                            by,
                            keep_session: None,
                        },
                        waiters: vec![ForgetWaiter::Cancel(op)],
                        data,
                    },
                    vec![AccountEffect::KeychainForget],
                    false,
                )
            } else {
                if data.kept.is_kept_by(by) {
                    data.kept = Kept::Nothing;
                }
                (
                    AccountState::SignedOut { data },
                    vec![AccountEffect::ReplyCancel { op }],
                    false,
                )
            }
        }
        AccountState::SignedIn { session, mut data } => {
            if data.kept.is_kept_by(by) && data.keychain == KeychainState::Works {
                (
                    AccountState::Forgetting {
                        kind: ForgetKind::PostCommitCancel {
                            by,
                            keep_session: Some(session),
                        },
                        waiters: vec![ForgetWaiter::Cancel(op)],
                        data,
                    },
                    vec![AccountEffect::KeychainForget],
                    false,
                )
            } else {
                if data.kept.is_kept_by(by) {
                    data.kept = Kept::Nothing;
                }
                (
                    AccountState::SignedIn { session, data },
                    vec![AccountEffect::ReplyCancel { op }],
                    false,
                )
            }
        }
        mut busy => {
            push_queue(&mut busy, Queued::ForgetBy { by, op });
            (busy, Vec::new(), false)
        }
    }
}

fn cancel_active_sign_in(
    id: RequestId,
    stay: bool,
    step: SignInStep,
    prior: Option<HeldSession>,
    mut data: AccountData,
    op: OpId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match step {
        SignInStep::TokenCalls => {
            let _ = prior;
            if data.keychain == KeychainState::Missing {
                data.kept = Kept::Nothing;
                data.notice = None;
                let next_state = AccountState::SignedOut { data };
                let view = next_state.view();
                return (
                    next_state,
                    vec![
                        AccountEffect::AbortDoor43,
                        AccountEffect::ReplyCancel { op },
                        AccountEffect::ReplySignIn {
                            id,
                            result: SignInReply::Ok(view),
                        },
                    ],
                    true,
                );
            }
            (
                AccountState::Forgetting {
                    kind: ForgetKind::CancelSignIn,
                    waiters: vec![ForgetWaiter::SignIn(id)],
                    data,
                },
                vec![
                    AccountEffect::AbortDoor43,
                    AccountEffect::ReplyCancel { op },
                    AccountEffect::KeychainForget,
                ],
                false,
            )
        }
        SignInStep::Keychain {
            session,
            op: kw,
            interrupted,
        } => {
            let interrupted = match interrupted {
                None => Some(KeychainInterrupt::Cancelled),
                some => some,
            };
            (
                AccountState::SigningIn {
                    id,
                    stay,
                    step: SignInStep::Keychain {
                        session,
                        op: kw,
                        interrupted,
                    },
                    prior: None,
                    data,
                },
                vec![AccountEffect::ReplyCancel { op }],
                false,
            )
        }
        SignInStep::UndoingKeep { .. } => (
            AccountState::SigningIn {
                id,
                stay,
                step,
                prior,
                data,
            },
            vec![AccountEffect::ReplyCancel { op }],
            false,
        ),
    }
}

fn cancel_queued_or_prior_or_early(
    mut state: AccountState,
    op: OpId,
    sign_in: RequestId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let view = state.view();
    let queued_pos = state
        .data()
        .queue
        .iter()
        .position(|q| matches!(q, Queued::SignIn { id, .. } if *id == sign_in));
    if let Some(pos) = queued_pos {
        data_mut(&mut state).queue.remove(pos);
        return (
            state,
            vec![
                AccountEffect::ReplySignIn {
                    id: sign_in,
                    result: SignInReply::Ok(view),
                },
                AccountEffect::ReplyCancel { op },
            ],
            false,
        );
    }

    if let AccountState::SigningIn {
        id,
        stay,
        step,
        prior: Some(p),
        mut data,
    } = state
    {
        if p.by == Some(sign_in) {
            let mut effects = Vec::new();
            if data.kept.is_kept_by(sign_in) {
                if data.keychain == KeychainState::Works {
                    data.queue.push_back(Queued::ForgetBy { by: sign_in, op });
                } else {
                    data.kept = Kept::Nothing;
                    effects.push(AccountEffect::ReplyCancel { op });
                }
            } else {
                effects.push(AccountEffect::ReplyCancel { op });
            }
            return (
                AccountState::SigningIn {
                    id,
                    stay,
                    step,
                    prior: None,
                    data,
                },
                effects,
                true,
            );
        }
        state = AccountState::SigningIn {
            id,
            stay,
            step,
            prior: Some(p),
            data,
        };
    }

    data_mut(&mut state).record_early_cancel(sign_in);
    (state, vec![AccountEffect::ReplyCancel { op }], false)
}

fn cancel_queued_on_sign_out(
    data: &mut AccountData,
    waiters: &mut Vec<ForgetWaiter>,
    effects: &mut Vec<AccountEffect>,
) {
    let signed_out_view = AccountView {
        user: None,
        kept: data.kept.keep_state(),
        notice: data.notice,
        server: data.server.clone(),
        keychain: data.keychain,
    };
    let old = std::mem::take(&mut data.queue);
    for item in old {
        match item {
            Queued::SignIn { id, .. } => effects.push(AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(signed_out_view.clone()),
            }),
            Queued::Resume(op) => effects.push(AccountEffect::ReplyResume {
                op,
                result: ResumeReply::Ok(ResumeOutcome::NoneKept),
            }),
            Queued::ForgetBy { op, .. } => effects.push(AccountEffect::ReplyCancel { op }),
            Queued::SignOut(op) => waiters.push(ForgetWaiter::SignOut(op)),
            Queued::TokenRefused { op, .. } => waiters.push(ForgetWaiter::Refused(op)),
            Queued::Relaunch(op) => data.queue.push_back(Queued::Relaunch(op)),
        }
    }
}

fn step_sign_out(state: AccountState, op: OpId) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SignedOut { mut data } | AccountState::SignedIn { mut data, .. } => {
            if data.keychain == KeychainState::Missing {
                data.kept = Kept::Nothing;
                data.notice = None;
                let next_state = AccountState::SignedOut { data };
                let view = next_state.view();
                return (
                    next_state,
                    vec![AccountEffect::ReplySignOut { op, view }],
                    true,
                );
            }
            (
                AccountState::Forgetting {
                    kind: ForgetKind::SignOut,
                    waiters: vec![ForgetWaiter::SignOut(op)],
                    data,
                },
                vec![AccountEffect::KeychainForget],
                false,
            )
        }
        AccountState::SigningIn {
            id,
            stay,
            step,
            prior: _,
            mut data,
        } => sign_out_during_signing_in(id, stay, step, &mut data, op),
        AccountState::Resuming {
            step,
            waiters,
            mut data,
        } => sign_out_during_resuming(&step, waiters, &mut data, op),
        AccountState::Forgetting {
            mut waiters,
            mut data,
            ..
        } => {
            let mut effects = Vec::new();
            cancel_queued_on_sign_out(&mut data, &mut waiters, &mut effects);
            waiters.push(ForgetWaiter::SignOut(op));
            (
                AccountState::Forgetting {
                    kind: ForgetKind::SignOut,
                    waiters,
                    data,
                },
                effects,
                false,
            )
        }
        AccountState::Relaunching { waiters, mut data } => {
            let mut effects = Vec::new();
            cancel_queued_keeping_forgets(&mut data, &mut effects);
            data.queue.push_back(Queued::SignOut(op));
            (AccountState::Relaunching { waiters, data }, effects, false)
        }
    }
}

fn cancel_queued_keeping_forgets(data: &mut AccountData, effects: &mut Vec<AccountEffect>) {
    let view = data.view(None);
    let old = std::mem::take(&mut data.queue);
    for item in old {
        match item {
            Queued::SignIn { id, .. } => effects.push(AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(view.clone()),
            }),
            Queued::Resume(r_op) => effects.push(AccountEffect::ReplyResume {
                op: r_op,
                result: ResumeReply::Ok(ResumeOutcome::NoneKept),
            }),
            Queued::ForgetBy { op: c_op, .. } => {
                effects.push(AccountEffect::ReplyCancel { op: c_op });
            }
            other @ (Queued::SignOut(_) | Queued::TokenRefused { .. } | Queued::Relaunch(_)) => {
                data.queue.push_back(other);
            }
        }
    }
}

fn sign_out_during_signing_in(
    id: RequestId,
    stay: bool,
    step: SignInStep,
    data: &mut AccountData,
    op: OpId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let mut effects = Vec::new();
    let mut waiters = Vec::new();
    let relaunch_pending = matches!(
        &step,
        SignInStep::Keychain {
            interrupted: Some(KeychainInterrupt::Relaunched(_)),
            ..
        }
    );
    if relaunch_pending {
        cancel_queued_keeping_forgets(data, &mut effects);
    } else {
        cancel_queued_on_sign_out(data, &mut waiters, &mut effects);
    }
    let mut data = std::mem::replace(data, AccountData::placeholder());
    match step {
        SignInStep::TokenCalls => {
            effects.insert(0, AccountEffect::AbortDoor43);
            if data.keychain == KeychainState::Missing {
                data.kept = Kept::Nothing;
                data.notice = None;
                let next_state = AccountState::SignedOut { data };
                let view = next_state.view();
                effects.push(AccountEffect::ReplySignIn {
                    id,
                    result: SignInReply::Ok(view.clone()),
                });
                reply_forget_waiters(&waiters, &view, &mut effects);
                effects.push(AccountEffect::ReplySignOut { op, view });
                return (next_state, effects, true);
            }
            waiters.push(ForgetWaiter::SignIn(id));
            waiters.push(ForgetWaiter::SignOut(op));
            effects.push(AccountEffect::KeychainForget);
            (
                AccountState::Forgetting {
                    kind: ForgetKind::SignOut,
                    waiters,
                    data,
                },
                effects,
                true,
            )
        }
        SignInStep::Keychain {
            session,
            op: kw,
            interrupted,
        } => {
            let interrupted = match interrupted {
                None | Some(KeychainInterrupt::Cancelled) => {
                    waiters.push(ForgetWaiter::SignOut(op));
                    Some(KeychainInterrupt::SignedOut(waiters))
                }
                Some(KeychainInterrupt::SignedOut(mut ops)) => {
                    ops.extend(waiters);
                    ops.push(ForgetWaiter::SignOut(op));
                    Some(KeychainInterrupt::SignedOut(ops))
                }
                Some(KeychainInterrupt::Relaunched(ops)) => {
                    data.queue.push_back(Queued::SignOut(op));
                    Some(KeychainInterrupt::Relaunched(ops))
                }
            };
            (
                AccountState::SigningIn {
                    id,
                    stay,
                    step: SignInStep::Keychain {
                        session,
                        op: kw,
                        interrupted,
                    },
                    prior: None,
                    data,
                },
                effects,
                false,
            )
        }
        SignInStep::UndoingKeep {
            token,
            mut sign_outs,
            ..
        } => {
            sign_outs.extend(waiters);
            sign_outs.push(ForgetWaiter::SignOut(op));
            (
                AccountState::SigningIn {
                    id,
                    stay,
                    step: SignInStep::UndoingKeep {
                        token,
                        report_step: "sign-out",
                        sign_outs,
                    },
                    prior: None,
                    data,
                },
                effects,
                false,
            )
        }
    }
}

fn sign_out_during_resuming(
    step: &ResumeStep,
    resume_waiters: Vec<OpId>,
    data: &mut AccountData,
    op: OpId,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let mut effects = Vec::new();
    if matches!(step, ResumeStep::Door43 { .. }) {
        effects.push(AccountEffect::AbortDoor43);
    }
    for waiter in resume_waiters {
        effects.push(AccountEffect::ReplyResume {
            op: waiter,
            result: ResumeReply::Ok(ResumeOutcome::NoneKept),
        });
    }
    let mut waiters = Vec::new();
    cancel_queued_on_sign_out(data, &mut waiters, &mut effects);
    waiters.push(ForgetWaiter::SignOut(op));
    let mut data = std::mem::replace(data, AccountData::placeholder());
    match step {
        ResumeStep::Door43 { .. } if data.keychain == KeychainState::Missing => {
            data.kept = Kept::Nothing;
            data.notice = None;
            let next_state = AccountState::SignedOut { data };
            let view = next_state.view();
            reply_forget_waiters(&waiters, &view, &mut effects);
            (next_state, effects, true)
        }
        ResumeStep::Door43 { .. } => {
            effects.push(AccountEffect::KeychainForget);
            (
                AccountState::Forgetting {
                    kind: ForgetKind::SignOut,
                    waiters,
                    data,
                },
                effects,
                false,
            )
        }
        ResumeStep::Forgetting => (
            AccountState::Forgetting {
                kind: ForgetKind::SignOut,
                waiters,
                data,
            },
            effects,
            false,
        ),
    }
}

fn step_resume(state: AccountState, op: OpId) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SignedIn { .. } => (
            state,
            vec![AccountEffect::ReplyResume {
                op,
                result: ResumeReply::Ok(ResumeOutcome::Resumed),
            }],
            false,
        ),
        AccountState::SigningIn {
            prior: Some(_),
            ref data,
            ..
        } if data.queue.is_empty() => (
            state,
            vec![AccountEffect::ReplyResume {
                op,
                result: ResumeReply::Ok(ResumeOutcome::Resumed),
            }],
            false,
        ),
        AccountState::SignedOut { data } => {
            if let Some(token) = data.kept.token().cloned() {
                (
                    AccountState::Resuming {
                        step: ResumeStep::Door43 {
                            token: token.clone(),
                        },
                        waiters: vec![op],
                        data,
                    },
                    vec![AccountEffect::CheckToken { token }],
                    false,
                )
            } else {
                (
                    AccountState::SignedOut { data },
                    vec![AccountEffect::ReplyResume {
                        op,
                        result: ResumeReply::Ok(ResumeOutcome::NoneKept),
                    }],
                    false,
                )
            }
        }
        AccountState::Resuming {
            step: ResumeStep::Door43 { token },
            mut waiters,
            data,
        } if data.queue.is_empty() => {
            waiters.push(op);
            (
                AccountState::Resuming {
                    step: ResumeStep::Door43 { token },
                    waiters,
                    data,
                },
                Vec::new(),
                false,
            )
        }
        mut busy => {
            push_queue(&mut busy, Queued::Resume(op));
            (busy, Vec::new(), false)
        }
    }
}

fn step_resume_accepted(
    state: AccountState,
    token: &Token,
    session: Session,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::Resuming {
        step: ResumeStep::Door43 { token: cur },
        waiters,
        mut data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if &cur != token {
        return (
            AccountState::Resuming {
                step: ResumeStep::Door43 { token: cur },
                waiters,
                data,
            },
            Vec::new(),
            false,
        );
    }
    data.notice = None;
    let effects = waiters
        .into_iter()
        .map(|op| AccountEffect::ReplyResume {
            op,
            result: ResumeReply::Ok(ResumeOutcome::Resumed),
        })
        .collect();
    (
        AccountState::SignedIn {
            session: HeldSession { session, by: None },
            data,
        },
        effects,
        true,
    )
}

fn step_resume_refused(
    state: AccountState,
    token: &Token,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::Resuming {
        step: ResumeStep::Door43 { token: cur },
        waiters,
        mut data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if &cur != token {
        return (
            AccountState::Resuming {
                step: ResumeStep::Door43 { token: cur },
                waiters,
                data,
            },
            Vec::new(),
            false,
        );
    }
    if data.keychain == KeychainState::Missing {
        data.kept = Kept::Nothing;
        data.notice = Some(AccountNotice::SavedRefused);
        let effects = waiters
            .into_iter()
            .map(|op| AccountEffect::ReplyResume {
                op,
                result: ResumeReply::Ok(ResumeOutcome::Refused),
            })
            .collect();
        return (AccountState::SignedOut { data }, effects, true);
    }
    (
        AccountState::Resuming {
            step: ResumeStep::Forgetting,
            waiters,
            data,
        },
        vec![AccountEffect::KeychainForget],
        false,
    )
}

fn step_resume_unanswered(
    state: AccountState,
    token: &Token,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::Resuming {
        step: ResumeStep::Door43 { token: cur },
        waiters,
        mut data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if &cur != token {
        return (
            AccountState::Resuming {
                step: ResumeStep::Door43 { token: cur },
                waiters,
                data,
            },
            Vec::new(),
            false,
        );
    }
    data.notice = Some(AccountNotice::SavedUnchecked);
    let effects = waiters
        .into_iter()
        .map(|op| AccountEffect::ReplyResume {
            op,
            result: ResumeReply::Ok(ResumeOutcome::Unavailable),
        })
        .collect();
    (AccountState::SignedOut { data }, effects, true)
}

fn step_resume_client_failed(
    state: AccountState,
    token: &Token,
    reason: &str,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::Resuming {
        step: ResumeStep::Door43 { token: cur },
        waiters,
        data,
    } = state
    else {
        return (state, Vec::new(), false);
    };
    if &cur != token {
        return (
            AccountState::Resuming {
                step: ResumeStep::Door43 { token: cur },
                waiters,
                data,
            },
            Vec::new(),
            false,
        );
    }
    let effects = waiters
        .into_iter()
        .map(|op| AccountEffect::ReplyResume {
            op,
            result: ResumeReply::ClientError(reason.to_owned()),
        })
        .collect();
    (AccountState::SignedOut { data }, effects, false)
}

fn step_token_refused(
    state: AccountState,
    op: OpId,
    token: Token,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SignedOut { data } => refuse_in_quiescent(None, data, op, &token),
        AccountState::SignedIn { session, data } => {
            let keep_session = (session.session.token != token).then_some(session);
            refuse_in_quiescent(keep_session, data, op, &token)
        }
        AccountState::SigningIn {
            id,
            stay,
            step,
            prior,
            mut data,
        } => {
            let prior = prior.filter(|p| p.session.token != token);
            data.queue.push_back(Queued::TokenRefused { op, token });
            (
                AccountState::SigningIn {
                    id,
                    stay,
                    step,
                    prior,
                    data,
                },
                Vec::new(),
                false,
            )
        }
        mut busy => {
            push_queue(&mut busy, Queued::TokenRefused { op, token });
            (busy, Vec::new(), false)
        }
    }
}

fn refuse_in_quiescent(
    keep_session: Option<HeldSession>,
    mut data: AccountData,
    op: OpId,
    token: &Token,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let kept_too = data.kept.token() == Some(token);
    if kept_too && data.keychain == KeychainState::Works {
        return (
            AccountState::Forgetting {
                kind: ForgetKind::TokenRefused {
                    token: token.clone(),
                    keep_session,
                },
                waiters: vec![ForgetWaiter::Refused(op)],
                data,
            },
            vec![AccountEffect::KeychainForget],
            false,
        );
    }
    if kept_too {
        data.kept = Kept::Nothing;
    }
    data.notice = None;
    (
        finish_or_restore(keep_session, data),
        vec![AccountEffect::ReplyRefused { op }],
        true,
    )
}

fn step_relaunch(mut state: AccountState, op: OpId) -> (AccountState, Vec<AccountEffect>, bool) {
    data_mut(&mut state).early_cancels.clear();
    match state {
        AccountState::SignedOut { mut data } | AccountState::SignedIn { mut data, .. } => {
            let mut effects = cancel_queued_on_relaunch(&mut data);
            effects.push(AccountEffect::KeychainRead);
            (
                AccountState::Relaunching {
                    waiters: vec![op],
                    data,
                },
                effects,
                false,
            )
        }
        AccountState::SigningIn {
            id,
            stay: _,
            step: SignInStep::TokenCalls,
            prior: _,
            mut data,
        } => {
            let mut effects = vec![AccountEffect::AbortDoor43];
            let view = data.view(None);
            effects.push(AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(view),
            });
            effects.extend(cancel_queued_on_relaunch(&mut data));
            effects.push(AccountEffect::KeychainRead);
            (
                AccountState::Relaunching {
                    waiters: vec![op],
                    data,
                },
                effects,
                false,
            )
        }
        AccountState::SigningIn {
            id,
            stay,
            step:
                SignInStep::Keychain {
                    session,
                    op: kw,
                    interrupted,
                },
            prior: _,
            mut data,
        } => {
            let effects = cancel_queued_on_relaunch(&mut data);
            let interrupted = match interrupted {
                None | Some(KeychainInterrupt::Cancelled) => {
                    Some(KeychainInterrupt::Relaunched(vec![op]))
                }
                Some(KeychainInterrupt::Relaunched(mut ops)) => {
                    ops.push(op);
                    Some(KeychainInterrupt::Relaunched(ops))
                }
                other @ Some(KeychainInterrupt::SignedOut(_)) => {
                    data.queue.push_back(Queued::Relaunch(op));
                    other
                }
            };
            (
                AccountState::SigningIn {
                    id,
                    stay,
                    step: SignInStep::Keychain {
                        session,
                        op: kw,
                        interrupted,
                    },
                    prior: None,
                    data,
                },
                effects,
                false,
            )
        }
        AccountState::Resuming {
            step: ResumeStep::Door43 { .. },
            waiters,
            mut data,
        } => {
            let mut effects = vec![AccountEffect::AbortDoor43];
            for waiter in waiters {
                effects.push(AccountEffect::ReplyResume {
                    op: waiter,
                    result: ResumeReply::Ok(ResumeOutcome::NoneKept),
                });
            }
            effects.extend(cancel_queued_on_relaunch(&mut data));
            effects.push(AccountEffect::KeychainRead);
            (
                AccountState::Relaunching {
                    waiters: vec![op],
                    data,
                },
                effects,
                false,
            )
        }
        AccountState::Relaunching {
            mut waiters,
            mut data,
        } => {
            let effects = cancel_queued_on_relaunch(&mut data);
            waiters.push(op);
            (AccountState::Relaunching { waiters, data }, effects, false)
        }
        mut busy => {
            // A launch holds no session, so a forget in flight must not put one back.
            if let AccountState::Forgetting { kind, .. } = &mut busy {
                kind.drop_kept_session();
            }
            let data = data_mut(&mut busy);
            let effects = cancel_queued_on_relaunch(data);
            data.queue.push_back(Queued::Relaunch(op));
            (busy, effects, false)
        }
    }
}

fn cancel_queued_on_relaunch(data: &mut AccountData) -> Vec<AccountEffect> {
    let mut effects = Vec::new();
    let view = data.view(None);
    let old = std::mem::take(&mut data.queue);
    for item in old {
        match item {
            Queued::SignIn { id, .. } => effects.push(AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(view.clone()),
            }),
            Queued::Resume(op) => effects.push(AccountEffect::ReplyResume {
                op,
                result: ResumeReply::Ok(ResumeOutcome::NoneKept),
            }),
            Queued::ForgetBy { op, .. } => effects.push(AccountEffect::ReplyCancel { op }),
            Queued::TokenRefused { op, .. } => effects.push(AccountEffect::ReplyRefused { op }),
            Queued::SignOut(op) => effects.push(AccountEffect::ReplySignOut {
                op,
                view: view.clone(),
            }),
            Queued::Relaunch(op) => data.queue.push_back(Queued::Relaunch(op)),
        }
    }
    effects
}

fn step_keychain_read(
    state: AccountState,
    result: Result<Option<Token>, KeychainError>,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let AccountState::Relaunching { waiters, mut data } = state else {
        return (state, Vec::new(), false);
    };
    let (kept, keychain, report) = interpret_keychain_read(result);
    data.kept = kept;
    data.keychain = keychain;
    data.notice = None;
    let mut effects = Vec::new();
    if let Some(reason) = report {
        effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
            step: None,
            reason,
        }));
    }
    for op in waiters {
        effects.push(AccountEffect::ReplyRelaunch { op });
    }
    (AccountState::SignedOut { data }, effects, true)
}

fn step_keychain(
    state: AccountState,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match state {
        AccountState::SigningIn {
            id,
            stay,
            step:
                SignInStep::Keychain {
                    session,
                    op,
                    interrupted: None,
                },
            prior,
            data,
        } => finish_sign_in_keychain(id, stay, session, op, prior, data, outcome),
        AccountState::SigningIn {
            id,
            stay,
            step:
                SignInStep::Keychain {
                    session,
                    op,
                    interrupted: Some(interrupt),
                },
            prior: _,
            data,
        } => finish_interrupted_sign_in_keychain(id, stay, session, op, interrupt, data, outcome),
        AccountState::SigningIn {
            id,
            stay,
            step:
                SignInStep::UndoingKeep {
                    token,
                    report_step,
                    sign_outs,
                },
            prior: _,
            data,
        } => finish_undoing_keep(id, stay, token, report_step, sign_outs, data, outcome),
        AccountState::Resuming {
            step: ResumeStep::Forgetting,
            waiters,
            data,
        } => finish_resume_forget(waiters, data, outcome),
        AccountState::Forgetting {
            kind,
            waiters,
            data,
        } => finish_forgetting(kind, waiters, data, outcome),
        other => (other, Vec::new(), false),
    }
}

fn finish_sign_in_keychain(
    id: RequestId,
    stay: bool,
    session: Session,
    op: KeychainWrite,
    prior: Option<HeldSession>,
    mut data: AccountData,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    match (op, outcome) {
        (KeychainWrite::Keeping, KeychainOutcome::Kept) => {
            let kept = Kept::Token {
                token: session.token.clone(),
                by: Some(id),
            };
            commit_sign_in(id, session, kept, data, None, None)
        }
        (KeychainWrite::Keeping, KeychainOutcome::NoKeychain) => {
            data.keychain = KeychainState::Missing;
            commit_sign_in(id, session, Kept::Refused, data, None, None)
        }
        (KeychainWrite::Keeping, KeychainOutcome::KeepFailed(reason)) => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::Keychain {
                    session,
                    op: KeychainWrite::ForgettingAfterKeepFail { keep_error: reason },
                    interrupted: None,
                },
                prior,
                data,
            },
            vec![AccountEffect::KeychainForget],
            false,
        ),
        (
            op @ (KeychainWrite::Forgetting | KeychainWrite::ForgettingAfterKeepFail { .. }),
            KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_),
        )
        | (
            op @ KeychainWrite::Keeping,
            KeychainOutcome::Forgot | KeychainOutcome::ForgetFailed(_),
        ) => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::Keychain {
                    session,
                    op,
                    interrupted: None,
                },
                prior,
                data,
            },
            Vec::new(),
            false,
        ),
        (KeychainWrite::Forgetting, KeychainOutcome::Forgot) => {
            let kept = if stay { Kept::Refused } else { Kept::Nothing };
            commit_sign_in(id, session, kept, data, None, None)
        }
        (KeychainWrite::ForgettingAfterKeepFail { keep_error }, KeychainOutcome::Forgot) => {
            let kept = if stay { Kept::Refused } else { Kept::Nothing };
            commit_sign_in(id, session, kept, data, Some(keep_error), None)
        }
        (KeychainWrite::Forgetting, KeychainOutcome::NoKeychain) => {
            data.keychain = KeychainState::Missing;
            let kept = if stay { Kept::Refused } else { Kept::Nothing };
            commit_sign_in(id, session, kept, data, None, None)
        }
        (KeychainWrite::ForgettingAfterKeepFail { keep_error }, KeychainOutcome::NoKeychain) => {
            data.keychain = KeychainState::Missing;
            let kept = if stay { Kept::Refused } else { Kept::Nothing };
            commit_sign_in(id, session, kept, data, Some(keep_error), None)
        }
        (KeychainWrite::Forgetting, KeychainOutcome::ForgetFailed(reason)) => {
            let kept = data.kept.clone();
            commit_sign_in(id, session, kept, data, None, Some(reason))
        }
        (
            KeychainWrite::ForgettingAfterKeepFail { keep_error },
            KeychainOutcome::ForgetFailed(reason),
        ) => {
            let kept = data.kept.clone();
            commit_sign_in(id, session, kept, data, Some(keep_error), Some(reason))
        }
    }
}

fn finish_interrupted_sign_in_keychain(
    id: RequestId,
    stay: bool,
    session: Session,
    op: KeychainWrite,
    interrupt: KeychainInterrupt,
    mut data: AccountData,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    if let KeychainInterrupt::Relaunched(ops) = interrupt {
        let view = data.view(None);
        return (
            AccountState::Relaunching { waiters: ops, data },
            vec![
                AccountEffect::ReplySignIn {
                    id,
                    result: SignInReply::Ok(view),
                },
                AccountEffect::KeychainRead,
            ],
            true,
        );
    }

    let (sign_outs, report_step) = match interrupt {
        KeychainInterrupt::Cancelled | KeychainInterrupt::Relaunched(_) => (Vec::new(), "cancel"),
        KeychainInterrupt::SignedOut(ops) => (ops, "sign-out"),
    };

    match (op, outcome) {
        (KeychainWrite::Keeping, KeychainOutcome::Kept) => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::UndoingKeep {
                    token: session.token,
                    report_step,
                    sign_outs,
                },
                prior: None,
                data,
            },
            vec![AccountEffect::KeychainForget],
            false,
        ),
        (KeychainWrite::Keeping, KeychainOutcome::KeepFailed(_)) => {
            let kind = if sign_outs.is_empty() {
                ForgetKind::CancelSignIn
            } else {
                ForgetKind::SignOut
            };
            let mut waiters = vec![ForgetWaiter::SignIn(id)];
            waiters.extend(sign_outs);
            (
                AccountState::Forgetting {
                    kind,
                    waiters,
                    data,
                },
                vec![AccountEffect::KeychainForget],
                false,
            )
        }
        (_, KeychainOutcome::NoKeychain) => {
            clear_kept_and_notice(&mut data, true);
            finish_interrupted_sign_out(id, &sign_outs, data, Vec::new())
        }
        (
            KeychainWrite::Forgetting | KeychainWrite::ForgettingAfterKeepFail { .. },
            KeychainOutcome::Forgot,
        ) => {
            clear_kept_and_notice(&mut data, false);
            finish_interrupted_sign_out(id, &sign_outs, data, Vec::new())
        }
        (
            KeychainWrite::Forgetting | KeychainWrite::ForgettingAfterKeepFail { .. },
            KeychainOutcome::ForgetFailed(reason),
        ) => {
            let mut effects = Vec::new();
            if !sign_outs.is_empty() {
                data.notice = Some(AccountNotice::SignOutFailed);
                effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
                    step: Some("sign-out"),
                    reason,
                }));
            }
            finish_interrupted_sign_out(id, &sign_outs, data, effects)
        }
        (
            op @ (KeychainWrite::Forgetting | KeychainWrite::ForgettingAfterKeepFail { .. }),
            KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_),
        )
        | (
            op @ KeychainWrite::Keeping,
            KeychainOutcome::Forgot | KeychainOutcome::ForgetFailed(_),
        ) => (
            AccountState::SigningIn {
                id,
                stay,
                step: SignInStep::Keychain {
                    session,
                    op,
                    interrupted: Some(if sign_outs.is_empty() {
                        KeychainInterrupt::Cancelled
                    } else {
                        KeychainInterrupt::SignedOut(sign_outs)
                    }),
                },
                prior: None,
                data,
            },
            Vec::new(),
            false,
        ),
    }
}

fn finish_interrupted_sign_out(
    id: RequestId,
    sign_outs: &[ForgetWaiter],
    data: AccountData,
    mut effects: Vec<AccountEffect>,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let next_state = AccountState::SignedOut { data };
    let view = next_state.view();
    effects.push(AccountEffect::ReplySignIn {
        id,
        result: SignInReply::Ok(view.clone()),
    });
    reply_forget_waiters(sign_outs, &view, &mut effects);
    (next_state, effects, true)
}

fn clear_kept_and_notice(data: &mut AccountData, no_keychain: bool) {
    if no_keychain {
        data.keychain = KeychainState::Missing;
    }
    data.kept = Kept::Nothing;
    data.notice = None;
}

fn finish_undoing_keep(
    id: RequestId,
    stay: bool,
    token: Token,
    report_step: &'static str,
    sign_outs: Vec<ForgetWaiter>,
    mut data: AccountData,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let mut effects = Vec::new();
    match outcome {
        KeychainOutcome::Forgot => clear_kept_and_notice(&mut data, false),
        KeychainOutcome::NoKeychain => clear_kept_and_notice(&mut data, true),
        KeychainOutcome::ForgetFailed(reason) => {
            data.kept = Kept::Token {
                token,
                by: Some(id),
            };
            data.notice = Some(AccountNotice::SignOutFailed);
            effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
                step: Some(report_step),
                reason,
            }));
        }
        KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_) => {
            return (
                AccountState::SigningIn {
                    id,
                    stay,
                    step: SignInStep::UndoingKeep {
                        token,
                        report_step,
                        sign_outs,
                    },
                    prior: None,
                    data,
                },
                Vec::new(),
                false,
            );
        }
    }
    finish_interrupted_sign_out(id, &sign_outs, data, effects)
}

fn finish_resume_forget(
    waiters: Vec<OpId>,
    mut data: AccountData,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    let mut effects = Vec::new();
    match outcome {
        KeychainOutcome::Forgot => {
            data.kept = Kept::Nothing;
        }
        KeychainOutcome::NoKeychain => {
            data.keychain = KeychainState::Missing;
            data.kept = Kept::Nothing;
        }
        KeychainOutcome::ForgetFailed(reason) => {
            effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
                step: Some("resume"),
                reason,
            }));
        }
        KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_) => {
            return (
                AccountState::Resuming {
                    step: ResumeStep::Forgetting,
                    waiters,
                    data,
                },
                Vec::new(),
                false,
            );
        }
    }
    data.notice = Some(AccountNotice::SavedRefused);
    for op in waiters {
        effects.push(AccountEffect::ReplyResume {
            op,
            result: ResumeReply::Ok(ResumeOutcome::Refused),
        });
    }
    (AccountState::SignedOut { data }, effects, true)
}

fn reply_forget_waiters(
    waiters: &[ForgetWaiter],
    view: &AccountView,
    effects: &mut Vec<AccountEffect>,
) {
    for w in waiters {
        match w {
            ForgetWaiter::SignOut(op) => effects.push(AccountEffect::ReplySignOut {
                op: *op,
                view: view.clone(),
            }),
            ForgetWaiter::SignIn(id) => effects.push(AccountEffect::ReplySignIn {
                id: *id,
                result: SignInReply::Ok(view.clone()),
            }),
            ForgetWaiter::Cancel(op) => effects.push(AccountEffect::ReplyCancel { op: *op }),
            ForgetWaiter::Refused(op) => effects.push(AccountEffect::ReplyRefused { op: *op }),
        }
    }
}

fn finish_forgetting(
    kind: ForgetKind,
    waiters: Vec<ForgetWaiter>,
    mut data: AccountData,
    outcome: KeychainOutcome,
) -> (AccountState, Vec<AccountEffect>, bool) {
    if matches!(
        outcome,
        KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_)
    ) {
        return (
            AccountState::Forgetting {
                kind,
                waiters,
                data,
            },
            Vec::new(),
            false,
        );
    }

    let mut effects = Vec::new();
    let keep_session = match &kind {
        ForgetKind::TokenRefused { keep_session, .. }
        | ForgetKind::PostCommitCancel { keep_session, .. } => keep_session.clone(),
        ForgetKind::SignOut | ForgetKind::CancelSignIn => None,
    };

    let no_keychain = matches!(outcome, KeychainOutcome::NoKeychain);
    match (&kind, outcome) {
        (
            ForgetKind::SignOut | ForgetKind::CancelSignIn,
            KeychainOutcome::Forgot | KeychainOutcome::NoKeychain,
        ) => clear_kept_and_notice(&mut data, no_keychain),
        (
            ForgetKind::PostCommitCancel { by, .. },
            KeychainOutcome::Forgot | KeychainOutcome::NoKeychain,
        ) => {
            if no_keychain {
                data.keychain = KeychainState::Missing;
            }
            if data.kept.is_kept_by(*by) {
                data.kept = Kept::Nothing;
            }
        }
        (
            ForgetKind::SignOut | ForgetKind::CancelSignIn | ForgetKind::PostCommitCancel { .. },
            KeychainOutcome::ForgetFailed(reason),
        ) => {
            data.notice = Some(AccountNotice::SignOutFailed);
            effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
                step: Some("sign-out"),
                reason,
            }));
        }
        (
            ForgetKind::TokenRefused { token, .. },
            KeychainOutcome::Forgot | KeychainOutcome::NoKeychain,
        ) => {
            if no_keychain {
                data.keychain = KeychainState::Missing;
            }
            if data.kept.token() == Some(token) {
                data.kept = Kept::Nothing;
            }
            data.notice = None;
        }
        (ForgetKind::TokenRefused { .. }, KeychainOutcome::ForgetFailed(reason)) => {
            effects.push(AccountEffect::Report(AccountReport::KeychainFailed {
                step: Some("refused"),
                reason,
            }));
            data.notice = None;
        }
        (_, KeychainOutcome::Kept | KeychainOutcome::KeepFailed(_)) => {}
    }

    let next_state = finish_or_restore(keep_session, data);
    let view = next_state.view();
    reply_forget_waiters(&waiters, &view, &mut effects);
    (next_state, effects, true)
}
