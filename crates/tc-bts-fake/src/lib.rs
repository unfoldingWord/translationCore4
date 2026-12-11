//! A fake BT Servant (BTS) server for tests. It listens on `127.0.0.1` on a free port and
//! touches no network. It serves what the BTS worker serves, as read in its code
//! (`unfoldingWord/bt-servant-worker`, `develop`, 8c71679; issue #1115):
//!
//! - `POST /api/v1/chat/stream`: a bearer key other than the fake's is refused with `403`
//!   and `code: "invalid_api_key"`; a body BTS would refuse gets `400`. Otherwise the next
//!   [`Reply`] the test queued is sent, or [`Reply::answer`] when none is queued: a
//!   `text/event-stream` of `data: {json}` lines, each followed by a blank line.
//! - `GET /health`: `{ status, version }`, no key needed.
//!
//! The frames' shapes were checked against staging on 2026-12-11
//! (`docs/evidence/bt-servant-staging-2026-12-11.md`).
//!
//! The fake runs on the runtime that starts it, and its waits ([`Step::Wait`]) use tokio's
//! clock, so a test with paused time controls them. Every chat request is recorded
//! ([`FakeBts::heard`]).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// The key the fake accepts unless the test names another.
pub const FAKE_KEY: &str = "fake-bts-key-0123456789";

/// One step of a streamed answer.
#[derive(Clone, Debug)]
pub enum Step {
    /// One frame: `data: <json>` and a blank line.
    Frame(Value),
    /// A raw line as written, then a newline (a line that is not JSON, for instance).
    Line(String),
    /// Nothing is written for this long, by tokio's clock.
    Wait(Duration),
}

/// What the fake answers to one chat request.
#[derive(Clone, Debug)]
pub enum Reply {
    /// A `200` event stream of these steps; the stream closes after the last one.
    Stream(Vec<Step>),
    /// A refusal before any stream.
    Refuse {
        status: u16,
        body: Value,
        retry_after: Option<u64>,
    },
    /// No answer at all: the request is held open and nothing is sent.
    Silent,
}

impl Reply {
    /// An answer as BTS streams one: two statuses, a keepalive, the text in two progress
    /// pieces, and `complete` with the stored history entry.
    pub fn answer(text: &str) -> Self {
        let cut = text
            .char_indices()
            .nth(text.chars().count() / 2)
            .map_or(0, |(i, _)| i);
        Self::Stream(vec![
            Step::Frame(frame::status("status_processing")),
            Step::Frame(frame::keepalive()),
            Step::Frame(frame::status("status_preparing")),
            Step::Frame(frame::progress(&text[..cut])),
            Step::Frame(frame::progress(&text[cut..])),
            Step::Frame(frame::complete(text, true)),
        ])
    }

    /// A refusal with a JSON body and no `Retry-After`.
    pub fn refuse(status: u16, body: Value) -> Self {
        Self::Refuse {
            status,
            body,
            retry_after: None,
        }
    }
}

/// The frames BTS writes, by `type`.
pub mod frame {
    use serde_json::{Value, json};

    /// Staging sent `status_processing`, `status_executing_tools` and `status_preparing`;
    /// `status_queued` is from BTS's code.
    pub fn status(key: &str) -> Value {
        json!({ "type": "status", "key": key, "message": "Processing your request..." })
    }

    pub fn progress(text: &str) -> Value {
        json!({ "type": "progress", "text": text })
    }

    /// `complete`, with `history_entry` when `with_entry`, as BTS sends it when the
    /// request carried `history`.
    pub fn complete(answer: &str, with_entry: bool) -> Value {
        let mut response = json!({
            "responses": [answer],
            "response_language": "en",
            "input_language": "en",
            "voice_audio_url": null,
            "voice_audio_base64": null,
        });
        if with_entry {
            response["history_entry"] = json!({
                "user_message": "(the question)",
                "assistant_response": answer,
                "timestamp": 1_765_465_200_000_u64,
            });
            response["history_length"] = json!(1);
        }
        json!({ "type": "complete", "response": response })
    }

    pub fn error() -> Value {
        json!({ "type": "error", "error": "Processing failed" })
    }

    pub fn keepalive() -> Value {
        json!({ "type": "keepalive" })
    }

    pub fn tool_use() -> Value {
        json!({ "type": "tool_use", "tool": "execute_code", "input": { "code": "TOOL-INPUT" } })
    }

    pub fn tool_result() -> Value {
        json!({
            "type": "tool_result",
            "tool": "execute_code",
            "result": { "result": "TOOL-OUTPUT", "logs": [], "duration_ms": 12 },
        })
    }
}

