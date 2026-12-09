//! GitHub releases, for the app update (J31): the list of a repository's releases, and the
//! download of one release asset, checked against the size and SHA-256 digest GitHub lists for
//! it.
//!
//! Every request goes through [`Http`], so it is refused while the [`InternetSwitch`] is off,
//! and a download stops at its next chunk when the switch goes off or its watch cancels, as a
//! Door43 download does ([`crate::download`]). Requests go to `api.github.com` and
//! `github.com` over https; a download follows redirects only to GitHub's asset hosts
//! ([`ASSET_HOSTS`]) over https. A test server on this computer is reached over plain http and
//! its redirects stay on its own origin.
//!
//! The bytes of a download are hashed as they are written. A download whose size or digest
//! differs from what the caller expects is removed and refused ([`GithubError::Mismatch`]); one
//! that matches is a [`VerifiedAsset`], and [`VerifiedAsset::keep_as`] is the only way, outside
//! this crate, to keep a downloaded file. No credential is ever sent, so a redirect to a CDN
//! carries none.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use sha2::Digest as _;
use url::Url;

use crate::download::{DownloadTo, DownloadedZip, KeptFile, Stop, Writing};
use crate::error::Door43Error;
use crate::http::{Http, HttpError, HttpResponse, HttpSpec, ProxyFinder, RedirectRule};
use crate::internet::InternetSwitch;
use crate::names::is_loopback_host;

/// GitHub's REST API.
pub const GITHUB_API: &str = "https://api.github.com";
/// GitHub's web pages and release downloads.
pub const GITHUB_WEB: &str = "https://github.com";
/// The header that names the REST API version a request is written for.
pub const API_VERSION_HEADER: &str = "X-GitHub-Api-Version";
pub const API_VERSION: &str = "2022-11-28";
/// The hosts a GitHub release download redirects to.
pub const ASSET_HOSTS: [&str; 4] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];
/// The largest release listing read.
pub const MAX_LISTING_BYTES: u64 = 8 * 1024 * 1024;
/// The largest asset downloaded.
pub const MAX_ASSET_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_REDIRECTS: usize = 5;
/// The releases one listing asks for: GitHub's first page, newest first.
pub const RELEASES_PER_PAGE: u32 = 30;
/// The start of the name of the part file a download writes before it is checked and kept
/// (`app-update-<process>-<n>.part`), so the app's start can tell a cut-short download's part
/// file from an installer an earlier download kept ([`is_part_file`]).
pub const PART_FILE_PREFIX: &str = "app-update";
/// The end of that name.
pub const PART_FILE_SUFFIX: &str = ".part";

/// Whether `name` is the name of a part file [`GithubClient::download_asset`] writes.
pub fn is_part_file(name: &str) -> bool {
    name.strip_prefix(PART_FILE_PREFIX)
        .is_some_and(|rest| rest.starts_with('-'))
        && name.ends_with(PART_FILE_SUFFIX)
}

/// A new part file in `folder`, under the name [`is_part_file`] knows.
fn part_file(folder: &Path, route: &str) -> Result<Writing, Door43Error> {
    Writing::create_named(folder, route, PART_FILE_PREFIX, PART_FILE_SUFFIX)
}

