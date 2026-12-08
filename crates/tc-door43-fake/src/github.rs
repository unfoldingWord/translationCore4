//! A fake of GitHub's releases, for the app update's tests (J31). It serves under `/github` on
//! the fake's own server, so the `observe` middleware records its requests and applies its
//! faults:
//!
//! - `GET /github/repos/{owner}/{repo}/releases`: the releases set with
//!   [`FakeDoor43::set_github_releases`], newest first, as GitHub's JSON; `[]` when none.
//!   `per_page` is honoured (30 by default, as GitHub's).
//! - `GET /github/{owner}/{repo}/releases/download/{tag}/{name}`: a 302 to
//!   `/github/_assets/{owner}/{repo}/{tag}/{name}` on the same origin, as GitHub redirects a
//!   download to its asset host.
//! - `GET /github/_assets/{owner}/{repo}/{tag}/{name}`: the asset's bytes, with
//!   `Content-Length`; with a pace, one 64 KiB chunk per pace. The body faults the archive
//!   download honours ([`Fault::BreakOff`], [`Fault::HoldBody`], [`Fault::NoContentLength`])
//!   apply here too.
//!
//! An asset's bytes are made from its name and length, so a test knows them without storing
//! a file: byte `i` is `(i * 31 + name.len()) mod 251`. The fake writes no file.

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sha2::Digest as _;

use crate::{FakeDoor43, Fault, Shared};

type AppState = State<Arc<Shared>>;

/// The bytes a paced asset sends at a time.
const PACED_CHUNK: usize = 64 << 10;

/// The digest a release lists for an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestSeed {
    /// The true `sha256:<hex>` of the served bytes.
    Listed,
    /// A valid digest of other bytes.
    Wrong,
    /// No `digest` field, as on releases made before GitHub computed them.
    None,
}

/// The size a release lists for an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeSeed {
    /// The served size.
    Listed,
    /// One byte more than is served.
    Wrong,
}

/// One asset of a fake release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubAssetSeed {
    pub name: String,
    /// How many bytes are served.
    pub bytes: usize,
    pub digest: DigestSeed,
    pub size: SizeSeed,
    /// `state: "uploaded"`; `false` lists `"starter"`, an upload that never finished.
    pub uploaded: bool,
    /// The wait before each 64 KiB chunk, so a test can act while a download runs.
    pub pace: Option<Duration>,
}

impl GithubAssetSeed {
    /// An uploaded asset of `bytes` bytes, listed with its true size and digest.
    pub fn new(name: &str, bytes: usize) -> Self {
        Self {
            name: name.to_owned(),
            bytes,
            digest: DigestSeed::Listed,
            size: SizeSeed::Listed,
            uploaded: true,
            pace: None,
        }
    }
}

/// One fake release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubReleaseSeed {
    pub tag: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<GithubAssetSeed>,
}

/// What a test needs to know of an asset it set: the served bytes' size and SHA-256 (hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFacts {
    pub tag: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

pub(crate) struct GithubRepo {
    owner: String,
    repo: String,
    releases: Vec<GithubReleaseSeed>,
}

/// The bytes the fake serves for an asset of this name and length.
pub fn asset_bytes(name: &str, len: usize) -> Vec<u8> {
    let offset = name.len();
    (0..len)
        .map(|i| {
            // Below 251, so it fits a byte.
            u8::try_from((i.wrapping_mul(31).wrapping_add(offset)) % 251).unwrap_or_default()
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&sha2::Sha256::digest(bytes))
}

impl FakeDoor43 {
    /// Replaces the GitHub releases of `owner/repo`, newest first. Answers the served size and
    /// SHA-256 of every asset.
    pub fn set_github_releases(
        &self,
        owner: &str,
        repo: &str,
        releases: Vec<GithubReleaseSeed>,
    ) -> Vec<AssetFacts> {
        let facts = releases
            .iter()
            .flat_map(|release| {
                release.assets.iter().map(|asset| AssetFacts {
                    tag: release.tag.clone(),
                    name: asset.name.clone(),
                    size: asset.bytes as u64,
                    sha256: sha256_hex(&asset_bytes(&asset.name, asset.bytes)),
                })
            })
            .collect();
        let mut state = self.shared.state();
        state
            .github
            .retain(|held| !(held.owner == owner && held.repo == repo));
        state.github.push(GithubRepo {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            releases,
        });
        facts
    }
}

fn releases_of(shared: &Shared, owner: &str, repo: &str) -> Vec<GithubReleaseSeed> {
    shared
        .state()
        .github
        .iter()
        .find(|held| held.owner.eq_ignore_ascii_case(owner) && held.repo.eq_ignore_ascii_case(repo))
        .map(|held| held.releases.clone())
        .unwrap_or_default()
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({ "message": "Not Found" })),
    )
        .into_response()
}

