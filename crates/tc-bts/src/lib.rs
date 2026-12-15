//! The BT Servant (BTS) client: a question about the verse or story frame in front of the
//! translator, sent with the conversation so far, and BT Servant's answer read as it streams
//! (J33; ruling `docs/rulings/2026-12-10-bt-servant.md`; issue #1115).
//!
//! Every request leaves through `tc_door43::Http`, so the internet switch and the system's
//! proxy apply as for every other client, and nothing is sent while the switch is off
//! (INV-BTS-NEEDS-INTERNET). The one request is `POST /api/v1/chat/stream` with the build's
//! key as its bearer; [`BtsClient::ask`] is its only entry point, and [`Ask`] its only input,
//! which holds no project text.
//!
//! The key comes from the build: `TC_BTS_KEY` (the production API) or, failing that,
//! `TC_BTS_KEY_STAGING` (the staging API), read when this crate is compiled. A build with
//! neither is [`Bts::NotSetUp`]: it runs, reports [`BtsError::NotSetUp`], and sends nothing.
//!
//! The API is as read in BT Servant's code (`unfoldingWord/bt-servant-worker`, `develop`,
//! 8c71679); `tc-bts-fake` serves the same for tests.

mod client;
mod error;
mod history;
mod ids;
mod key;
pub mod machine;
mod message;

pub use client::{Ask, AskStream, BtsClient, Failure};
pub use error::{BtsError, BusyCause};
pub use history::{History, MAX_PAIR_FIELD_UNITS, MAX_PAIRS, MAX_TOTAL_UNITS, Pair};
pub use ids::BtsUserId;
pub use key::BtsKey;
pub use machine::{AskState, StreamEvent};
pub use message::{MAX_QUESTION_CHARS, Place, Question, QuestionError};

use tc_door43::InternetSwitch;
use url::Url;

/// The production API, for a build with `TC_BTS_KEY`.
pub const PRODUCTION_API: &str = "https://api.btservant.ai";
/// The staging API, for a build with `TC_BTS_KEY_STAGING` (previews and development).
pub const STAGING_API: &str = "https://staging-api.btservant.ai";
/// Whether BT Servant is enabled for Open Bible Stories projects
/// (INV-BTS-STORIES-WAIT-FOR-THE-GATE, #1116, #651).
pub const STORIES_ENABLED: bool = false;

/// BT Servant in this build, decided once from it.
#[derive(Clone, Debug)]
pub enum Bts {
    NotSetUp,
    Ready(BtsClient),
}

impl Bts {
    /// BT Servant as this build was made: with the key it was compiled with, for the
    /// installation whose secret is `installation_secret`.
    pub fn from_build(installation_secret: &[u8; 32], internet: InternetSwitch) -> Self {
        let production = option_env!("TC_BTS_KEY").and_then(BtsKey::new);
        let staging = option_env!("TC_BTS_KEY_STAGING").and_then(BtsKey::new);
        let built = production
            .map(|key| (PRODUCTION_API, key))
            .or(staging.map(|key| (STAGING_API, key)));
        let Some((api, key)) = built else {
            return Self::NotSetUp;
        };
        Url::parse(api)
            .map_err(|_| BtsError::NotSetUp)
            .and_then(|api| {
                BtsClient::new(
                    api,
                    key,
                    BtsUserId::from_installation_secret(installation_secret),
                    internet,
                )
            })
            .map_or(Self::NotSetUp, Self::Ready)
    }

    /// Asks BT Servant, or [`BtsError::NotSetUp`] in a build without a key.
    pub async fn ask(&self, ask: Ask) -> Result<AskStream, BtsError> {
        match self {
            Self::NotSetUp => Err(BtsError::NotSetUp),
            Self::Ready(client) => client.ask(ask).await,
        }
    }
}
