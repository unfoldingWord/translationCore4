//! The version rule (J31): which release, if any, is offered to the running build. Pure.

use tc_api::app_update::ReleaseVersion;
use tc_door43::github::GithubRelease;

/// The channel of the running build: a build with a pre-release part also sees previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    Stable,
    Preview,
}

impl Channel {
    pub(crate) fn of(running: &ReleaseVersion) -> Self {
        if running.is_prerelease() {
            Self::Preview
        } else {
            Self::Stable
        }
    }
}

/// What a release is to the version rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Stable,
    Preview,
    /// A release without a pre-release part that GitHub marks a pre-release: RELEASE.md's
    /// rollback marks a bad stable release so. Never offered.
    Withdrawn,
    /// Never offered.
    Draft,
    /// The tag is not "v" + strict SemVer. Never offered.
    Unparsed,
}

/// The release's class, and its version when the tag is one.
pub(crate) fn classify(release: &GithubRelease) -> (Class, Option<ReleaseVersion>) {
    let version = ReleaseVersion::from_tag(&release.tag);
    let class = match &version {
        _ if release.draft => Class::Draft,
        None => Class::Unparsed,
        Some(v) if v.is_prerelease() => Class::Preview,
        Some(_) if release.prerelease => Class::Withdrawn,
        Some(_) => Class::Stable,
    };
    (class, version)
}