pub(crate) async fn list_releases(
    State(shared): AppState,
    Path((owner, repo)): Path<(String, String)>,
    Query(params): Query<Vec<(String, String)>>,
) -> Response {
    let per_page = params
        .iter()
        .find(|(k, _)| k == "per_page")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(30)
        .clamp(1, 100);
    let base = format!("{}/github/{owner}/{repo}", shared.url);
    let listed: Vec<Value> = releases_of(&shared, &owner, &repo)
        .iter()
        .take(per_page)
        .map(|release| {
            let assets: Vec<Value> = release
                .assets
                .iter()
                .map(|asset| {
                    let bytes = asset_bytes(&asset.name, asset.bytes);
                    let size = match asset.size {
                        SizeSeed::Listed => bytes.len(),
                        SizeSeed::Wrong => bytes.len() + 1,
                    };
                    let mut listed = json!({
                        "name": asset.name,
                        "size": size,
                        "state": if asset.uploaded { "uploaded" } else { "starter" },
                        "content_type": "application/octet-stream",
                        "browser_download_url":
                            format!("{base}/releases/download/{}/{}", release.tag, asset.name),
                    });
                    let digest = match asset.digest {
                        DigestSeed::Listed => Some(sha256_hex(&bytes)),
                        DigestSeed::Wrong => Some(sha256_hex(b"other bytes")),
                        DigestSeed::None => None,
                    };
                    if let (Some(digest), Some(object)) = (digest, listed.as_object_mut()) {
                        object.insert("digest".to_owned(), json!(format!("sha256:{digest}")));
                    }
                    listed
                })
                .collect();
            json!({
                "tag_name": release.tag,
                "name": release.tag,
                "draft": release.draft,
                "prerelease": release.prerelease,
                "html_url": format!("{base}/releases/tag/{}", release.tag),
                "assets": assets,
            })
        })
        .collect();
    axum::Json(Value::Array(listed)).into_response()
}

pub(crate) async fn download_redirect(
    Path((owner, repo, tag, name)): Path<(String, String, String, String)>,
) -> Response {
    let location = format!("/github/_assets/{owner}/{repo}/{tag}/{name}");
    let mut response = StatusCode::FOUND.into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

pub(crate) async fn asset(
    State(shared): AppState,
    Path((owner, repo, tag, name)): Path<(String, String, String, String)>,
    method: Method,
    uri: axum::http::Uri,
) -> Response {
    let Some(seed) = releases_of(&shared, &owner, &repo)
        .into_iter()
        .find(|release| release.tag == tag)
        .and_then(|release| release.assets.into_iter().find(|a| a.name == name))
    else {
        return not_found();
    };
    let bytes = asset_bytes(&seed.name, seed.bytes);
    let faults = shared.take_faults(method.as_str(), uri.path(), uri.query(), false);
    let shaped = faults.iter().any(|fault| {
        matches!(
            fault,
            Fault::BreakOff { .. } | Fault::HoldBody { .. } | Fault::NoContentLength
        )
    });
    match seed.pace {
        Some(pace) if !shaped => paced(bytes, pace),
        _ => crate::api::download(&shared, bytes, "application/octet-stream", &name, &faults),
    }
}

/// `bytes` in 64 KiB chunks, each after a wait of `pace`.
fn paced(bytes: Vec<u8>, pace: Duration) -> Response {
    let length = bytes.len();
    let bytes = Bytes::from(bytes);
    let pieces = futures_util::stream::unfold(0usize, move |at| {
        let bytes = bytes.clone();
        async move {
            if at >= bytes.len() {
                return None;
            }
            tokio::time::sleep(pace).await;
            let end = (at + PACED_CHUNK).min(bytes.len());
            Some((Ok::<Bytes, std::io::Error>(bytes.slice(at..end)), end))
        }
    });
    let mut response = Response::new(Body::from_stream(pieces));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response
}
