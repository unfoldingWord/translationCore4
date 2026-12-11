//! The app update's wire types (J31): the release version's grammar and order, and the
//! refusals' words.
#![cfg(not(target_arch = "wasm32"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is a failed test"
)]

mod common;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use proptest::prelude::*;
use tc_api::app_update::{ReleaseVersion, Sha256Hex};
use tc_api::refusal::{AppUpdateRefusal, Message};

fn v(text: &str) -> ReleaseVersion {
    ReleaseVersion::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn hash_of(version: &ReleaseVersion) -> u64 {
    let mut hasher = DefaultHasher::new();
    version.hash(&mut hasher);
    hasher.finish()
}

/// INV-APP-UPDATE-VERSION-ORDER: SemVer 2.0.0 §11, including the orders RELEASE.md's tags meet.
#[test]
fn release_version_orders_by_semver_precedence() {
    let ascending = [
        // SemVer §11's own example.
        &[
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ][..],
        // Numeric identifiers compare as numbers; a numeric one sorts below text.
        &[
            "4.1.0-rc.1",
            "4.1.0-rc.2",
            "4.1.0-rc.10",
            "4.1.0-rc.x",
            "4.1.0",
        ][..],
        &["4.1.0-1", "4.1.0-rc"][..],
        // The release tags' previewN compares by N (docs/RELEASE.md), not as text.
        &[
            "4.1.0-preview",
            "4.1.0-preview2",
            "4.1.0-preview9",
            "4.1.0-preview10",
            "4.1.0-preview11",
            "4.1.0",
        ][..],
        // Letters still compare first, as ASCII; digits compare as a number wherever they
        // stand, so the order stays total ("a1x" < "a2" < "a10", and "a1x" < "a10").
        &["4.1.0-alpha10", "4.1.0-beta2"][..],
        &["4.1.0-a1x", "4.1.0-a2", "4.1.0-a10", "4.1.0-a10x"][..],
        &["4.1.0-preview1", "4.1.0-preview01", "4.1.0-preview2"][..],
        &["4.0.9", "4.1.0", "4.1.1", "4.10.0", "5.0.0", "10.0.0"][..],
    ];
    for list in ascending {
        for pair in list.windows(2) {
            let (low, high) = (v(pair[0]), v(pair[1]));
            assert!(low < high, "{low} < {high}");
            assert!(high > low, "{high} > {low}");
            assert_ne!(low, high);
        }
    }
    // Build metadata is kept in the text and ignored by precedence, Eq and Hash.
    let (plain, built) = (v("4.2.0"), v("4.2.0+build.7"));
    assert_eq!(plain, built);
    assert_eq!(plain.cmp(&built), std::cmp::Ordering::Equal);
    assert_eq!(hash_of(&plain), hash_of(&built));
    assert_eq!(built.as_str(), "4.2.0+build.7");
    assert_eq!(built.tag(), "v4.2.0+build.7");
    assert!(v("4.1.0-preview2").is_prerelease());
    assert!(!v("4.1.0+b").is_prerelease());
}

/// INV-APP-UPDATE-VERSION-ORDER: the tags the release's own tag check accepts are versions, and
/// the updater orders them as they are cut, so a preview10 build is offered the release and
/// never preview9 (#1136, #1165).
#[test]
fn the_release_tags_are_in_the_order_they_are_cut() {
    let versions: Vec<ReleaseVersion> = common::RELEASE_TAGS_OF_4_2_0
        .iter()
        .map(|tag| ReleaseVersion::from_tag(tag).unwrap_or_else(|| panic!("{tag} is a version")))
        .collect();
    for pair in versions.windows(2) {
        assert!(
            pair[0] < pair[1],
            "INV-APP-UPDATE-VERSION-ORDER: {} is cut before {}, so it must sort below it",
            pair[0],
            pair[1]
        );
    }
}

/// INV-APP-UPDATE-TAGS: a release's version is "v" + strict SemVer, and nothing else is one.
#[test]
fn only_v_and_strict_semver_tags_are_versions() {
    for tag in [
        "v4.2.0",
        "v4.1.0-preview2",
        "v4.0.0-rc.2",
        "v4.2.0+build.7",
        "v0.0.0",
        "v1.0.0-x-y.z--",
        "v18446744073709551615.0.0",
    ] {
        let version = ReleaseVersion::from_tag(tag).unwrap_or_else(|| panic!("{tag}"));
        assert_eq!(version.tag(), tag);
    }
    for tag in [
        "4.2.0",
        "V4.2.0",
        "vv4.2.0",
        "v4.2",
        "v4",
        "v4.2.0.1",
        "release-2026",
        "v04.2.0",
        "v4.02.0",
        "v4.2.00",
        "v4.2.0-",
        "v4.2.0-01",
        "v4.2.0-rc..1",
        "v4.2.0+",
        "v4.2.0+a..b",
        "v4.2.0+a+b",
        "v4.2.0 ",
        "v4.2.0/evil",
        "v4.2.0-ü",
        "v18446744073709551616.0.0",
        "v",
        "",
    ] {
        assert_eq!(
            ReleaseVersion::from_tag(tag),
            None,
            "{tag:?} is not a version"
        );
    }
    let long = format!("v1.0.0-{}", "a".repeat(ReleaseVersion::MAX_BYTES));
    assert_eq!(ReleaseVersion::from_tag(&long), None);
    // The wire refuses what `parse` refuses.
    assert!(serde_json::from_str::<ReleaseVersion>("\"v4.2.0\"").is_err());
    assert_eq!(
        serde_json::from_str::<ReleaseVersion>("\"4.2.0-rc.1\"").unwrap(),
        v("4.2.0-rc.1")
    );
}

#[test]
fn a_digest_is_64_lowercase_hex_digits() {
    let digest = [0xab_u8; 32];
    assert_eq!(Sha256Hex::of_bytes(&digest).as_str(), "ab".repeat(32));
    assert!(Sha256Hex::parse(&"ab".repeat(32)).is_ok());
    for bad in [
        "AB".repeat(32),
        "ab".repeat(31),
        "ab".repeat(33),
        "g".repeat(64),
    ] {
        assert!(Sha256Hex::parse(&bad).is_err(), "{bad}");
    }
}

/// A disk refusal keeps its reason for the operation report; the sentence never shows it,
/// because an I/O reason can name a file on this computer.
#[test]
fn a_disk_refusal_never_shows_its_reason() {
    let refusal = AppUpdateRefusal::Disk {
        reason: "/home/ana/.local/share/translationCore4/updates: os error 28".into(),
    };
    assert_eq!(refusal.vars(), Vec::new());
    assert_eq!(refusal.detail(), None);
    assert_eq!(refusal.code(), None);
    let version = AppUpdateRefusal::NoInstaller {
        version: v("4.2.0+b"),
    };
    assert_eq!(version.vars(), vec![("version", "4.2.0+b".to_owned())]);
}

/// INV-APP-UPDATE-VERSION-ORDER over every pre-release identifier of up to three characters
/// from letters, digits (a zero among them) and '-': sorted, every earlier one is at most every
/// later one, so the order is total and transitive, which a random triple seldom tests.
#[test]
fn every_short_pre_release_identifier_is_in_one_order() {
    const CHARS: [char; 7] = ['a', 'b', 'x', '0', '1', '2', '-'];
    let mut ids: Vec<String> = Vec::new();
    for len in 1..=3u32 {
        for n in 0..CHARS.len().pow(len) {
            let mut rest = n;
            let id: String = (0..len)
                .map(|_| {
                    let c = CHARS[rest % CHARS.len()];
                    rest /= CHARS.len();
                    c
                })
                .collect();
            ids.push(id);
        }
    }
    let mut versions: Vec<ReleaseVersion> = ids
        .iter()
        .filter_map(|id| ReleaseVersion::parse(&format!("1.0.0-{id}")).ok())
        .collect();
    assert!(
        versions.len() > 300,
        "{} identifiers parsed",
        versions.len()
    );
    versions.sort();
    for (i, low) in versions.iter().enumerate() {
        for high in &versions[i + 1..] {
            assert!(low <= high, "{low} sorts before {high} but is above it");
            assert_eq!(low == high, low.as_str() == high.as_str());
        }
    }
}

proptest! {
    /// INV-APP-UPDATE-VERSION-ORDER: the text reads back as the same version, and the order is
    /// total and agrees with Eq and Hash.
    #[test]
    fn release_version_round_trips(a in any::<ReleaseVersion>(), b in any::<ReleaseVersion>(), c in any::<ReleaseVersion>()) {
        let back = ReleaseVersion::parse(a.as_str()).unwrap();
        prop_assert_eq!(back.as_str(), a.as_str());
        prop_assert_eq!(&back, &a);
        let json = serde_json::to_string(&a).unwrap();
        let read: ReleaseVersion = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(read.as_str(), a.as_str());
        prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
        prop_assert_eq!(a == b, a.cmp(&b) == std::cmp::Ordering::Equal);
        if a == b {
            prop_assert_eq!(hash_of(&a), hash_of(&b));
        }
        if a <= b && b <= c {
            prop_assert!(a <= c);
        }
        let tagged = ReleaseVersion::from_tag(&a.tag()).unwrap();
        prop_assert_eq!(tagged.as_str(), a.as_str());
    }
}