/// The highest release the running build's channel may take that is strictly newer than
/// `running`; among releases of equal precedence, the first in GitHub's order.
pub(crate) fn offer<'a>(
    running: &ReleaseVersion,
    releases: &'a [GithubRelease],
) -> Option<(ReleaseVersion, &'a GithubRelease)> {
    let channel = Channel::of(running);
    let mut best: Option<(ReleaseVersion, &GithubRelease)> = None;
    for release in releases {
        let version = match classify(release) {
            (Class::Stable, Some(version)) => version,
            (Class::Preview, Some(version)) if channel == Channel::Preview => version,
            _ => continue,
        };
        if version <= *running {
            continue;
        }
        if best.as_ref().is_none_or(|(held, _)| version > *held) {
            best = Some((version, release));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool, draft: bool) -> GithubRelease {
        GithubRelease {
            tag: tag.to_owned(),
            draft,
            prerelease,
            assets: Vec::new(),
        }
    }

    fn stable(tag: &str) -> GithubRelease {
        release(tag, false, false)
    }

    fn pre(tag: &str) -> GithubRelease {
        release(tag, true, false)
    }

    /// The offered version's text, and the offered release's tag.
    fn offered(running: &str, releases: &[GithubRelease]) -> Option<(String, String)> {
        let running = ReleaseVersion::parse(running).unwrap();
        offer(&running, releases).map(|(v, r)| (v.as_str().to_owned(), r.tag.clone()))
    }

    fn version(text: &str) -> Option<(String, String)> {
        Some((text.to_owned(), format!("v{text}")))
    }

    /// A row of the table: the running version, the releases in GitHub's order, the offer.
    type Row = (&'static str, Vec<GithubRelease>, Option<(String, String)>);

    /// INV-APP-UPDATE-OFFER-RULE: every row of the version rule's table (spec §5.3).
    #[test]
    fn app_update_offer_follows_the_version_rule() {
        let rows: Vec<Row> = vec![
            ("4.1.0", vec![stable("v4.1.0")], None),
            (
                "4.1.0",
                vec![stable("v4.1.1"), stable("v4.2.0")],
                version("4.2.0"),
            ),
            ("4.1.0", vec![stable("v4.0.9")], None),
            ("4.1.0", vec![pre("v4.2.0-preview1")], None),
            ("4.1.0", vec![stable("v4.2.0-preview1")], None),
            ("4.1.0", vec![pre("v4.2.0")], None),
            ("4.1.0", vec![release("v4.2.0", false, true)], None),
            (
                "4.1.0",
                [
                    "v4.2",
                    "4.2.0",
                    "release-2026",
                    "v04.2.0",
                    "v4.2.0.1",
                    "V4.2.0",
                    "v4.2.0-",
                    "v4.2.0-01",
                ]
                .into_iter()
                .map(stable)
                .collect(),
                None,
            ),
            ("4.1.0", Vec::new(), None),
            (
                "4.1.0",
                vec![stable("v4.2.0+build.7")],
                version("4.2.0+build.7"),
            ),
            (
                "4.1.0",
                vec![stable("v4.2.0"), stable("v4.2.0+build.7")],
                version("4.2.0"),
            ),
            (
                "4.1.0",
                vec![stable("v4.2.0+build.7"), stable("v4.2.0")],
                version("4.2.0+build.7"),
            ),
            ("4.1.0", vec![pre("v4.1.0-preview2")], None),
            ("4.1.0", vec![stable("v5.0.0")], version("5.0.0")),
            (
                "4.1.0",
                vec![pre("v4.2.0"), stable("v4.2.1")],
                version("4.2.1"),
            ),
            ("4.1.0-preview2", vec![stable("v4.1.0")], version("4.1.0")),
            (
                "4.1.0-preview2",
                vec![pre("v4.1.0-preview3")],
                version("4.1.0-preview3"),
            ),
            (
                "4.1.0-preview2",
                vec![pre("v4.1.0-preview3"), stable("v4.1.0")],
                version("4.1.0"),
            ),
            (
                "4.1.0-preview2",
                vec![pre("v4.2.0-preview1"), stable("v4.1.0")],
                version("4.2.0-preview1"),
            ),
            ("4.1.0-preview2", vec![pre("v4.1.0-preview2")], None),
            ("4.1.0-preview2", vec![pre("v4.1.0-preview")], None),
            (
                "4.1.0-preview",
                vec![pre("v4.1.0-preview2")],
                version("4.1.0-preview2"),
            ),
            (
                "4.1.0-preview2",
                vec![stable("v4.2.0-preview1")],
                version("4.2.0-preview1"),
            ),
            ("4.1.0-preview2", vec![pre("v4.2.0")], None),
            (
                "4.1.0-preview2",
                vec![pre("v4.1.0-preview10")],
                version("4.1.0-preview10"),
            ),
            ("4.1.0-preview10", vec![pre("v4.1.0-preview9")], None),
            (
                "4.1.0-preview9",
                vec![pre("v4.1.0-preview10"), pre("v4.1.0-preview3")],
                version("4.1.0-preview10"),
            ),
            ("4.0.0-rc.2", vec![stable("v4.1.0")], version("4.1.0")),
            (
                "4.1.0-rc.1",
                vec![pre("v4.1.0-rc.10")],
                version("4.1.0-rc.10"),
            ),
        ];
        for (running, releases, expected) in rows {
            let tags: Vec<&str> = releases.iter().map(|r| r.tag.as_str()).collect();
            assert_eq!(
                offered(running, &releases),
                expected,
                "running {running}, releases {tags:?}"
            );
        }
        // The last row, "0": the running version does not parse, so nothing is compared. The
        // handler answers `VersionUnknown` before it lists anything (tests/app/app_update.rs).
        assert!(ReleaseVersion::parse("0").is_err());
    }

    #[test]
    fn a_release_is_classified_before_it_is_compared() {
        assert_eq!(classify(&stable("v4.2.0")).0, Class::Stable);
        assert_eq!(classify(&pre("v4.2.0")).0, Class::Withdrawn);
        assert_eq!(classify(&stable("v4.2.0-rc.1")).0, Class::Preview);
        assert_eq!(classify(&pre("v4.2.0-rc.1")).0, Class::Preview);
        assert_eq!(classify(&release("v4.2.0", false, true)).0, Class::Draft);
        assert_eq!(
            classify(&release("v4.2.0-rc.1", true, true)).0,
            Class::Draft
        );
        assert_eq!(classify(&stable("4.2.0")), (Class::Unparsed, None));
    }
}
