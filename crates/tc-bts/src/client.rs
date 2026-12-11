//! The client: one request for each question, and the executor that reads its answer.

use std::fmt;

use serde::Serialize;
use tc_door43::{Http, HttpSpec, InternetSwitch, Lines, RedirectRule, is_loopback_host};
use tokio::time::Instant;
use url::Url;

use crate::machine::{
    AskEvent, AskState, Limit, RESPONSE_LIMIT, StreamEvent, limit, parse_line, step,
};
use crate::message::message;
use crate::{BtsError, BtsKey, BtsUserId, History, Place, Question};

const USER_AGENT: &str = concat!("tc-bts/", env!("CARGO_PKG_VERSION"));
/// The longest line read: a `complete` frame holds the answer twice (`responses` and
/// `history_entry`), and an answer is at most [`crate::machine::MAX_ANSWER_BYTES`].
const MAX_LINE_BYTES: usize = 1024 * 1024;
/// The most of a refusal's body read.
const MAX_REFUSAL_BYTES: u64 = 64 * 1024;
const CHAT_PATH: &str = "api/v1/chat/stream";

/// The only input of a request: it has no field that can hold project text, and its
/// history is never left out (INV-BTS-SENDS-NO-PROJECT-TEXT, INV-BTS-HISTORY-ALWAYS-SENT).
#[derive(Clone, Debug)]
pub struct Ask {
    pub place: Place,
    pub question: Question,
    pub history: History,
}

/// The request body: exactly these six fields. BT Servant uses its stored thread for a
/// request without `history`, which would mix conversations; `suppress_memory` keeps its
/// memory out; `suppress_welcome` stops a welcome to a first-time user. tC4 sends no
/// `client_id`, `org` or `response_language_hint`.
#[derive(Serialize)]
struct Body<'a> {
    user_id: &'a str,
    message: String,
    message_type: &'static str,
    history: &'a History,
    suppress_memory: bool,
    suppress_welcome: bool,
}

fn body<'a>(user: &'a BtsUserId, ask: &'a Ask) -> Body<'a> {
    Body {
        user_id: user.as_str(),
        message: message(&ask.place, &ask.question),
        message_type: "text",
        history: &ask.history,
        suppress_memory: true,
        suppress_welcome: true,
    }
}

/// A client for one BT Servant API, behind the internet switch.
#[derive(Clone, Debug)]
pub struct BtsClient {
    http: Http,
    chat: Url,
    key: BtsKey,
    user: BtsUserId,
}

impl BtsClient {
    /// A client for the API at `api` (`https`; plain `http` only on this computer, for
    /// tests). Nothing is sent here.
    pub fn new(
        api: Url,
        key: BtsKey,
        user: BtsUserId,
        internet: InternetSwitch,
    ) -> Result<Self, BtsError> {
        let loopback = is_loopback_host(&api);
        let usable = api.scheme() == "https" || (api.scheme() == "http" && loopback);
        if !usable || api.host().is_none() || !api.username().is_empty() {
            return Err(BtsError::NotSetUp);
        }
        let chat = api.join(CHAT_PATH).map_err(|_| BtsError::NotSetUp)?;
        let spec = HttpSpec {
            user_agent: USER_AGENT,
            connect_timeout: RESPONSE_LIMIT,
            // The ask's own limits govern the waits ([`crate::machine::limit`]); this only
            // ends a read nothing else would.
            read_timeout: crate::machine::QUEUED_LIMIT,
            redirects: RedirectRule {
                origins: Vec::new(),
                https_hosts: Vec::new(),
                max: 0,
            },
            origins: vec![api.clone()],
            loopback,
        };
        let finder = if loopback {
            None
        } else {
            tc_door43::system_proxy_finder()
        };
        let http = Http::with_finder(spec, internet, finder).map_err(|_| BtsError::NotSetUp)?;
        Ok(Self {
            http,
            chat,
            key,
            user,
        })
    }

    /// One entry point: sends `ask` and returns its answer as a stream. Refused with
    /// [`BtsError::Offline`] while the internet switch is off, before anything is sent.
    pub async fn ask(&self, ask: Ask) -> Result<AskStream, BtsError> {
        let sent = Instant::now();
        let response = tokio::time::timeout(
            RESPONSE_LIMIT,
            self.http.post_json(
                self.chat.clone(),
                self.key.bearer(),
                "text/event-stream",
                &body(&self.user, &ask),
            ),
        )
        .await
        .map_err(|_| BtsError::Dropped)??;
        let status = response.status();
        if status != 200 {
            let retry_after = response.header("retry-after").map(str::to_owned);
            let bytes = response.body(MAX_REFUSAL_BYTES).await.unwrap_or_default();
            return Err(crate::error::refusal(
                status,
                retry_after.as_deref(),
                &bytes,
            ));
        }
        Ok(AskStream {
            lines: response.lines(MAX_LINE_BYTES),
            state: AskState::Waiting,
            sent,
            last_line: Instant::now(),
        })
    }
}

/// How an answer that did not complete ended: the text that arrived, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub so_far: String,
    pub error: BtsError,
}

/// One answer as it arrives. Dropping it closes the connection; BT Servant still finishes
/// the turn on its side, so the next question may be queued.
pub struct AskStream {
    lines: Lines,
    state: AskState,
    sent: Instant,
    last_line: Instant,
}

impl fmt::Debug for AskStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AskStream")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl AskStream {
    /// What happened next: an event, the failure that ended the answer, or `None` once it
    /// has ended. Only [`StreamEvent::Complete`] is a whole answer.
    pub async fn next(&mut self) -> Option<Result<StreamEvent, Failure>> {
        loop {
            let deadline = match limit(&self.state)? {
                Limit::SinceSend(time) => self.sent + time,
                Limit::SinceLastLine(time) => self.last_line + time,
            };
            let event = match tokio::time::timeout_at(deadline, self.lines.next_line()).await {
                Err(_) => AskEvent::TimeUp,
                Ok(Err(error)) => AskEvent::Broke(error.into()),
                Ok(Ok(None)) => AskEvent::Closed,
                Ok(Ok(Some(line))) => {
                    self.last_line = Instant::now();
                    match parse_line(&line) {
                        Ok(Some(frame)) => AskEvent::Frame(frame),
                        Ok(None) => continue,
                        Err(error) => AskEvent::Broke(error),
                    }
                }
            };
            let (state, told) = step(std::mem::replace(&mut self.state, AskState::Waiting), event);
            self.state = state;
            if let Some(told) = told {
                return Some(Ok(told));
            }
            if let AskState::Failed { so_far, error } = &self.state {
                return Some(Err(Failure {
                    so_far: so_far.clone(),
                    error: error.clone(),
                }));
            }
        }
    }

    /// The person stops the answer: the connection closes, and the text so far is returned.
    pub fn stop(self) -> AskState {
        step(self.state, AskEvent::Stop).0
    }
}
