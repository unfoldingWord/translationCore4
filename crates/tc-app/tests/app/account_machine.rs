//! Model and property tests of [`tc_app::account::machine`], run directly on the pure
//! transition function with no fake Door43 server, no held keychain, and no sleep.

use std::collections::{HashSet, VecDeque};

use proptest::prelude::*;
use tc_api::account::{AccountNotice, AccountView, KeepState, KeychainState};
use tc_api::ids::RequestId;
use tc_api::refusal::SignInRefusal;
use tc_app::account::machine::{
    AccountData, AccountEffect, AccountEvent, AccountMachine, AccountState, CredentialsCheck,
    EARLY_CANCELS, ForgetKind, ForgetWaiter, HeldSession, Kept, KeychainInterrupt, KeychainWrite,
    OpId, Queued, ResumeStep, SignInReply, SignInStep, next,
};
use tc_app::account::{Keychain, KeychainError, MemKeychain, MemKeychainMode};
use tc_door43::{ServerUrl, Session, Token};

use super::common::{rid, token};

fn server() -> ServerUrl {
    "https://git.door43.org".parse().unwrap()
}

fn session(user: &str, tok: &str) -> Session {
    Session {
        username: user.parse().unwrap(),
        token: token(tok),
    }
}

fn data(kept: Kept, keychain: KeychainState, notice: Option<AccountNotice>) -> AccountData {
    AccountData {
        kept,
        keychain,
        notice,
        server: "git.door43.org".to_owned(),
        queue: VecDeque::new(),
        early_cancels: VecDeque::new(),
    }
}

