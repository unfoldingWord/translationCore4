//! The app update (J31): the translator asks whether a newer translationCore is published on
//! GitHub, downloads its installer, and hands it to the shell to install. Nothing here runs on
//! its own: `app/checkUpdate` and `app/downloadUpdate` go behind the internet question
//! ([`NetKind::AppUpdate`](crate::NetKind::AppUpdate)), and `app/updateStatus` reads only what
//! this server run already holds.
//!
//! These words are the app's own update. Source texts have their own "Check for updates"
//! (`resources/checkUpdates`); the two never share a name.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::account::WebUrl;
use crate::ids::{IdError, JobId, RequestId};

/// The folder in app data that holds the installer a download kept. tc-app empties it before
/// each new download; at start it removes only the part files of a download cut short, never
/// a finished installer. The shell accepts an installer only from inside it.
pub const UPDATES_FOLDER: &str = "updates";

/// The page that always has the current installers (docs/RELEASE.md).
pub const DOWNLOAD_PAGE: &str = "https://translationcore.com/desktop/";

/// One identifier of a version's pre-release part.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PreId {
    Num(u64),
    Alnum(String),
}

impl PreId {
    /// SemVer 2.0.0 §11.4: numbers compare as numbers, text as text, and a number sorts below
    /// text. One exception: the release tags are `vX.Y.Z-previewN` with N from 2 and no upper
    /// bound (docs/RELEASE.md), and strict SemVer orders "preview10" below "preview2" as text,
    /// which would offer preview9 to a preview10 build. So text compares in runs: a run of
    /// digits by its number, a run of anything else as ASCII ([`runs_cmp`]). This also puts
    /// "a1" before "a-1", where ASCII puts '-' first; no release tag holds a '-' there.
    fn precedence(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Alnum(a), Self::Alnum(b)) => runs_cmp(a, b),
            (Self::Num(_), Self::Alnum(_)) => Ordering::Less,
            (Self::Alnum(_), Self::Num(_)) => Ordering::Greater,
        }
    }
}

/// Splits "preview10" into "preview" and "10": each run is all digits or has none.
fn runs(id: &str) -> impl Iterator<Item = &str> {
    let mut rest = id;
    std::iter::from_fn(move || {
        let digit = rest.bytes().next()?.is_ascii_digit();
        let len = rest
            .bytes()
            .take_while(|b| b.is_ascii_digit() == digit)
            .count();
        let (run, tail) = rest.split_at(len);
        rest = tail;
        Some(run)
    })
}

/// A total order on identifiers that agrees with equality: run by run, two digit runs by
/// their number (any length; "007" after "7" when the numbers tie), two other runs as ASCII,
/// a digit run before any other run, and a prefix before what it begins.
fn runs_cmp(a: &str, b: &str) -> Ordering {
    fn number(run: &str) -> (usize, &str, usize) {
        let value = run.trim_start_matches('0');
        (value.len(), value, run.len())
    }
    let (mut a, mut b) = (runs(a), runs(b));
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let digits = |run: &str| run.starts_with(|c: char| c.is_ascii_digit());
                let (dx, dy) = (digits(x), digits(y));
                match (dx, dy) {
                    (true, true) => number(x).cmp(&number(y)),
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => x.as_bytes().cmp(y.as_bytes()),
                }
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// A release version: strict SemVer 2.0.0 text with no leading "v" ("4.2.0",
/// "4.1.0-preview2", "4.0.0-rc.2"). Ordered by SemVer precedence, except that the digits
/// inside a text identifier compare as a number, so "preview10" is above "preview2"
/// (`PreId::precedence`).
///
/// Build metadata ("+...") is accepted and kept in the text, so `as_str()` of "4.2.0+b7" is
/// "4.2.0+b7": the asset names and the shell's check use the whole text, which is what the
/// release pipeline names files by. Precedence ignores it (SemVer §10), and so do `Eq`, `Ord`
/// and `Hash`.
#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ReleaseVersion {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<PreId>,
    text: String,
}

impl ReleaseVersion {
    /// The longest text read as a version. A GitHub tag can be any text; no release of this
    /// app is named with more.
    pub const MAX_BYTES: usize = 256;