const USER_AGENT: &str = concat!("translationCore4/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const JSON: &str = "application/vnd.github+json";
const OCTETS: &str = "application/octet-stream";

/// Whether GitHub's answer is its rate limit: 429, or 403 with no requests left
/// (`x-ratelimit-remaining: 0`).
pub fn rate_limited(status: u16, remaining: Option<&str>) -> bool {
    status == 429 || (status == 403 && remaining == Some("0"))
}

/// Why a GitHub call failed. No variant carries a request header, and none holds a secret:
/// no request carries one.
#[derive(Debug, thiserror::Error)]
pub enum GithubError {
    /// The internet switch is off. Nothing was sent, or the download stopped.
    #[error("not sent, because the internet is off for this session")]
    Offline,
    /// The download's watch asked it to stop. Nothing of it was kept.
    #[error("the download was cancelled")]
    Cancelled,
    /// No answer: the connection failed, timed out or broke before the answer was read.
    #[error("GitHub cannot be reached: {reason}")]
    Unreachable { reason: String },
    /// GitHub's rate limit.
    #[error("GitHub asked the app to slow down")]
    RateLimited,
    /// An answer whose status is not a success.
    #[error("GitHub answered HTTP {status}")]
    Status { status: u16 },
    /// An answer this client cannot use: JSON that does not parse, or a redirect off the
    /// allowed hosts.
    #[error("GitHub's answer cannot be used: {reason}")]
    Unreadable { reason: String },
    /// The answer, or the asset, is larger than this client reads.
    #[error("the answer is larger than the {limit}-byte limit")]
    TooLarge { limit: u64 },
    /// The download's size or SHA-256 differs from what GitHub lists. It was removed.
    #[error("the download does not match GitHub's size and SHA-256")]
    Mismatch,
    /// The download broke off after it started. It was removed.
    #[error("the download broke off: {reason}")]
    Interrupted { reason: String },
    /// The download could not be written or kept.
    #[error("the download could not be written: {reason}")]
    Disk { reason: String },
    /// The client could not be built: a base that is not an https origin, or no TLS backend.
    #[error("the GitHub client could not start: {reason}")]
    Setup { reason: String },
}

impl From<Stop> for GithubError {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Offline => Self::Offline,
            Stop::Cancelled => Self::Cancelled,
        }
    }
}

fn disk(error: Door43Error) -> GithubError {
    GithubError::Disk {
        reason: error.to_string(),
    }
}

/// Where the API and the web pages are. Production: [`GITHUB_API`] and [`GITHUB_WEB`]. A test
/// gives one loopback base (the fake's `<url>/github`) for both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GithubBases {
    pub api: Url,
    pub web: Url,
}

impl GithubBases {
    /// `api.github.com` and `github.com`.
    #[expect(clippy::unreachable, reason = "both are literals that parse")]
    pub fn production() -> Self {
        let parse = |text: &str| Url::parse(text).unwrap_or_else(|_| unreachable!("{text} parses"));
        Self {
            api: parse(GITHUB_API),
            web: parse(GITHUB_WEB),
        }
    }

    /// Both bases at `base`. Its path is kept, with or without a trailing "/": the segments
    /// of a request are appended to it.
    pub fn single(base: Url) -> Self {
        Self {
            api: base.clone(),
            web: base,
        }
    }

    /// [`GithubBases::single`] of a base given as text (the test flag `--test-github`).
    pub fn parse_single(text: &str) -> Result<Self, GithubError> {
        let base = Url::parse(text).map_err(|e| GithubError::Setup {
            reason: format!("{text:?} is not an address: {e}"),
        })?;
        Ok(Self::single(base))
    }

    /// Whether both bases are on this computer.
    pub fn is_loopback(&self) -> bool {
        is_loopback_host(&self.api) && is_loopback_host(&self.web)
    }
}

/// A release as GitHub lists it, read at the boundary. Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRelease {
    pub tag: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<GithubAsset>,
}

/// One asset of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubAsset {
    pub name: String,
    pub size: u64,
    /// From `"digest": "sha256:<64 hex>"`; `None` when absent, null, malformed or of another
    /// algorithm.
    pub sha256: Option<[u8; 32]>,
    /// `state == "uploaded"`; an asset in any other state is never offered.
    pub uploaded: bool,
}

/// What a download must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expected {
    pub size: u64,
    pub sha256: [u8; 32],
}

/// A downloaded asset whose size and SHA-256 matched what was expected. Only
/// [`GithubClient::download_asset`] makes one. Dropping it removes the file.
#[derive(Debug)]
pub struct VerifiedAsset {
    file: DownloadedZip,
    sha256: [u8; 32],
    size: u64,
    route: String,
}

impl VerifiedAsset {
    pub fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// Keeps the file under `file_name` in the folder it was downloaded to: the one public way
    /// to keep a downloaded file. `file_name` must be one file name; otherwise, or when the
    /// rename fails, the file is removed and this answers [`GithubError::Disk`].
    pub fn keep_as(self, file_name: &str) -> Result<KeptFile, GithubError> {
        let Self { file, route, .. } = self;
        file.keep_as(&route, file_name).map_err(disk)
    }
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

/// The SHA-256 of a digest written as 64 hex digits, with or without `sha256:` before them, as
/// GitHub lists an asset's and a pin records one. The one parser of such a digest:
/// `tc_resources::pin::Sha256` reads its text here too.
pub fn sha256_of(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    // `from_str_radix` alone would take a sign: "+a" reads as 0x0a.
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let text = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(text, 16).ok()?;
    }
    Some(out)
}