/// One chat request the fake received.
#[derive(Clone, Debug)]
pub struct Heard {
    /// The `Authorization` header, whole.
    pub authorization: Option<String>,
    /// The body as sent.
    pub body: String,
    /// Every header value but `Authorization`, joined, for tests that look for a key.
    pub other_headers: String,
}

#[derive(Default)]
struct Inner {
    key: String,
    replies: VecDeque<Reply>,
    heard: Vec<Heard>,
}

#[derive(Clone)]
struct Shared(Arc<Mutex<Inner>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A running fake BTS. It stops when dropped.
pub struct FakeBts {
    url: String,
    shared: Shared,
    stop: Option<oneshot::Sender<()>>,
}

impl FakeBts {
    /// Starts a fake that accepts [`FAKE_KEY`], on the current tokio runtime.
    pub async fn start() -> std::io::Result<Self> {
        let shared = Shared(Arc::new(Mutex::new(Inner {
            key: FAKE_KEY.to_owned(),
            ..Inner::default()
        })));
        let app = Router::new()
            .route("/api/v1/chat/stream", post(chat))
            .route("/health", get(health))
            .with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await;
        });
        Ok(Self {
            url,
            shared,
            stop: Some(stop),
        })
    }

    /// The server's origin, `http://127.0.0.1:<port>`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Queues the answer to the next chat request.
    pub fn reply(&self, reply: Reply) {
        self.shared.lock().replies.push_back(reply);
    }

    /// Every chat request so far, in order.
    pub fn heard(&self) -> Vec<Heard> {
        self.shared.lock().heard.clone()
    }
}

impl Drop for FakeBts {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn health() -> Response {
    axum::Json(json!({ "status": "healthy", "version": "fake" })).into_response()
}

async fn chat(State(shared): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    let authorization = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let other_headers = headers
        .iter()
        .filter(|(name, _)| *name != header::AUTHORIZATION)
        .filter_map(|(_, v)| v.to_str().ok())
        .collect::<Vec<_>>()
        .join("\n");
    let reply = {
        let mut inner = shared.lock();
        inner.heard.push(Heard {
            authorization: authorization.clone(),
            body: String::from_utf8_lossy(&body).into_owned(),
            other_headers,
        });
        if authorization.as_deref() != Some(&format!("Bearer {}", inner.key)) {
            Reply::refuse(
                403,
                json!({ "error": "Invalid API key", "code": "invalid_api_key" }),
            )
        } else if let Err(problem) = check_body(&body) {
            Reply::refuse(400, json!({ "error": problem }))
        } else {
            inner
                .replies
                .pop_front()
                .unwrap_or_else(|| Reply::answer("An answer from the fake BT Servant."))
        }
    };
    match reply {
        Reply::Refuse {
            status,
            body,
            retry_after,
        } => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            let mut response = (status, axum::Json(body)).into_response();
            if let Some(seconds) = retry_after {
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, seconds.into());
            }
            response
        }
        Reply::Silent => std::future::pending().await,
        Reply::Stream(steps) => {
            let stream = futures_util::stream::unfold(steps.into_iter(), |mut steps| async move {
                loop {
                    match steps.next()? {
                        Step::Wait(time) => tokio::time::sleep(time).await,
                        Step::Frame(value) => {
                            let bytes = Bytes::from(format!("data: {value}\n\n"));
                            return Some((Ok::<_, std::convert::Infallible>(bytes), steps));
                        }
                        Step::Line(line) => {
                            return Some((Ok(Bytes::from(format!("{line}\n"))), steps));
                        }
                    }
                }
            });
            (
                [(header::CONTENT_TYPE, "text/event-stream")],
                Body::from_stream(stream),
            )
                .into_response()
        }
    }
}

/// What BTS refuses with `400` (`src/utils/history-validation.ts`,
/// `src/services/partner-keys/policy.ts`), as far as tC4 can get it wrong.
fn check_body(body: &[u8]) -> Result<(), String> {
    let body: Value = serde_json::from_slice(body).map_err(|e| format!("body: {e}"))?;
    let user = body["user_id"].as_str().ok_or("user_id is required")?;
    if user.is_empty()
        || user.chars().count() > 256
        || user.contains(['/', '?', '#', '%', '\\'])
        || user.trim() != user
    {
        return Err("user_id is not valid".into());
    }
    if body["message"].as_str().is_none_or(str::is_empty) {
        return Err("message is required".into());
    }
    if let Some(history) = body.get("history") {
        let entries = history.as_array().ok_or("history must be an array")?;
        if history.to_string().len() > 512 * 1024 {
            return Err("history is too large".into());
        }
        for entry in entries {
            for field in ["user_message", "assistant_response"] {
                let text = entry[field].as_str().unwrap_or_default();
                if text.is_empty() || text.encode_utf16().count() > 16_000 {
                    return Err(format!("history {field} is empty or too long"));
                }
            }
        }
    }
    Ok(())
}