    /// Strict SemVer 2.0.0. Refused: a leading "v", a leading zero in a numeric part or a
    /// numeric pre-release identifier, an empty identifier, fewer or more than three parts, a
    /// number that does not fit u64, any character outside `[0-9A-Za-z-.+]`.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let refuse = |reason| {
            Err(IdError {
                what: "release version",
                reason,
            })
        };
        if text.is_empty() {
            return refuse("empty");
        }
        if text.len() > Self::MAX_BYTES {
            return refuse("too long");
        }
        if !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+'))
        {
            return refuse("holds a character outside 0-9, A-Z, a-z, '-', '.' and '+'");
        }
        let (rest, build) = match text.split_once('+') {
            Some((rest, build)) => (rest, Some(build)),
            None => (text, None),
        };
        if let Some(build) = build
            && build.split('.').any(|id| id.is_empty() || id.contains('+'))
        {
            return refuse("an empty or malformed build identifier");
        }
        let (core, pre) = match rest.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (rest, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        let [major, minor, patch] = parts[..] else {
            return refuse("not three numbers");
        };
        let number = |part: &str| -> Option<u64> {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            let leading_zero = part.len() > 1 && part.starts_with('0');
            if !digits || leading_zero {
                return None;
            }
            part.parse().ok()
        };
        let (Some(major), Some(minor), Some(patch)) = (number(major), number(minor), number(patch))
        else {
            return refuse("a part is not a number without a leading zero");
        };
        let mut ids = Vec::new();
        if let Some(pre) = pre {
            for id in pre.split('.') {
                if id.is_empty() {
                    return refuse("an empty pre-release identifier");
                }
                if id.bytes().all(|b| b.is_ascii_digit()) {
                    let Some(n) = number(id) else {
                        return refuse("a numeric pre-release identifier with a leading zero");
                    };
                    ids.push(PreId::Num(n));
                } else {
                    ids.push(PreId::Alnum(id.to_owned()));
                }
            }
        }
        Ok(Self {
            major,
            minor,
            patch,
            pre: ids,
            text: text.to_owned(),
        })
    }

    /// The version of a release tag: `v` + [`ReleaseVersion::parse`]. Any other tag is
    /// `None`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::parse(tag.strip_prefix('v')?).ok()
    }

    /// Whether this is the version of a release tag cut from `package`, Cargo.toml's
    /// `[workspace.package] version`: that version itself, or it with `-preview` or `-previewN`
    /// (N a whole number from 2, no leading zero), and no build metadata (docs/RELEASE.md
    /// "Cutting a release", #1127). The release's tag check and the updater both read tags
    /// through this type, so they cannot disagree on what a release is.
    pub fn is_release_of(&self, package: &str) -> bool {
        let Ok(package) = Self::parse(package) else {
            return false;
        };
        let plain = |v: &Self| !v.is_prerelease() && !v.text.contains('+');
        if !plain(&package)
            || self.text.contains('+')
            || (self.major, self.minor, self.patch) != (package.major, package.minor, package.patch)
        {
            return false;
        }
        match &self.pre[..] {
            [] => true,
            [PreId::Alnum(id)] => match id.strip_prefix("preview") {
                Some("") => true,
                Some(n) => {
                    !n.starts_with('0')
                        && n.bytes().all(|b| b.is_ascii_digit())
                        && n.parse::<u64>().is_ok_and(|n| n >= 2)
                }
                None => false,
            },
            _ => false,
        }
    }

    /// Whether it has a pre-release part ("4.1.0-preview2").
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// The whole text, build metadata included.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The release tag of this version: `v` + the whole text.
    pub fn tag(&self) -> String {
        format!("v{}", self.text)
    }
}

impl fmt::Debug for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReleaseVersion({:?})", self.text)
    }
}

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Ord for ReleaseVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A version with a pre-release part sorts below the same version without one.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let order = a.precedence(b);
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                    // The shorter list sorts lower when one is a prefix of the other.
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for ReleaseVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ReleaseVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ReleaseVersion {}

impl Hash for ReleaseVersion {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Equal precedence means equal numbers and equal pre-release identifiers, so hashing
        // exactly those agrees with `Eq`.
        self.major.hash(state);
        self.minor.hash(state);
        self.patch.hash(state);
        self.pre.hash(state);
    }
}