/// The releases of a listing. An entry this client cannot read is left out, and so is an
/// asset it cannot read, so one odd entry does not hide the others; neither is ever offered.
pub fn parse_releases(json: &[u8]) -> Result<Vec<GithubRelease>, GithubError> {
    let entries: Vec<serde_json::Value> =
        serde_json::from_slice(json).map_err(|e| GithubError::Unreadable {
            reason: format!("the release listing is not a JSON list: {e}"),
        })?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<RawRelease>(entry).ok())
        .map(|raw| GithubRelease {
            tag: raw.tag_name,
            draft: raw.draft,
            prerelease: raw.prerelease,
            assets: raw
                .assets
                .into_iter()
                .filter_map(|asset| serde_json::from_value::<RawAsset>(asset).ok())
                .map(|asset| GithubAsset {
                    name: asset.name,
                    size: asset.size,
                    sha256: asset.digest.as_deref().and_then(sha256_of),
                    uploaded: asset.state.as_deref() == Some("uploaded"),
                })
                .collect(),
        })
        .collect())
}

/// `base` with `segments` appended to its path, each escaped as one segment.
fn url(base: &Url, segments: &[&str]) -> Url {
    let mut url = base.clone();
    // An http(s) URL always has path segments.
    if let Ok(mut path) = url.path_segments_mut() {
        path.pop_if_empty().extend(segments);
    }
    url
}

/// The client for the app's own releases on GitHub. See the module documentation.
#[derive(Clone)]
pub struct GithubClient {
    http: Http,
    bases: GithubBases,
    internet: InternetSwitch,
}

impl std::fmt::Debug for GithubClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The reqwest client is left out: its Debug lists proxies, whose URLs can carry
        // credentials.
        f.debug_struct("GithubClient")
            .field("api", &self.bases.api.as_str())
            .field("web", &self.bases.web.as_str())
            .field("internet_on", &self.internet.is_on())
            .finish_non_exhaustive()
    }
}

impl GithubClient {
    /// A client for `bases`, whose proxies `finder` names (asked only while the internet is
    /// on, [`Http`]). Plain http is accepted only when both bases are on this computer.
    pub fn new(
        bases: GithubBases,
        internet: InternetSwitch,
        finder: Option<Arc<dyn ProxyFinder>>,
    ) -> Result<Self, GithubError> {
        let loopback = bases.is_loopback();
        for base in [&bases.api, &bases.web] {
            let scheme_ok = base.scheme() == "https" || (base.scheme() == "http" && loopback);
            if !scheme_ok
                || base.host().is_none()
                || !base.username().is_empty()
                || base.password().is_some()
            {
                return Err(GithubError::Setup {
                    reason: format!("{base} is not an https origin"),
                });
            }
        }
        let asset_hosts: Vec<String> = if loopback {
            Vec::new()
        } else {
            ASSET_HOSTS.iter().map(|h| (*h).to_owned()).collect()
        };
        // Every origin a request or a redirect can reach: the proxy finder is asked per origin.
        let mut origins = vec![bases.api.clone(), bases.web.clone()];
        origins.extend(
            asset_hosts
                .iter()
                .filter_map(|host| Url::parse(&format!("https://{host}")).ok()),
        );
        let spec = HttpSpec {
            user_agent: USER_AGENT,
            connect_timeout: CONNECT_TIMEOUT,
            read_timeout: READ_TIMEOUT,
            redirects: redirect_rule(&bases),
            origins,
            loopback,
        };
        let http =
            Http::with_finder(spec, internet.clone(), finder).map_err(|e| GithubError::Setup {
                reason: e.to_string(),
            })?;
        Ok(Self {
            http,
            bases,
            internet,
        })
    }

    pub fn internet(&self) -> &InternetSwitch {
        &self.internet
    }

