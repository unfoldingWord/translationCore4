//! The id BT Servant knows this installation by.

use sha2::{Digest, Sha256};

/// One id for each installation, derived from its secret (`installation.json`,
/// `docs/STORAGE.md` §3.7) and from nothing that names a person
/// (INV-BTS-USER-ID-IS-NOT-A-NAME). It is 32 hex digits, so it meets BT Servant's rules for
/// `user_id` (at most 256 characters, none of `/ ? # % \`, no spaces).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtsUserId(String);

impl BtsUserId {
    /// SHA-256 of `"tc4-bts-user-id\0" ‖ secret`, its first 16 bytes in hex. The hash is
    /// one-way, so the id gives nothing of the secret away.
    pub fn from_installation_secret(secret: &[u8; 32]) -> Self {
        let digest = Sha256::new()
            .chain_update(b"tc4-bts-user-id\0")
            .chain_update(secret)
            .finalize();
        Self(digest[..16].iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_bts_user_id_is_not_a_name_same_secret_same_id_other_secret_other_id() {
        let a = BtsUserId::from_installation_secret(&[1; 32]);
        assert_eq!(
            a,
            BtsUserId::from_installation_secret(&[1; 32]),
            "INV-BTS-USER-ID-IS-NOT-A-NAME: one secret gives one id"
        );
        assert_ne!(
            a,
            BtsUserId::from_installation_secret(&[2; 32]),
            "INV-BTS-USER-ID-IS-NOT-A-NAME: another secret gives another id"
        );
        assert_eq!(a.as_str().len(), 32);
        assert!(
            a.as_str()
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "INV-BTS-USER-ID-IS-NOT-A-NAME: the id is hex, {a:?}"
        );
    }
}