impl TryFrom<String> for ReleaseVersion {
    type Error = IdError;
    fn try_from(text: String) -> Result<Self, IdError> {
        Self::parse(&text)
    }
}

impl From<ReleaseVersion> for String {
    fn from(version: ReleaseVersion) -> Self {
        version.text
    }
}

#[cfg(feature = "proptest")]
impl proptest::arbitrary::Arbitrary for ReleaseVersion {
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;
    fn arbitrary_with((): ()) -> Self::Strategy {
        use proptest::strategy::Strategy;
        crate::arb::release_version().boxed()
    }
}

/// 64 lowercase hex digits: a SHA-256 digest. `parse` refuses anything else.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Hex(String);

impl Sha256Hex {
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let hex = text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !hex {
            return Err(IdError {
                what: "SHA-256",
                reason: "expected 64 lowercase hex digits",
            });
        }
        Ok(Self(text.to_owned()))
    }

    pub fn of_bytes(digest: &[u8; 32]) -> Self {
        Self(digest.iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Hex {
    type Error = IdError;
    fn try_from(text: String) -> Result<Self, IdError> {
        Self::parse(&text)
    }
}

impl From<Sha256Hex> for String {
    fn from(hex: Sha256Hex) -> Self {
        hex.0
    }
}

#[cfg(feature = "proptest")]
impl proptest::arbitrary::Arbitrary for Sha256Hex {
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;
    #[expect(clippy::unreachable, reason = "the pattern is a literal that compiles")]
    fn arbitrary_with((): ()) -> Self::Strategy {
        use proptest::strategy::Strategy;
        proptest::string::string_regex("[0-9a-f]{64}")
            .unwrap_or_else(|_| unreachable!("a valid regex"))
            .prop_map(Sha256Hex)
            .boxed()
    }
}

/// `app/updateStatus` (a query that never touches the network): what this run already holds,
/// read before any question is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateStatusQuery {}

/// What this server run holds of an app update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AppUpdateStatus {
    /// Nothing downloaded or downloading.
    Idle,
    /// A download of `version` runs as `job`.
    Downloading { version: ReleaseVersion, job: JobId },
    /// A verified installer waits for the translator's press.
    Ready(ReadyUpdate),
}

/// `app/checkUpdate` (a query behind [`NetKind::AppUpdate`](crate::NetKind::AppUpdate)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckUpdate {}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateView {
    /// The running build's version.
    pub running: ReleaseVersion,
    /// `None`: the running build is the newest it may be offered.
    pub offer: Option<AppUpdateOffer>,
}

/// A newer version this computer may install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateOffer {
    pub version: ReleaseVersion,
    /// The release's page: `{web}/unfoldingWord/translationCore4/releases/tag/{tag}`.
    pub notes: WebUrl,
    pub installer: InstallerKind,
    pub file_name: String,
    /// Bytes, as GitHub lists them.
    pub size: u64,
}

/// The kind of installer this computer takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub enum InstallerKind {
    /// Inno Setup, which the shell starts after the app closes.
    WindowsExe,
    /// A package the macOS Installer opens after the app closes.
    MacosPkg,
    /// A zip the shell copies to Downloads; the translator unzips it.
    LinuxZip,
}

/// `app/downloadUpdate` (a job behind [`NetKind::AppUpdate`](crate::NetKind::AppUpdate),
/// applied to no project).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DownloadUpdate {
    pub request: RequestId,
    /// The version the dialog offered. The job lists the releases again and refuses with
    /// `NotOffered` if this is no longer the offer.
    pub version: ReleaseVersion,
}

/// A verified installer in `<app-data>/updates/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "proptest", derive(proptest_derive::Arbitrary))]
#[serde(rename_all = "camelCase")]
pub struct ReadyUpdate {
    pub version: ReleaseVersion,
    /// Absolute path, for the shell.
    pub path: String,
    pub file_name: String,
    pub size: u64,
    /// What tc4 computed while it streamed the file, equal to GitHub's listed digest.
    pub sha256: Sha256Hex,
    pub installer: InstallerKind,
}