    /// `GET {api}/repos/{owner}/{repo}/releases?per_page=30`, newest first as GitHub sends
    /// them.
    pub async fn releases(
        &self,
        owner: &str,
        repo: &str,
    ) -> Result<Vec<GithubRelease>, GithubError> {
        let mut url = url(&self.bases.api, &["repos", owner, repo, "releases"]);
        url.query_pairs_mut()
            .append_pair("per_page", &RELEASES_PER_PAGE.to_string());
        let response = self
            .http
            .get(url, JSON, &[(API_VERSION_HEADER, API_VERSION)])
            .await
            .map_err(before_answer)?;
        succeeded(&response)?;
        let body = response
            .body(MAX_LISTING_BYTES)
            .await
            .map_err(|error| match error {
                HttpError::Offline => GithubError::Offline,
                HttpError::TooLarge { limit } => GithubError::TooLarge { limit },
                other => GithubError::Unreachable {
                    reason: other.to_string(),
                },
            })?;
        parse_releases(&body)
    }

    /// `{web}/{owner}/{repo}/releases/tag/{tag}`: the release's page.
    pub fn release_page(&self, owner: &str, repo: &str, tag: &str) -> Url {
        url(&self.bases.web, &[owner, repo, "releases", "tag", tag])
    }

    /// `GET {web}/{owner}/{repo}/releases/download/{tag}/{name}` (never the listing's
    /// `browser_download_url`), streamed into a new file in `to`'s folder and hashed with
    /// SHA-256 as it is written. It stops at once when the stream runs past `expect.size`, and
    /// at the end refuses a size or digest that differs; either way the file is removed.
    pub async fn download_asset(
        &self,
        owner: &str,
        repo: &str,
        tag: &str,
        name: &str,
        expect: Expected,
        to: DownloadTo<'_>,
    ) -> Result<VerifiedAsset, GithubError> {
        if expect.size > MAX_ASSET_BYTES {
            return Err(GithubError::TooLarge {
                limit: MAX_ASSET_BYTES,
            });
        }
        let url = url(
            &self.bases.web,
            &[owner, repo, "releases", "download", tag, name],
        );
        let route = format!("GET {}", url.path());
        let watch = to.watch;
        crate::download::check_stop(&self.internet, watch)?;
        tracing::debug!(%route, "github download");
        let sent = self.http.get(url, OCTETS, &[]);
        let mut response = crate::download::unless_stopped(&self.internet, watch, sent)
            .await?
            .map_err(before_answer)?;
        succeeded(&response)?;
        if response
            .content_length()
            .is_some_and(|len| len > expect.size)
        {
            return Err(GithubError::Mismatch);
        }
        let mut writing = part_file(to.folder, &route).map_err(disk)?;
        let mut hasher = sha2::Sha256::new();
        let mut received: u64 = 0;
        loop {
            let next = crate::download::unless_stopped(&self.internet, watch, response.chunk());
            let chunk = match next.await? {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(HttpError::Offline) => return Err(GithubError::Offline),
                Err(other) => {
                    return Err(GithubError::Interrupted {
                        reason: other.to_string(),
                    });
                }
            };
            crate::download::check_stop(&self.internet, watch)?;
            received = received.saturating_add(chunk.len() as u64);
            if received > expect.size {
                return Err(GithubError::Mismatch);
            }
            hasher.update(&chunk);
            writing.write(&route, &chunk).map_err(disk)?;
            watch.received(received, Some(expect.size));
        }
        let file = writing.finish(&route).map_err(disk)?;
        let sha256: [u8; 32] = hasher.finalize().into();
        if file.size() != expect.size || sha256 != expect.sha256 {
            tracing::debug!(%route, "github download refused: size or digest differs");
            return Err(GithubError::Mismatch);
        }
        crate::download::check_stop(&self.internet, watch)?;
        Ok(VerifiedAsset {
            size: file.size(),
            file,
            sha256,
            route,
        })
    }
}

/// Which redirects the client follows: within the bases, and over https to GitHub's asset
/// hosts unless the bases are on this computer.
fn redirect_rule(bases: &GithubBases) -> RedirectRule {
    RedirectRule {
        origins: vec![bases.api.clone(), bases.web.clone()],
        https_hosts: if bases.is_loopback() {
            Vec::new()
        } else {
            ASSET_HOSTS.iter().map(|h| (*h).to_owned()).collect()
        },
        max: MAX_REDIRECTS,
    }
}

