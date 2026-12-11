//! Why a question got no whole answer, read from BT Servant's refusals at the boundary.

use std::time::Duration;

use serde::Deserialize;
use tc_door43::HttpError;

/// Why a question got no whole answer. None of them holds the key
/// (INV-BTS-KEY-STAYS-IN-THE-CLIENT).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BtsError {
    #[error("the internet is off")]
    Offline,
    /// The build has no key: BT Servant is not available in it.
    #[error("BT Servant is not set up in this build")]
    NotSetUp,
    /// `403 invalid_api_key`: the key is unknown, revoked, or rotated away.
    #[error("BT Servant does not accept this version's key")]
    KeyRefused,
    /// `429`.
    #[error("BT Servant is busy")]
    Busy {
        retry_after: Option<Duration>,
        cause: BusyCause,
    },
    /// Any other `4xx`: a request tC4 should not have built.
    #[error("BT Servant refused the request ({status}): {reason}")]
    Refused { status: u16, reason: String },
    /// A `5xx`.
    #[error("BT Servant failed ({status})")]
    Server { status: u16 },
    /// An `error` frame. BT Servant gives no cause.
    #[error("BT Servant could not answer")]
    Failed,
    /// No answer in time, silence in the middle, or the connection ended before `complete`.
    #[error("the answer stopped arriving")]
    Dropped,
    #[error("the answer is too large")]
    TooLarge,
    /// Something BT Servant sent that cannot be read.
    #[error("BT Servant sent an answer this version cannot read")]
    Malformed,
}

/// Which of BT Servant's limits a `429` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyCause {
    RateLimit,
    QueueDepth,
    QueueBytes,
    /// A `429` with a code this version does not know.
    Other,
}

impl From<HttpError> for BtsError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Offline => Self::Offline,
            HttpError::TooLarge { .. } => Self::TooLarge,
            HttpError::Timeout
            | HttpError::Connect
            | HttpError::Interrupted
            | HttpError::Redirect
            | HttpError::Other(_) => Self::Dropped,
        }
    }
}

#[derive(Deserialize)]
struct RefusalBody {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// The longest refusal reason kept, in characters.
const MAX_REASON: usize = 300;

/// A refusal before the stream: a status other than `200`, its `Retry-After`, its body.
pub(crate) fn refusal(status: u16, retry_after: Option<&str>, body: &[u8]) -> BtsError {
    let body: Option<RefusalBody> = serde_json::from_slice(body).ok();
    let code = body.as_ref().and_then(|b| b.code.as_deref());
    match status {
        403 if code == Some("invalid_api_key") => BtsError::KeyRefused,
        429 => BtsError::Busy {
            retry_after: retry_after
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(Duration::from_secs),
            cause: match code {
                Some("RATE_LIMIT_EXCEEDED") => BusyCause::RateLimit,
                Some("QUEUE_DEPTH_EXCEEDED") => BusyCause::QueueDepth,
                Some("QUEUE_BYTES_EXCEEDED") => BusyCause::QueueBytes,
                _ => BusyCause::Other,
            },
        },
        500..=599 => BtsError::Server { status },
        _ => BtsError::Refused {
            status,
            reason: body
                .and_then(|b| b.error)
                .unwrap_or_default()
                .chars()
                .take(MAX_REASON)
                .collect(),
        },
    }
}
