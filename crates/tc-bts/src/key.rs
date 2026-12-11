//! The partner key tC4 sends to BT Servant. It comes from the build and is never shown.

use std::fmt;

/// BT Servant's key for this build. Its text leaves this crate only as the bearer of a
/// request (INV-BTS-KEY-STAYS-IN-THE-CLIENT): it has no `Display`, and `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct BtsKey(String);

impl BtsKey {
    /// The key, or `None` for an empty or blank one (a build without the secret).
    pub fn new(key: &str) -> Option<Self> {
        let key = key.trim();
        (!key.is_empty()).then(|| Self(key.to_owned()))
    }

    pub(crate) fn bearer(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for BtsKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BtsKey(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bts, BtsClient, BtsError, BtsUserId, BusyCause, Failure};
    use std::time::Duration;
    use tc_door43::InternetSwitch;

    const KEY: &str = "bts-key-that-must-never-show-4f1c";

    #[test]
    fn inv_bts_key_stays_in_the_client_no_output_holds_it() {
        let key = BtsKey::new(KEY).expect("a key");
        let user = BtsUserId::from_installation_secret(&[7; 32]);
        let api = url::Url::parse("https://staging-api.btservant.ai").expect("a url");
        let client =
            BtsClient::new(api, key.clone(), user, InternetSwitch::new()).expect("a client");
        let errors = [
            BtsError::Offline,
            BtsError::NotSetUp,
            BtsError::KeyRefused,
            BtsError::Busy {
                retry_after: Some(Duration::from_secs(3)),
                cause: BusyCause::QueueDepth,
            },
            BtsError::Refused {
                status: 400,
                reason: "history is too large".into(),
            },
            BtsError::Server { status: 503 },
            BtsError::Failed,
            BtsError::Dropped,
            BtsError::TooLarge,
            BtsError::Malformed,
        ];
        let mut shown = vec![
            format!("{key:?}"),
            format!("{client:?}"),
            format!("{:?}", Bts::Ready(client.clone())),
        ];
        for error in errors {
            shown.push(format!("{error} {error:?}"));
            let failure = Failure {
                so_far: "text".into(),
                error,
            };
            shown.push(format!("{failure:?}"));
        }
        for text in shown {
            assert!(
                !text.contains(KEY) && !text.contains(&KEY[..12]),
                "INV-BTS-KEY-STAYS-IN-THE-CLIENT: the key shows in {text:?}"
            );
        }
    }
}