/// A request that got no answer.
fn before_answer(error: HttpError) -> GithubError {
    match error {
        HttpError::Offline => GithubError::Offline,
        HttpError::Redirect => GithubError::Unreadable {
            reason: "GitHub redirected the request where this client does not follow".to_owned(),
        },
        HttpError::TooLarge { limit } => GithubError::TooLarge { limit },
        other @ (HttpError::Timeout
        | HttpError::Connect
        | HttpError::Interrupted
        | HttpError::Other(_)) => GithubError::Unreachable {
            reason: other.to_string(),
        },
    }
}

/// `Ok` for a success status; else the error its status says.
fn succeeded(response: &HttpResponse) -> Result<(), GithubError> {
    let status = response.status();
    if (200..300).contains(&status) {
        return Ok(());
    }
    if rate_limited(status, response.header("x-ratelimit-remaining")) {
        return Err(GithubError::RateLimited);
    }
    Err(GithubError::Status { status })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// The name a download's part file is written under is the one the app's start removes,
    /// and no installer's name is.
    #[test]
    fn a_part_file_is_named_as_is_part_file_knows() {
        let dir = tempfile::tempdir().unwrap();
        let written = part_file(dir.path(), "test")
            .unwrap()
            .finish("test")
            .unwrap();
        let name = written.path().file_name().unwrap().to_str().unwrap();
        assert!(is_part_file(name), "{name}");
        for other in [
            "translationCore4-4.2.0-linux-x64.zip",
            "translationCore4-4.2.0-windows-x64.exe",
            "translationCore4-4.2.0-macos-arm64.pkg",
            "app-update.part",
            "app-updater-1-2.part",
            "app-update-1-2.zip",
            "door43-1-2.zip.part",
        ] {
            assert!(!is_part_file(other), "{other}");
        }
    }

    /// INV-APP-UPDATE-HOSTS: a download follows redirects within GitHub and to its asset hosts
    /// over https only, never with credentials; a test server's stay on its own origin.
    #[test]
    fn redirects_go_only_to_github_asset_hosts_over_https() {
        let rule = redirect_rule(&GithubBases::production());
        for allowed in [
            "https://api.github.com/repos/unfoldingWord/translationCore4/releases",
            "https://github.com/unfoldingWord/translationCore4/releases/download/v4.2.0/a.zip",
            "https://objects.githubusercontent.com/github-production-release-asset/1",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1",
            "https://github-releases.githubusercontent.com/1",
        ] {
            assert!(rule.allows(&parse(allowed)), "{allowed}");
        }
        for refused in [
            "http://objects.githubusercontent.com/1",
            "http://github.com/a",
            "https://evil.example.com/a.zip",
            "https://objects.githubusercontent.com.evil.example/1",
            "https://user:pw@objects.githubusercontent.com/1",
            "http://127.0.0.1:9/github/a",
        ] {
            assert!(!rule.allows(&parse(refused)), "{refused}");
        }
        let test = redirect_rule(&GithubBases::single(parse("http://127.0.0.1:4000/github")));
        assert!(test.allows(&parse("http://127.0.0.1:4000/github/_assets/v1/a")));
        assert!(!test.allows(&parse("http://127.0.0.1:4001/github/_assets/v1/a")));
        assert!(!test.allows(&parse("https://objects.githubusercontent.com/1")));
        assert_eq!(rule.max, MAX_REDIRECTS);
    }

    /// INV-APP-UPDATE-HOSTS: a loopback base keeps its path, with or without a trailing slash,
    /// and a tag or a name is one escaped segment.
    #[test]
    fn a_loopback_base_keeps_its_path() {
        for base in [
            "http://127.0.0.1:4000/github",
            "http://127.0.0.1:4000/github/",
        ] {
            let bases = GithubBases::single(parse(base));
            assert!(bases.is_loopback());
            assert_eq!(
                url(&bases.api, &["repos", "o", "r", "releases"]).as_str(),
                "http://127.0.0.1:4000/github/repos/o/r/releases"
            );
        }
        let production = GithubBases::production();
        assert!(!production.is_loopback());
        assert_eq!(
            url(
                &production.web,
                &["o", "r", "releases", "tag", "v4.2.0+b/../x"]
            )
            .as_str(),
            "https://github.com/o/r/releases/tag/v4.2.0+b%2F..%2Fx"
        );
        assert_eq!(
            url(&production.api, &["repos", "o", "r"]).as_str(),
            "https://api.github.com/repos/o/r"
        );
    }

    #[test]
    fn a_client_needs_https_unless_both_bases_are_loopback() {
        let internet = InternetSwitch::new();
        let mixed = GithubBases {
            api: parse("http://127.0.0.1:4000/"),
            web: parse("https://github.com/"),
        };
        assert!(GithubClient::new(mixed, internet.clone(), None).is_err());
        let plain = GithubBases::single(parse("http://example.com/"));
        assert!(GithubClient::new(plain, internet.clone(), None).is_err());
        let with_user = GithubBases::single(parse("https://me:pw@github.com/"));
        assert!(GithubClient::new(with_user, internet.clone(), None).is_err());
        assert!(GithubClient::new(GithubBases::production(), internet.clone(), None).is_ok());
        let test = GithubBases::single(parse("http://127.0.0.1:4000/github"));
        assert!(GithubClient::new(test, internet, None).is_ok());
    }

    #[test]
    fn the_listing_is_read_at_the_boundary() {
        let hex = "ab".repeat(32);
        let json = format!(
            r#"[
              {{"tag_name": "v4.2.0", "draft": false, "prerelease": false, "html_url": "x",
                "assets": [
                  {{"name": "a.zip", "size": 10, "digest": "sha256:{hex}", "state": "uploaded"}},
                  {{"name": "b.zip", "size": 11, "digest": null, "state": "uploaded"}},
                  {{"name": "c.zip", "size": 12, "digest": "sha512:{hex}", "state": "starter"}},
                  {{"name": "d.zip", "size": 13, "digest": "sha256:XYZ"}},
                  {{"size": 14}}
                ]}},
              {{"name": "no tag"}},
              {{"tag_name": "v4.3.0", "draft": true}}
            ]"#
        );
        let releases = parse_releases(json.as_bytes()).unwrap();
        assert_eq!(releases.len(), 2);
        let first = &releases[0];
        assert_eq!(first.tag, "v4.2.0");
        assert_eq!(first.assets.len(), 4);
        assert_eq!(first.assets[0].sha256, Some([0xab; 32]));
        assert!(first.assets[0].uploaded);
        assert_eq!(first.assets[1].sha256, None);
        assert_eq!(first.assets[2].sha256, None);
        assert!(!first.assets[2].uploaded);
        assert_eq!(first.assets[3].sha256, None);
        assert!(releases[1].draft);
        assert!(matches!(
            parse_releases(b"{\"message\": \"Not Found\"}"),
            Err(GithubError::Unreadable { .. })
        ));
    }

    /// The one digest parser, for listings and pins: 64 hex digits, `sha256:` optional, and a
    /// sign is not a digit though `from_str_radix` takes one.
    #[test]
    fn a_digest_is_64_hex_digits_and_nothing_else() {
        let hex = "ab".repeat(32);
        assert_eq!(sha256_of(&format!("sha256:{hex}")), Some([0xab; 32]));
        assert_eq!(sha256_of(&hex), Some([0xab; 32]));
        assert_eq!(sha256_of(&format!("sha256:{}", "+f".repeat(32))), None);
        assert_eq!(sha256_of(&"-0".repeat(32)), None);
        assert_eq!(sha256_of(&format!("sha512:{hex}")), None);
        assert_eq!(sha256_of(&"g".repeat(64)), None);
        assert_eq!(sha256_of("sha256:abc"), None);
        assert_eq!(sha256_of(&format!("sha256:{}é", "a".repeat(62))), None);
    }

    #[test]
    fn the_rate_limit_is_429_or_403_with_nothing_left() {
        assert!(rate_limited(429, None));
        assert!(rate_limited(403, Some("0")));
        assert!(!rate_limited(403, Some("12")));
        assert!(!rate_limited(403, None));
        assert!(!rate_limited(500, Some("0")));
    }
}
