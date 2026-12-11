//! One question's answer as a typed state machine: the frames BT Servant streams, read at
//! the boundary ([`parse_line`]), and one pure transition function ([`step`]). The executor
//! that reads the stream is [`crate::AskStream`].

use std::time::Duration;

use serde::Deserialize;

use crate::BtsError;

/// No frame for this long while not queued ends the answer as dropped. BT Servant sends a
/// `keepalive` every 30 seconds, so this is two missed.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(75);
/// A queued question is waited for this long in all, from the send: BT Servant stops its
/// model at 270 seconds.
pub const QUEUED_LIMIT: Duration = Duration::from_secs(300);
/// No answer this long after the send is dropped.
pub const RESPONSE_LIMIT: Duration = Duration::from_secs(30);
/// The largest answer kept, in bytes.
pub const MAX_ANSWER_BYTES: usize = 256 * 1024;

/// The `status` key BT Servant sends while an earlier question of this installation runs.
const QUEUED_KEY: &str = "status_queued";

/// One frame of the answer stream, as far as tC4 reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Status {
        key: String,
    },
    Progress {
        text: String,
    },
    /// The end. `answer` is `response.history_entry.assistant_response` when present.
    Complete {
        answer: Option<String>,
    },
    Error,
    Keepalive,
    /// `tool_use`, `tool_result` and any other type: nothing of it is kept
    /// (INV-BTS-TOOL-DATA-IS-DROPPED).
    Ignored,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Wire {
    Status {
        key: String,
    },
    Progress {
        text: String,
    },
    Complete {
        response: WireResponse,
    },
    Error,
    Keepalive,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct WireResponse {
    #[serde(default)]
    history_entry: Option<WireEntry>,
}

#[derive(Deserialize)]
struct WireEntry {
    assistant_response: String,
}

/// One line of the event stream: `Ok(None)` for a blank line or any line that is not
/// `data:`, the frame for a `data:` line, [`BtsError::Malformed`] for one that is not a
/// frame.
pub fn parse_line(line: &str) -> Result<Option<Frame>, BtsError> {
    let Some(data) = line.strip_prefix("data:") else {
        return Ok(None);
    };
    let wire: Wire = serde_json::from_str(data.trim()).map_err(|_| BtsError::Malformed)?;
    Ok(Some(match wire {
        Wire::Status { key } => Frame::Status { key },
        Wire::Progress { text } => Frame::Progress { text },
        Wire::Complete { response } => Frame::Complete {
            answer: response.history_entry.map(|e| e.assistant_response),
        },
        Wire::Error => Frame::Error,
        Wire::Keepalive => Frame::Keepalive,
        Wire::Other => Frame::Ignored,
    }))
}

/// What a caller sees as the answer arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    /// BT Servant is still answering an earlier question of this installation.
    Queued,
    /// A `status` frame's key.
    Working { status: String },
    /// A piece to add to the end of the answer.
    Piece(String),
    /// The whole answer (INV-BTS-ANSWER-IS-WHOLE-OR-MARKED).
    Complete(String),
}

/// Where one question's answer is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskState {
    /// Sent; no text yet.
    Waiting,
    /// Behind an earlier question of this installation.
    Queued,
    Streaming {
        so_far: String,
    },
    Done(String),
    /// The person stopped it.
    Stopped {
        so_far: String,
    },
    Failed {
        so_far: String,
        error: BtsError,
    },
}

/// What happens to an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskEvent {
    Frame(Frame),
    /// The stream ended.
    Closed,
    /// The state's time limit ([`limit`]) passed.
    TimeUp,
    /// The person stopped it.
    Stop,
    /// Reading broke off (the internet switch, a line too long, the connection).
    Broke(BtsError),
}

/// How long the executor waits for the next line in `state`; `None` once it has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Measured from the send.
    SinceSend(Duration),
    /// Measured from the last line that arrived.
    SinceLastLine(Duration),
}

pub fn limit(state: &AskState) -> Option<Limit> {
    match state {
        AskState::Queued => Some(Limit::SinceSend(QUEUED_LIMIT)),
        AskState::Waiting | AskState::Streaming { .. } => Some(Limit::SinceLastLine(SILENCE_LIMIT)),
        AskState::Done(_) | AskState::Stopped { .. } | AskState::Failed { .. } => None,
    }
}

impl AskState {
    pub fn so_far(&self) -> &str {
        match self {
            Self::Waiting | Self::Queued => "",
            Self::Streaming { so_far } | Self::Stopped { so_far } | Self::Failed { so_far, .. } => {
                so_far
            }
            Self::Done(answer) => answer,
        }
    }

    pub fn has_ended(&self) -> bool {
        limit(self).is_none()
    }
}

/// The one transition: the next state, and what the caller is told, if anything. An ended
/// state takes no event.
pub fn step(state: AskState, event: AskEvent) -> (AskState, Option<StreamEvent>) {
    if state.has_ended() {
        return (state, None);
    }
    let so_far = state.so_far().to_owned();
    let fail = |so_far, error| (AskState::Failed { so_far, error }, None);
    match event {
        AskEvent::Stop => (AskState::Stopped { so_far }, None),
        AskEvent::TimeUp | AskEvent::Closed => fail(so_far, BtsError::Dropped),
        AskEvent::Broke(error) => fail(so_far, error),
        AskEvent::Frame(frame) => match frame {
            Frame::Status { key } if key == QUEUED_KEY => match state {
                AskState::Streaming { .. } => (state, None),
                _ => (AskState::Queued, Some(StreamEvent::Queued)),
            },
            Frame::Status { key } => {
                let next = match state {
                    AskState::Queued => AskState::Waiting,
                    other => other,
                };
                (next, Some(StreamEvent::Working { status: key }))
            }
            Frame::Progress { text } => {
                let so_far = so_far + &text;
                if so_far.len() > MAX_ANSWER_BYTES {
                    return fail(so_far, BtsError::TooLarge);
                }
                (
                    AskState::Streaming { so_far },
                    Some(StreamEvent::Piece(text)),
                )
            }
            Frame::Complete { answer } => {
                let answer = answer.unwrap_or_else(|| so_far.clone());
                if answer.len() > MAX_ANSWER_BYTES {
                    return fail(so_far, BtsError::TooLarge);
                }
                (
                    AskState::Done(answer.clone()),
                    Some(StreamEvent::Complete(answer)),
                )
            }
            Frame::Error => fail(so_far, BtsError::Failed),
            Frame::Keepalive | Frame::Ignored => (state, None),
        },
    }
}