fn all_states() -> Vec<AccountState> {
    let tok1 = token("tok-1");
    let tok2 = token("tok-2");
    let sess1 = HeldSession {
        session: session("translator", "tok-1"),
        by: Some(rid(1)),
    };
    let sess_resumed = HeldSession {
        session: session("translator", "tok-1"),
        by: None,
    };
    let sess2 = session("translator", "tok-2");

    vec![
        AccountState::SignedOut {
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SignedOut {
            data: data(
                Kept::Refused,
                KeychainState::Missing,
                Some(AccountNotice::SavedRefused),
            ),
        },
        AccountState::SignedOut {
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: None,
                },
                KeychainState::Works,
                Some(AccountNotice::SavedUnchecked),
            ),
        },
        AccountState::SignedIn {
            session: sess1.clone(),
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::SignedIn {
            session: sess_resumed.clone(),
            data: data(Kept::Nothing, KeychainState::Missing, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::TokenCalls,
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: false,
            step: SignInStep::TokenCalls,
            prior: Some(sess1.clone()),
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::Keychain {
                session: sess2.clone(),
                op: KeychainWrite::Keeping,
                interrupted: None,
            },
            prior: Some(sess1.clone()),
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: false,
            step: SignInStep::Keychain {
                session: sess2.clone(),
                op: KeychainWrite::Forgetting,
                interrupted: None,
            },
            prior: None,
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: None,
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::Keychain {
                session: sess2.clone(),
                op: KeychainWrite::ForgettingAfterKeepFail {
                    keep_error: "locked".to_owned(),
                },
                interrupted: None,
            },
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::Keychain {
                session: sess2.clone(),
                op: KeychainWrite::Keeping,
                interrupted: Some(KeychainInterrupt::Cancelled),
            },
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::Keychain {
                session: sess2.clone(),
                op: KeychainWrite::Keeping,
                interrupted: Some(KeychainInterrupt::SignedOut(vec![ForgetWaiter::SignOut(
                    OpId(10),
                )])),
            },
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::Keychain {
                session: sess2,
                op: KeychainWrite::Keeping,
                interrupted: Some(KeychainInterrupt::Relaunched(vec![OpId(11)])),
            },
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::SigningIn {
            id: rid(2),
            stay: true,
            step: SignInStep::UndoingKeep {
                token: tok2.clone(),
                report_step: "sign-out",
                sign_outs: vec![ForgetWaiter::SignOut(OpId(12))],
            },
            prior: None,
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::Resuming {
            step: ResumeStep::Door43 {
                token: tok1.clone(),
            },
            waiters: vec![OpId(13)],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: None,
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Resuming {
            step: ResumeStep::Forgetting,
            waiters: vec![OpId(14)],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: None,
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Forgetting {
            kind: ForgetKind::SignOut,
            waiters: vec![ForgetWaiter::SignOut(OpId(15))],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: None,
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Forgetting {
            kind: ForgetKind::CancelSignIn,
            waiters: vec![ForgetWaiter::SignIn(rid(2))],
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
        AccountState::Forgetting {
            kind: ForgetKind::PostCommitCancel {
                by: rid(1),
                keep_session: None,
            },
            waiters: vec![ForgetWaiter::Cancel(OpId(16))],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Forgetting {
            kind: ForgetKind::PostCommitCancel {
                by: rid(1),
                keep_session: Some(sess1.clone()),
            },
            waiters: vec![ForgetWaiter::Cancel(OpId(17))],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Forgetting {
            kind: ForgetKind::TokenRefused {
                token: tok1.clone(),
                keep_session: None,
            },
            waiters: vec![ForgetWaiter::Refused(OpId(18))],
            data: data(
                Kept::Token {
                    token: tok1.clone(),
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Forgetting {
            kind: ForgetKind::TokenRefused {
                token: tok1.clone(),
                keep_session: Some(sess1),
            },
            waiters: vec![ForgetWaiter::Refused(OpId(19))],
            data: data(
                Kept::Token {
                    token: tok1,
                    by: Some(rid(1)),
                },
                KeychainState::Works,
                None,
            ),
        },
        AccountState::Relaunching {
            waiters: vec![OpId(20)],
            data: data(Kept::Nothing, KeychainState::Works, None),
        },
    ]
}

fn all_events() -> Vec<AccountEvent> {
    let tok1 = token("tok-1");
    let tok2 = token("tok-2");
    let tok_other = token("tok-other");
    let sess2 = session("translator", "tok-2");
    let sess1 = session("translator", "tok-1");

    vec![
        AccountEvent::State,
        AccountEvent::SignIn {
            id: rid(3),
            credentials: CredentialsCheck::Valid,
            stay: true,
        },
        AccountEvent::SignIn {
            id: rid(4),
            credentials: CredentialsCheck::Invalid,
            stay: false,
        },
        AccountEvent::CancelSignIn {
            op: OpId(100),
            sign_in: rid(1),
        },
        AccountEvent::CancelSignIn {
            op: OpId(101),
            sign_in: rid(2),
        },
        AccountEvent::CancelSignIn {
            op: OpId(102),
            sign_in: rid(99),
        },
        AccountEvent::SignOut { op: OpId(103) },
        AccountEvent::Resume { op: OpId(104) },
        AccountEvent::TokenRefused {
            op: OpId(105),
            token: tok1.clone(),
        },
        AccountEvent::TokenRefused {
            op: OpId(106),
            token: tok_other.clone(),
        },
        AccountEvent::Relaunch { op: OpId(107) },
        AccountEvent::Minted {
            id: rid(2),
            session: sess2,
        },
        AccountEvent::Minted {
            id: rid(99),
            session: sess1.clone(),
        },
        AccountEvent::MintFailed {
            id: rid(2),
            refusal: SignInRefusal::AuthFailed,
            status: Some(401),
        },
        AccountEvent::MintFailed {
            id: rid(99),
            refusal: SignInRefusal::Offline,
            status: None,
        },
        AccountEvent::MintClientFailed {
            id: rid(2),
            reason: "no tls".to_owned(),
        },
        AccountEvent::ResumeAccepted {
            token: tok1.clone(),
            session: sess1,
        },
        AccountEvent::ResumeAccepted {
            token: tok_other.clone(),
            session: session("translator", "tok-other"),
        },
        AccountEvent::ResumeRefused {
            token: tok1.clone(),
        },
        AccountEvent::ResumeRefused {
            token: tok_other.clone(),
        },
        AccountEvent::ResumeUnanswered { token: tok1 },
        AccountEvent::ResumeUnanswered { token: tok_other },
        AccountEvent::ResumeClientFailed {
            token: tok2.clone(),
            reason: "no tls".to_owned(),
        },
        AccountEvent::Kept,
        AccountEvent::KeepFailed {
            reason: "locked".to_owned(),
        },
        AccountEvent::Forgot,
        AccountEvent::ForgetFailed {
            reason: "locked".to_owned(),
        },
        AccountEvent::NoKeychain,
        AccountEvent::KeychainRead {
            result: Ok(Some(tok2)),
        },
        AccountEvent::KeychainRead { result: Ok(None) },
        AccountEvent::KeychainRead {
            result: Err(KeychainError::NoKeychain),
        },
        AccountEvent::KeychainRead {
            result: Err(KeychainError::Failed("locked".to_owned())),
        },
    ]
}

fn is_reply(effect: &AccountEffect) -> bool {
    matches!(
        effect,
        AccountEffect::ReplySignIn { .. }
            | AccountEffect::ReplyCancel { .. }
            | AccountEffect::ReplySignOut { .. }
            | AccountEffect::ReplyResume { .. }
            | AccountEffect::ReplyRefused { .. }
            | AccountEffect::ReplyRelaunch { .. }
    )
}

#[test]
fn every_state_answers_every_event_and_keeps_invariants() {
    for state in all_states() {
        for event in all_events() {
            let before_view = state.view();
            let (after, effects) = next(state.clone(), event.clone());

            assert!(
                !after.is_quiescent() || after.data().queue.is_empty(),
                "quiescent state must have an empty queue: {state:?} + {event:?} -> {after:?}"
            );
            assert!(
                after.data().early_cancels.len() <= EARLY_CANCELS,
                "early_cancels exceeded bound: {state:?} + {event:?}"
            );

            if matches!(event, AccountEvent::State) {
                assert_eq!(after, state);
                assert_eq!(effects, vec![AccountEffect::AnswerState(before_view)]);
                continue;
            }

            let after_view = after.view();
            let published: Vec<&AccountView> = effects
                .iter()
                .filter_map(|e| match e {
                    AccountEffect::Publish(v) => Some(v),
                    _ => None,
                })
                .collect();
            if after_view != before_view {
                assert!(
                    !published.is_empty(),
                    "view changed without Publish: {state:?} + {event:?}"
                );
            }
            if let Some(last_pub) = published.last() {
                assert_eq!(
                    *last_pub, &after_view,
                    "last Publish frame must match final state view: {state:?} + {event:?}"
                );
            }
            let mut current_view = before_view.clone();
            for effect in &effects {
                match effect {
                    AccountEffect::Publish(v) => current_view = v.clone(),
                    AccountEffect::ReplySignIn {
                        result: SignInReply::Ok(v),
                        ..
                    }
                    | AccountEffect::ReplySignOut { view: v, .. } => {
                        assert_eq!(
                            v, &current_view,
                            "Publish must precede Reply with matching view: {effects:?}"
                        );
                    }
                    _ => {}
                }
            }
            if state.data().queue.is_empty()
                && let Some(last_pub_pos) = effects
                    .iter()
                    .rposition(|e| matches!(e, AccountEffect::Publish(_)))
                && let Some(first_reply) = effects.iter().position(is_reply)
            {
                assert!(
                    last_pub_pos < first_reply,
                    "Publish must precede Reply: {effects:?}"
                );
            }
        }
    }

    // Explicit checks for INV-SIGN-OUT-INVALIDATES-INFLIGHT across every in-flight phase.
    let srv = server();

    // 1. SignOut during SigningIn(TokenCalls) aborts Door43 and signs nobody in.
    let (mut m, _) = AccountMachine::at_start(Ok(None), &srv);
    let eff = m.apply(AccountEvent::SignIn {
        id: rid(1),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    assert!(eff.contains(&AccountEffect::MintToken { id: rid(1) }));
    let eff = m.apply(AccountEvent::SignOut { op: OpId(1) });
    assert!(eff.contains(&AccountEffect::AbortDoor43));
    assert!(eff.contains(&AccountEffect::KeychainForget));
    // Even if Door43 answer arrives late, it is ignored.
    let late = m.apply(AccountEvent::Minted {
        id: rid(1),
        session: session("translator", "late-tok"),
    });
    assert!(late.is_empty());
    let eff = m.apply(AccountEvent::Forgot);
    assert!(eff.contains(&AccountEffect::ReplySignIn {
        id: rid(1),
        result: SignInReply::Ok(m.view()),
    }));
    assert!(eff.contains(&AccountEffect::ReplySignOut {
        op: OpId(1),
        view: m.view(),
    }));
    assert_eq!(
        (m.view().user, m.view().kept),
        (None, KeepState::NotKept),
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: sign-out during TokenCalls left account signed in"
    );

    // 2. SignOut during SigningIn(Keychain(Keeping)) never commits session even after Kept.
    let (mut m, _) = AccountMachine::at_start(Ok(None), &srv);
    m.apply(AccountEvent::SignIn {
        id: rid(10),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    let eff = m.apply(AccountEvent::Minted {
        id: rid(10),
        session: session("translator", "tok-10"),
    });
    assert!(eff.contains(&AccountEffect::KeychainKeep {
        token: token("tok-10")
    }));
    m.apply(AccountEvent::SignOut { op: OpId(2) });
    let eff = m.apply(AccountEvent::Kept);
    assert!(
        eff.contains(&AccountEffect::KeychainForget),
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: must undo kept token instead of committing"
    );
    assert_eq!(
        m.view().user,
        None,
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: sign-in committed after Sign out during keychain write"
    );
    let eff = m.apply(AccountEvent::Forgot);
    assert!(matches!(m.state(), AccountState::SignedOut { .. }));
    assert_eq!(
        (m.view().user, m.view().kept),
        (None, KeepState::NotKept),
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: kept token survived Sign out"
    );
    assert!(
        eff.iter().any(|e| matches!(
            e,
            AccountEffect::ReplySignIn {
                id,
                result: SignInReply::Ok(v)
            } if *id == rid(10) && v.user.is_none()
        )),
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: sign-in replied with signed-in user"
    );
    assert!(
        eff.iter().any(|e| matches!(
            e,
            AccountEffect::ReplySignOut { op, view } if *op == OpId(2) && view.user.is_none()
        )),
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: sign-out reply still had a user"
    );

    // 3. SignOut during SigningIn(Keychain(Keeping)) when undo ForgetFailed still leaves user=None.
    let (mut m, _) = AccountMachine::at_start(Ok(None), &srv);
    m.apply(AccountEvent::SignIn {
        id: rid(11),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    m.apply(AccountEvent::Minted {
        id: rid(11),
        session: session("translator", "tok-11"),
    });
    m.apply(AccountEvent::SignOut { op: OpId(3) });
    m.apply(AccountEvent::Kept);
    m.apply(AccountEvent::ForgetFailed {
        reason: "locked".to_owned(),
    });
    assert_eq!(
        m.view().user,
        None,
        "INV-SIGN-OUT-INVALIDATES-INFLIGHT: ForgetFailed must not sign user in"
    );
    assert_eq!(m.view().kept, KeepState::Kept);
    assert_eq!(m.view().notice, Some(AccountNotice::SignOutFailed));

    // 4. SignIn queued before SignOut is cancelled, while SignIn arriving after SignOut runs next.
    let (mut m, _) = AccountMachine::at_start(Ok(None), &srv);
    m.apply(AccountEvent::SignIn {
        id: rid(20),
        credentials: CredentialsCheck::Valid,
        stay: false,
    });
    m.apply(AccountEvent::SignIn {
        id: rid(21),
        credentials: CredentialsCheck::Valid,
        stay: false,
    });
    let eff = m.apply(AccountEvent::SignOut { op: OpId(4) });
    assert!(eff.iter().any(|e| matches!(
        e,
        AccountEffect::ReplySignIn {
            id,
            result: SignInReply::Ok(v)
        } if *id == rid(21) && v.user.is_none()
    )));
    m.apply(AccountEvent::SignIn {
        id: rid(22),
        credentials: CredentialsCheck::Valid,
        stay: false,
    });
    let eff = m.apply(AccountEvent::Forgot);
    assert!(
        eff.contains(&AccountEffect::MintToken { id: rid(22) }),
        "sign-in arriving after SignOut must run once SignOut finishes"
    );

    // 5. KeepFailed falls back to KeychainForget (tC4 #366) and preserves earlier token if ForgetFailed.
    let (mut m, _) = AccountMachine::at_start(Ok(Some(token("old"))), &srv);
    m.apply(AccountEvent::SignIn {
        id: rid(30),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    m.apply(AccountEvent::Minted {
        id: rid(30),
        session: session("translator", "new"),
    });
    let eff = m.apply(AccountEvent::KeepFailed {
        reason: "locked".to_owned(),
    });
    assert_eq!(eff, vec![AccountEffect::KeychainForget]);
    m.apply(AccountEvent::ForgetFailed {
        reason: "locked".to_owned(),
    });
    assert_eq!(m.view().user.as_deref(), Some("translator"));
    assert_eq!(m.view().kept, KeepState::Kept);
    assert_eq!(m.state().kept_token(), Some(&token("old")));

    // 6. Early cancel bounds to EARLY_CANCELS and deduplicates.
    let (mut m, _) = AccountMachine::at_start(Ok(None), &srv);
    for i in 1..=25u8 {
        m.apply(AccountEvent::CancelSignIn {
            op: OpId(u64::from(i)),
            sign_in: rid(i),
        });
    }
    assert_eq!(m.state().data().early_cancels.len(), EARLY_CANCELS);
    let eff = m.apply(AccountEvent::SignIn {
        id: rid(25),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    assert!(eff.iter().any(|e| matches!(
        e,
        AccountEffect::ReplySignIn {
            id,
            result: SignInReply::Ok(v)
        } if *id == rid(25) && v.user.is_none()
    )));
    assert!(!eff.contains(&AccountEffect::MintToken { id: rid(25) }));

    // 7. Cancelling during SignInStep::Keychain clears any prior stale notice when keychain empties.
    let (mut m, _) = AccountMachine::at_start(Ok(Some(token("old-tok"))), &srv);
    m.apply(AccountEvent::Resume { op: OpId(50) });
    m.apply(AccountEvent::ResumeUnanswered {
        token: token("old-tok"),
    });
    assert_eq!(m.view().notice, Some(AccountNotice::SavedUnchecked));
    m.apply(AccountEvent::SignIn {
        id: rid(31),
        credentials: CredentialsCheck::Valid,
        stay: false,
    });
    m.apply(AccountEvent::Minted {
        id: rid(31),
        session: session("translator", "tok-31"),
    });
    m.apply(AccountEvent::CancelSignIn {
        op: OpId(51),
        sign_in: rid(31),
    });
    m.apply(AccountEvent::Forgot);
    assert_eq!(
        (m.view().user, m.view().kept, m.view().notice),
        (None, KeepState::NotKept, None)
    );
}

#[derive(Debug, Clone, Copy)]
enum Action {
    State,
    SignIn { stay: bool, valid: bool },
    Cancel { offset: usize },
    SignOut,
    Resume,
    TokenRefused { use_current: bool },
    Relaunch,
    FinishDoor43Ok,
    FinishDoor43Fail,
    FinishDoor43Unanswered,
    StaleDoor43,
    FinishKeychain,
    SetKeychainMode(MemKeychainMode),
}

fn action_strategy() -> impl Strategy<Value = Action> {
    prop_oneof![
        1 => Just(Action::State),
        3 => (any::<bool>(), 4u8..5).prop_map(|(stay, v)| Action::SignIn { stay, valid: v != 0 }),
        1 => Just(Action::SignIn { stay: false, valid: false }),
        2 => (0usize..6).prop_map(|offset| Action::Cancel { offset }),
        2 => Just(Action::SignOut),
        2 => Just(Action::Resume),
        1 => any::<bool>().prop_map(|use_current| Action::TokenRefused { use_current }),
        1 => Just(Action::Relaunch),
        3 => Just(Action::FinishDoor43Ok),
        1 => Just(Action::FinishDoor43Fail),
        1 => Just(Action::FinishDoor43Unanswered),
        1 => Just(Action::StaleDoor43),
        4 => Just(Action::FinishKeychain),
        1 => prop_oneof![
            Just(MemKeychainMode::Working),
            Just(MemKeychainMode::FailingKeep),
            Just(MemKeychainMode::FailingForget),
            Just(MemKeychainMode::NoKeychain),
        ].prop_map(Action::SetKeychainMode),
    ]
}

#[derive(Debug, Clone)]
enum Door43InFlight {
    Mint(RequestId),
    Check(Token),
}

#[derive(Debug, Clone)]
enum KeychainInFlight {
    Keep(Token),
    Forget,
    Read,
}

struct Harness {
    machine: AccountMachine,
    keychain: MemKeychain,
    last_frame: AccountView,
    door43: Option<Door43InFlight>,
    keychain_op: Option<KeychainInFlight>,
    next_req: u64,
    next_op: u64,
    next_tok: u64,
    issued_sign_ins: Vec<RequestId>,
    replied_sign_ins: HashSet<RequestId>,
    pending_ops: HashSet<OpId>,
    replied_ops: HashSet<OpId>,
    invalidated_sign_ins: HashSet<RequestId>,
    known_tokens: Vec<Token>,
}

impl Harness {
    fn new(seed_token: Option<Token>, mode: MemKeychainMode) -> Self {
        let keychain = MemKeychain::with_mode(mode);
        if let Some(tok) = &seed_token {
            keychain.seed(tok.clone());
        }
        let (machine, _) = AccountMachine::at_start(keychain.read(), &server());
        let last_frame = machine.view();
        let mut known_tokens = vec![token("stale-tok")];
        if let Some(tok) = seed_token {
            known_tokens.push(tok);
        }
        Self {
            machine,
            keychain,
            last_frame,
            door43: None,
            keychain_op: None,
            next_req: 1,
            next_op: 1,
            next_tok: 1,
            issued_sign_ins: Vec::new(),
            replied_sign_ins: HashSet::new(),
            pending_ops: HashSet::new(),
            replied_ops: HashSet::new(),
            invalidated_sign_ins: HashSet::new(),
            known_tokens,
        }
    }

    fn alloc_rid(&mut self) -> RequestId {
        let n = self.next_req;
        self.next_req += 1;
        let mut bytes = [0u8; 16];
        bytes[8..].copy_from_slice(&n.to_be_bytes());
        RequestId::from_bytes(bytes)
    }

    fn alloc_op(&mut self) -> OpId {
        let n = self.next_op;
        self.next_op += 1;
        OpId(n)
    }

    fn alloc_token(&mut self) -> Token {
        let n = self.next_tok;
        self.next_tok += 1;
        let tok = token(&format!("tok-{n}"));
        self.known_tokens.push(tok.clone());
        tok
    }

    fn apply_event(&mut self, event: AccountEvent) {
        if matches!(event, AccountEvent::SignOut { .. }) {
            if let AccountState::SigningIn { id, .. } = self.machine.state() {
                self.invalidated_sign_ins.insert(*id);
            }
            for item in &self.machine.state().data().queue {
                if let Queued::SignIn { id, .. } = item {
                    self.invalidated_sign_ins.insert(*id);
                }
            }
        }
        if matches!(event, AccountEvent::Relaunch { .. }) {
            if let AccountState::SigningIn { id, .. } = self.machine.state() {
                self.invalidated_sign_ins.insert(*id);
            }
            for item in &self.machine.state().data().queue {
                if let Queued::SignIn { id, .. } = item {
                    self.invalidated_sign_ins.insert(*id);
                }
            }
        }

        let effects = self.machine.apply(event);
        for effect in effects {
            match effect {
                AccountEffect::AnswerState(v) => {
                    assert_eq!(v, self.machine.view());
                }
                AccountEffect::Publish(v) => {
                    self.last_frame = v;
                }
                AccountEffect::Report(_) => {}
                AccountEffect::AbortDoor43 => {
                    self.door43 = None;
                }
                AccountEffect::MintToken { id } => {
                    assert!(
                        self.door43.is_none(),
                        "at most one Door43 op may run at a time"
                    );
                    self.door43 = Some(Door43InFlight::Mint(id));
                }
                AccountEffect::CheckToken { token } => {
                    assert!(
                        self.door43.is_none(),
                        "at most one Door43 op may run at a time"
                    );
                    self.door43 = Some(Door43InFlight::Check(token));
                }
                AccountEffect::KeychainKeep { token } => {
                    assert!(
                        self.keychain_op.is_none(),
                        "at most one keychain op may run at a time"
                    );
                    self.keychain_op = Some(KeychainInFlight::Keep(token));
                }
                AccountEffect::KeychainForget => {
                    assert!(
                        self.keychain_op.is_none(),
                        "at most one keychain op may run at a time"
                    );
                    self.keychain_op = Some(KeychainInFlight::Forget);
                }
                AccountEffect::KeychainRead => {
                    assert!(
                        self.keychain_op.is_none(),
                        "at most one keychain op may run at a time"
                    );
                    self.keychain_op = Some(KeychainInFlight::Read);
                }
                AccountEffect::ReplySignIn { id, result } => {
                    assert!(
                        self.replied_sign_ins.insert(id),
                        "duplicate ReplySignIn for {id:?}"
                    );
                    if let SignInReply::Ok(view) = result
                        && self.invalidated_sign_ins.contains(&id)
                    {
                        assert_eq!(
                            view.user, None,
                            "INV-SIGN-OUT-INVALIDATES-INFLIGHT: abandoned sign-in answered a user"
                        );
                    }
                }
                AccountEffect::ReplyCancel { op }
                | AccountEffect::ReplyRefused { op }
                | AccountEffect::ReplyRelaunch { op }
                | AccountEffect::ReplyResume { op, .. } => {
                    assert!(self.pending_ops.remove(&op), "unknown op {op:?}");
                    assert!(self.replied_ops.insert(op), "duplicate reply for {op:?}");
                }
                AccountEffect::ReplySignOut { op, view } => {
                    assert!(self.pending_ops.remove(&op), "unknown op {op:?}");
                    assert!(self.replied_ops.insert(op), "duplicate reply for {op:?}");
                    assert_eq!(view.user, None);
                }
            }
        }
        self.assert_step_invariants();
    }

    fn assert_step_invariants(&self) {
        let view = self.machine.view();
        assert_eq!(
            self.last_frame, view,
            "last Account frame must equal machine state view"
        );
        assert!(self.machine.state().data().early_cancels.len() <= EARLY_CANCELS);
        if let AccountState::SignedIn { session, .. } = self.machine.state()
            && let Some(by) = session.by
        {
            assert!(
                !self.invalidated_sign_ins.contains(&by),
                "INV-SIGN-OUT-INVALIDATES-INFLIGHT: invalidated sign-in {by:?} committed SignedIn"
            );
        }
        if self.keychain_op.is_none() {
            let held = self.keychain.read().unwrap_or(None);
            assert_eq!(
                view.kept == KeepState::Kept,
                held.is_some(),
                "kept state must match keychain whenever idle: view={view:?}, held={held:?}"
            );
            assert_eq!(
                self.machine.state().kept_token(),
                held.as_ref(),
                "kept token must match keychain whenever idle"
            );
        }
    }

    fn run_action(&mut self, action: Action) {
        match action {
            Action::State => self.apply_event(AccountEvent::State),
            Action::SignIn { stay, valid } => {
                let id = self.alloc_rid();
                self.issued_sign_ins.push(id);
                let credentials = if valid {
                    CredentialsCheck::Valid
                } else {
                    CredentialsCheck::Invalid
                };
                self.apply_event(AccountEvent::SignIn {
                    id,
                    credentials,
                    stay,
                });
            }
            Action::Cancel { offset } => {
                let sign_in = if self.issued_sign_ins.is_empty() || offset == 5 {
                    self.alloc_rid()
                } else {
                    let idx = self
                        .issued_sign_ins
                        .len()
                        .saturating_sub(1 + (offset % self.issued_sign_ins.len()));
                    self.issued_sign_ins[idx]
                };
                let op = self.alloc_op();
                self.pending_ops.insert(op);
                self.apply_event(AccountEvent::CancelSignIn { op, sign_in });
            }
            Action::SignOut => {
                let op = self.alloc_op();
                self.pending_ops.insert(op);
                self.apply_event(AccountEvent::SignOut { op });
            }
            Action::Resume => {
                let op = self.alloc_op();
                self.pending_ops.insert(op);
                self.apply_event(AccountEvent::Resume { op });
            }
            Action::TokenRefused { use_current } => {
                let tok = if use_current {
                    self.machine
                        .held_session()
                        .map(|s| s.token)
                        .or_else(|| self.machine.state().kept_token().cloned())
                        .unwrap_or_else(|| self.known_tokens[0].clone())
                } else {
                    self.known_tokens[0].clone()
                };
                let op = self.alloc_op();
                self.pending_ops.insert(op);
                self.apply_event(AccountEvent::TokenRefused { op, token: tok });
            }
            Action::Relaunch => {
                let op = self.alloc_op();
                self.pending_ops.insert(op);
                self.apply_event(AccountEvent::Relaunch { op });
            }
            Action::FinishDoor43Ok => {
                if let Some(op) = self.door43.take() {
                    let event = match op {
                        Door43InFlight::Mint(id) => {
                            let tok = self.alloc_token();
                            AccountEvent::Minted {
                                id,
                                session: Session {
                                    username: "translator".parse().unwrap(),
                                    token: tok,
                                },
                            }
                        }
                        Door43InFlight::Check(tok) => AccountEvent::ResumeAccepted {
                            token: tok.clone(),
                            session: Session {
                                username: "translator".parse().unwrap(),
                                token: tok,
                            },
                        },
                    };
                    self.apply_event(event);
                }
            }
            Action::FinishDoor43Fail => {
                if let Some(op) = self.door43.take() {
                    let event = match op {
                        Door43InFlight::Mint(id) => AccountEvent::MintFailed {
                            id,
                            refusal: SignInRefusal::AuthFailed,
                            status: Some(401),
                        },
                        Door43InFlight::Check(token) => AccountEvent::ResumeRefused { token },
                    };
                    self.apply_event(event);
                }
            }
            Action::FinishDoor43Unanswered => {
                if let Some(op) = self.door43.take() {
                    let event = match op {
                        Door43InFlight::Mint(id) => AccountEvent::MintFailed {
                            id,
                            refusal: SignInRefusal::ServerUnavailable,
                            status: Some(503),
                        },
                        Door43InFlight::Check(token) => AccountEvent::ResumeUnanswered { token },
                    };
                    self.apply_event(event);
                }
            }
            Action::StaleDoor43 => {
                let stale_id = rid(250);
                let stale_tok = token("never-active");
                self.apply_event(AccountEvent::Minted {
                    id: stale_id,
                    session: session("translator", "never-active"),
                });
                self.apply_event(AccountEvent::ResumeAccepted {
                    token: stale_tok.clone(),
                    session: session("translator", "never-active"),
                });
                self.apply_event(AccountEvent::ResumeRefused { token: stale_tok });
            }
            Action::FinishKeychain => {
                if let Some(op) = self.keychain_op.take() {
                    let event = match op {
                        KeychainInFlight::Keep(tok) => match self.keychain.keep(&tok) {
                            Ok(()) => AccountEvent::Kept,
                            Err(KeychainError::NoKeychain) => AccountEvent::NoKeychain,
                            Err(e) => AccountEvent::KeepFailed {
                                reason: e.to_string(),
                            },
                        },
                        KeychainInFlight::Forget => match self.keychain.forget() {
                            Ok(()) => AccountEvent::Forgot,
                            Err(KeychainError::NoKeychain) => AccountEvent::NoKeychain,
                            Err(e) => AccountEvent::ForgetFailed {
                                reason: e.to_string(),
                            },
                        },
                        KeychainInFlight::Read => AccountEvent::KeychainRead {
                            result: self.keychain.read(),
                        },
                    };
                    self.apply_event(event);
                }
            }
            Action::SetKeychainMode(mode) => {
                if self.keychain.mode() == MemKeychainMode::NoKeychain
                    || self.machine.view().keychain == KeychainState::Missing
                {
                    return;
                }
                if mode == MemKeychainMode::NoKeychain
                    && (self.keychain.holds() || self.keychain_op.is_some())
                {
                    return;
                }
                self.keychain.set_mode(mode);
            }
        }
    }

    fn drain_to_quiescence(&mut self) {
        for _ in 0..500 {
            if self.door43.is_some() {
                self.run_action(Action::FinishDoor43Ok);
            } else if self.keychain_op.is_some() {
                self.run_action(Action::FinishKeychain);
            } else {
                break;
            }
        }
        assert!(self.door43.is_none(), "Door43 op did not drain");
        assert!(self.keychain_op.is_none(), "Keychain op did not drain");
        assert!(
            self.machine.state().is_quiescent(),
            "machine did not reach quiescence: {:?}",
            self.machine.state()
        );
        assert!(self.machine.state().data().queue.is_empty());
        assert_eq!(self.replied_sign_ins.len(), self.issued_sign_ins.len());
        assert!(
            self.pending_ops.is_empty(),
            "unanswered ops: {:?}",
            self.pending_ops
        );
        self.assert_step_invariants();
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_event_order_matches_last_frame_and_keychain(
        seeded in any::<bool>(),
        start_mode in prop_oneof![
            Just(MemKeychainMode::Working),
            Just(MemKeychainMode::NoKeychain),
            Just(MemKeychainMode::FailingKeep),
        ],
        actions in prop::collection::vec(action_strategy(), 1..=60),
    ) {
        let seed_tok = (seeded && start_mode != MemKeychainMode::NoKeychain)
            .then(|| token("seeded-tok"));
        let mut h = Harness::new(seed_tok, start_mode);
        for action in actions {
            h.run_action(action);
        }
        h.drain_to_quiescence();
    }
}

/// Session B, signed in after A kept its token (A's keychain forget failed), and a forget of A's
/// token in flight that puts B back when it ends: one per kind that retains a session.
fn forgetting_that_keeps_b() -> Vec<AccountState> {
    let b = HeldSession {
        session: session("second", "tok-b"),
        by: Some(rid(2)),
    };
    let kept_a = || {
        data(
            Kept::Token {
                token: token("tok-a"),
                by: Some(rid(1)),
            },
            KeychainState::Works,
            None,
        )
    };
    vec![
        AccountState::Forgetting {
            kind: ForgetKind::TokenRefused {
                token: token("tok-a"),
                keep_session: Some(b.clone()),
            },
            waiters: vec![ForgetWaiter::Refused(OpId(1))],
            data: kept_a(),
        },
        AccountState::Forgetting {
            kind: ForgetKind::PostCommitCancel {
                by: rid(1),
                keep_session: Some(b),
            },
            waiters: vec![ForgetWaiter::Cancel(OpId(1))],
            data: kept_a(),
        },
    ]
}

#[test]
fn a_cancel_during_a_forget_ends_the_session_the_forget_would_restore() {
    for state in forgetting_that_keeps_b() {
        let (after, effects) = next(
            state.clone(),
            AccountEvent::CancelSignIn {
                op: OpId(2),
                sign_in: rid(2),
            },
        );
        assert_eq!(
            after.view().user,
            None,
            "cancelled B still shown: {state:?}"
        );
        assert!(after.held_session().is_none());
        assert!(
            after.data().early_cancels.is_empty(),
            "cancel of a committed sign-in left an early cancel: {state:?}"
        );
        let publish = effects
            .iter()
            .position(|e| matches!(e, AccountEffect::Publish(v) if v.user.is_none()));
        let reply = effects
            .iter()
            .position(|e| *e == AccountEffect::ReplyCancel { op: OpId(2) });
        assert!(
            matches!((publish, reply), (Some(p), Some(r)) if p < r),
            "signed-out frame must precede the cancel reply: {effects:?}"
        );

        let (done, _) = next(after, AccountEvent::Forgot);
        assert!(
            matches!(done, AccountState::SignedOut { .. }),
            "completing the forget restored the cancelled session: {done:?}"
        );
        assert_eq!(done.view().user, None);
    }
}

#[test]
fn a_cancel_of_another_sign_in_during_a_forget_keeps_the_session() {
    for state in forgetting_that_keeps_b() {
        let (after, _) = next(
            state.clone(),
            AccountEvent::CancelSignIn {
                op: OpId(2),
                sign_in: rid(9),
            },
        );
        assert_eq!(after.view().user.as_deref(), Some("second"));
        let (done, _) = next(after, AccountEvent::Forgot);
        assert!(
            matches!(&done, AccountState::SignedIn { session, .. } if session.by == Some(rid(2))),
            "unrelated cancel dropped the retained session: {done:?}"
        );
    }
}

#[test]
fn a_forget_that_keeps_the_session_never_shows_it_signed_out() {
    let (mut m, _) = AccountMachine::at_start(Ok(None), &server());
    // A keeps its token; B signs in without "stay" and the keychain will not forget A's.
    m.apply(AccountEvent::SignIn {
        id: rid(1),
        credentials: CredentialsCheck::Valid,
        stay: true,
    });
    m.apply(AccountEvent::Minted {
        id: rid(1),
        session: session("first", "tok-a"),
    });
    m.apply(AccountEvent::Kept);
    m.apply(AccountEvent::SignIn {
        id: rid(2),
        credentials: CredentialsCheck::Valid,
        stay: false,
    });
    m.apply(AccountEvent::Minted {
        id: rid(2),
        session: session("second", "tok-b"),
    });
    m.apply(AccountEvent::ForgetFailed {
        reason: "locked".to_owned(),
    });
    assert_eq!(m.view().user.as_deref(), Some("second"));
    assert_eq!(m.state().kept_token(), Some(&token("tok-a")));

    // A share that started as A is refused: A's token is forgotten while B stays signed in.
    let effects = m.apply(AccountEvent::TokenRefused {
        op: OpId(1),
        token: token("tok-a"),
    });
    assert!(matches!(m.state(), AccountState::Forgetting { .. }));
    assert_eq!(m.view().user.as_deref(), Some("second"));
    assert_eq!(
        m.held_session().map(|s| s.token),
        Some(token("tok-b")),
        "share, sync and open lost the session during the forget"
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, AccountEffect::Publish(v) if v.user.is_none())),
        "a signed-out frame went out for a session that is kept: {effects:?}"
    );
}
