//! The fake Door43 as a process, for the app's browser tests and parity captures (APP-DESIGN
//! §7.1, §9.2 R13): `tc4 serve --door43 <url>` signs in to it, and the tests drive it through a
//! second loopback server, its control port.
//!
//! It holds the parity account ([`seeded::parity_account`]: `facilitator-zq`, the user of tC4's
//! own e2e fake, with its organizations and their repositories) and unfoldingWord's resource
//! releases ([`seeded::unfolding_word_resources`], the ones the Rust tests' seeded fake holds). It prints one line on stdout,
//! `{"url": "http://127.0.0.1:<port>", "control": "http://127.0.0.1:<port>"}`, and serves until
//! its stdin closes or reads the line `{"quit":true}`; then its repositories' temporary folder
//! goes and it exits with 0. A start that fails prints `{"error": "<reason>"}` and exits with 1.
//!
//! The control port:
//!
//! | Route | Body | Answer |
//! |---|---|---|
//! | `GET /requests` | — | every request so far: `[{"method", "path", "query", "auth"}]`, `auth` being `none`, `basic:<login>`, `token` or `other` (never a secret) |
//! | `POST /requests/clear` | — | `{}` |
//! | `POST /faults` | `{"method": "GET" or null, "path": <prefix>, "times": n or null, "fault": {"type": "status", "status", "message"} or {"type": "delay", "ms"} or {"type": "rateLimited", "retryAfterSecs"} or {"type": "hold"}}` | `{}` |
//! | `POST /release` | — | `{}`: the oldest held request goes on |
//! | `POST /tokens` | `{"login", "name", "scopes": [...]}` | `{"secret"}`: a token as if minted earlier |
//! | `POST /sample-pins` | — | `{}`: Door43 gives the versions the parity samples pin |
//! | `GET /tokens/{login}` | — | `[{"id", "name", "scopes"}]` |
//! | `GET /secret/{login}/{name}` | — | `{"secret": <text> or null}` |
//! | `POST /github-releases` | `{"owner", "repo", "releases": [{"tag", "draft", "prerelease", "assets": [{"name", "bytes", "digest": "listed" or "none" or "wrong", "size": "listed" or "wrong", "paceMs", "uploaded"}]}]}` (the last four optional: `listed`, `listed`, 0, true) | `{"assets": [{"tag", "name", "size", "sha256"}]}`: replaces `owner/repo`'s GitHub releases ([`tc_door43_fake::github`]) |

use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use tc_door43_fake::github::{DigestSeed, GithubAssetSeed, GithubReleaseSeed, SizeSeed};
use tc_door43_fake::{AuthSeen, FakeDoor43, Fault, FaultRule, seeded};
use tokio::sync::oneshot;

type Fake = State<Arc<FakeDoor43>>;

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return failed(&error.to_string()),
    };
    runtime.block_on(run())
}

fn say(line: &Value) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn failed(reason: &str) -> ExitCode {
    let _ = say(&json!({ "error": reason }));
    ExitCode::from(1)
}

async fn run() -> ExitCode {
    let fake = match FakeDoor43::start().await {
        Ok(fake) => Arc::new(fake),
        Err(error) => return failed(&error.to_string()),
    };
    if let Err(error) = seeded::parity_account(&fake).await {
        return failed(&error.to_string());
    }
    if let Err(error) = seeded::unfolding_word_resources(&fake).await {
        return failed(&error.to_string());
    }
    if let Err(error) = seeded::tc3_original_languages(&fake).await {
        return failed(&error.to_string());
    }
    let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => listener,
        Err(error) => return failed(&error.to_string()),
    };
    let control = match listener.local_addr() {
        Ok(addr) => format!("http://{addr}"),
        Err(error) => return failed(&error.to_string()),
    };
    let app = control_router(fake.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // tokio's stdin needs a feature this crate does not take; a thread reads it instead.
    let (quit, quitting) = oneshot::channel::<()>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(line) if is_quit(&line) => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = quit.send(());
    });

    if say(&json!({ "url": fake.url(), "control": control })).is_err() {
        return ExitCode::from(1);
    }
    let _ = quitting.await;
    // The fake's server stops and its temporary folder goes with the last reference; the
    // control server's tasks end with the runtime.
    drop(fake);
    ExitCode::SUCCESS
}

fn is_quit(line: &str) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|v| v["quit"] == Value::Bool(true))
}

fn control_router(fake: Arc<FakeDoor43>) -> Router {
    Router::new()
        .route("/requests", get(requests))
        .route("/requests/clear", post(clear_requests))
        .route("/faults", post(add_fault))
        .route("/release", post(release))
        .route("/held", get(held))
        .route("/tokens", post(issue_token))
        .route("/repos", post(add_repo))
        .route("/users", post(add_user))
        .route("/branch", post(branch))
        .route("/sample-pins", post(sample_pins))
        .route("/gateway-package", post(gateway_package))
        .route("/tokens/{login}", get(tokens_of))
        .route("/secret/{login}/{name}", get(secret))
        .route("/github-releases", post(github_releases))
        .with_state(fake)
}

async fn requests(State(fake): Fake) -> Response {
    let all: Vec<Value> = fake
        .requests()
        .into_iter()
        .map(|r| {
            let auth = match r.authorization {
                AuthSeen::None => "none".to_owned(),
                AuthSeen::Basic { login } => format!("basic:{login}"),
                AuthSeen::Token => "token".to_owned(),
                AuthSeen::Other => "other".to_owned(),
            };
            json!({ "method": r.method, "path": r.path, "query": r.query, "auth": auth })
        })
        .collect();
    axum::Json(Value::Array(all)).into_response()
}

async fn clear_requests(State(fake): Fake) -> Response {
    fake.clear_requests();
    axum::Json(json!({})).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FaultBody {
    method: Option<String>,
    path: String,
    times: Option<usize>,
    fault: FaultKind,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum FaultKind {
    Status {
        status: u16,
        message: String,
    },
    Delay {
        ms: u64,
    },
    RateLimited {
        retry_after_secs: u64,
    },
    Hold,
    /// A download or a git reply sends `after` bytes, then the connection breaks (R13).
    BreakOff {
        after: usize,
    },
}

fn bad(reason: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        axum::Json(json!({ "error": reason })),
    )
        .into_response()
}

async fn add_fault(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: FaultBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    let fault = match body.fault {
        FaultKind::Status { status, message } => Fault::Status { status, message },
        FaultKind::Delay { ms } => Fault::Delay(Duration::from_millis(ms)),
        FaultKind::RateLimited { retry_after_secs } => Fault::RateLimited { retry_after_secs },
        FaultKind::Hold => Fault::Hold,
        FaultKind::BreakOff { after } => Fault::BreakOff { after },
    };
    fake.inject(FaultRule {
        method: body.method,
        path_prefix: body.path,
        query_holds: None,
        times: body.times,
        skip: 0,
        fault,
    });
    axum::Json(json!({})).into_response()
}

async fn release(State(fake): Fake) -> Response {
    fake.release_held();
    axum::Json(json!({})).into_response()
}

/// Door43 gives the versions the parity samples pin from now on ([`seeded::sample_pins`]): a
/// journey whose teammate opens a sample from Door43 asks for it (#1013).
async fn sample_pins(State(fake): Fake) -> Response {
    match seeded::sample_pins(&fake).await {
        Ok(()) => axum::Json(json!({})).into_response(),
        Err(error) => bad(error.to_string()),
    }
}

async fn held(State(fake): Fake) -> Response {
    axum::Json(json!({ "held": fake.held() })).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenBody {
    login: String,
    name: String,
    scopes: Vec<String>,
}

async fn issue_token(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: TokenBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    let scopes: Vec<&str> = body.scopes.iter().map(String::as_str).collect();
    match fake.issue_token(&body.login, &body.name, &scopes) {
        Ok(secret) => axum::Json(json!({ "secret": secret })).into_response(),
        Err(error) => bad(error.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BranchBody {
    owner: String,
    name: String,
    branch: String,
    /// Moves the branch here when given; the answer is the branch's commit either way.
    sha: Option<String>,
}

/// A branch's commit, read or moved (E1a: Door43 loses the newest pushes).
async fn branch(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: BranchBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    if let Some(sha) = &body.sha
        && let Err(error) = fake
            .set_branch(&body.owner, &body.name, &body.branch, sha)
            .await
    {
        return bad(error.to_string());
    }
    match fake.resolve(&body.owner, &body.name, &body.branch).await {
        Ok(sha) => axum::Json(json!({ "sha": sha })).into_response(),
        Err(error) => bad(error.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UserBody {
    login: String,
    password: String,
    org: String,
}

/// A teammate: another user, a member of `org` who may push there (E1a step 6).
async fn add_user(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: UserBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    fake.add_user(tc_door43_fake::FakeUser {
        email: format!("{}@example.org", body.login),
        login: body.login.clone(),
        password: body.password,
        one_time_code: None,
    });
    if fake.add_member(&body.org, &body.login) {
        axum::Json(json!({})).into_response()
    } else {
        bad(format!("no organization {}", body.org))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RepoBody {
    owner: String,
    name: String,
    /// Remove a repository of that name first, so it starts empty again.
    #[serde(default)]
    replace: bool,
}

/// An empty repository of `owner`, which a first sync fills (E1a: journeys that sync for real).
async fn add_repo(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: RepoBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    if body.replace
        && let Err(error) = fake.remove_repo(&body.owner, &body.name)
    {
        return bad(error.to_string());
    }
    let seed = tc_door43_fake::RepoSeed {
        owner: body.owner,
        name: body.name,
        subject: "Bible".to_owned(),
        language: "es-419".to_owned(),
        topics: Vec::new(),
        private: false,
        commits: Vec::new(),
    };
    match fake.add_repo(seed).await {
        Ok(_) => axum::Json(json!({})).into_response(),
        Err(error) => bad(error.to_string()),
    }
}

async fn tokens_of(State(fake): Fake, Path(login): Path<String>) -> Response {
    let tokens: Vec<Value> = fake
        .tokens_of(&login)
        .into_iter()
        .map(|t| json!({ "id": t.id, "name": t.name, "scopes": t.scopes }))
        .collect();
    axum::Json(Value::Array(tokens)).into_response()
}

async fn secret(State(fake): Fake, Path((login, name)): Path<(String, String)>) -> Response {
    axum::Json(json!({ "secret": fake.token_secret(&login, &name) })).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GithubReleasesBody {
    owner: String,
    repo: String,
    releases: Vec<GithubReleaseBody>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GithubReleaseBody {
    tag: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAssetBody>,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum DigestBody {
    #[default]
    Listed,
    None,
    Wrong,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum SizeBody {
    #[default]
    Listed,
    Wrong,
}

fn uploaded_by_default() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GithubAssetBody {
    name: String,
    bytes: usize,
    #[serde(default)]
    digest: DigestBody,
    #[serde(default)]
    size: SizeBody,
    #[serde(default)]
    pace_ms: u64,
    #[serde(default = "uploaded_by_default")]
    uploaded: bool,
}

/// GitHub's releases of a repository, for the app update's journey (J31).
async fn github_releases(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: GithubReleasesBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    let releases = body
        .releases
        .into_iter()
        .map(|release| GithubReleaseSeed {
            tag: release.tag,
            draft: release.draft,
            prerelease: release.prerelease,
            assets: release
                .assets
                .into_iter()
                .map(|asset| GithubAssetSeed {
                    name: asset.name,
                    bytes: asset.bytes,
                    digest: match asset.digest {
                        DigestBody::Listed => DigestSeed::Listed,
                        DigestBody::None => DigestSeed::None,
                        DigestBody::Wrong => DigestSeed::Wrong,
                    },
                    size: match asset.size {
                        SizeBody::Listed => SizeSeed::Listed,
                        SizeBody::Wrong => SizeSeed::Wrong,
                    },
                    uploaded: asset.uploaded,
                    pace: (asset.pace_ms > 0).then(|| Duration::from_millis(asset.pace_ms)),
                })
                .collect(),
        })
        .collect();
    let assets: Vec<Value> = fake
        .set_github_releases(&body.owner, &body.repo, releases)
        .into_iter()
        .map(|facts| {
            json!({
                "tag": facts.tag,
                "name": facts.name,
                "size": facts.size,
                "sha256": facts.sha256,
            })
        })
        .collect();
    axum::Json(json!({ "assets": assets })).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GatewayPackageBody {
    owner: String,
    language: String,
    autonym: String,
    direction: String,
    tag: String,
    literal_text: Option<String>,
    obs_text: Option<String>,
}

fn md5_hex(bytes: &[u8]) -> String {
    use md5::Digest;
    let digest = md5::Md5::digest(bytes);
    let mut out = String::with_capacity(32);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn package_metadata(
    body: &GatewayPackageBody,
    name: &str,
    flavor_type: &str,
    flavor: &str,
    ingredient_path: &str,
    content: &[u8],
) -> Vec<u8> {
    let mut scope = serde_json::Map::new();
    let ingredient_scope =
        if ingredient_path.ends_with("TIT.tsv") || ingredient_path.ends_with("TIT.usfm") {
            scope.insert("TIT".to_owned(), json!([]));
            json!({ "TIT": [] })
        } else {
            json!({})
        };
    let mime = if ingredient_path.ends_with(".tsv") {
        "text/tab-separated-values"
    } else {
        "text/plain"
    };
    let doc = json!({
        "format": "scripture burrito",
        "meta": {
            "version": "1.0.0",
            "category": "source",
            "generator": { "softwareName": "tc-door43-fake", "softwareVersion": "1.0" },
            "defaultLocale": body.language,
            "dateCreated": "2026-01-01T00:00:00Z",
            "normalization": "NFC",
            "comments": []
        },
        "idAuthorities": {
            "dcs": { "id": "https://git.door43.org", "name": { "en": "DCS" } }
        },
        "identification": {
            "name": { "en": name },
            "abbreviation": { "en": name },
            "primary": {
                "dcs": {
                    format!("{}/{name}", body.owner): {
                        "revision": "0000000000000000000000000000000000000000",
                        "timestamp": "2026-01-01T00:00:00Z"
                    }
                }
            }
        },
        "languages": [{
            "tag": body.language,
            "name": { body.language.clone(): body.autonym },
            "scriptDirection": body.direction
        }],
        "type": {
            "flavorType": {
                "name": flavor_type,
                "flavor": { "name": flavor },
                "currentScope": scope
            }
        },
        "confidential": false,
        "agencies": [],
        "targetAreas": [],
        "localizedNames": {},
        "ingredients": {
            ingredient_path: {
                "checksum": { "md5": md5_hex(content) },
                "mimeType": mime,
                "size": content.len(),
                "scope": ingredient_scope
            }
        },
        "copyright": { "shortStatements": [] }
    });
    serde_json::to_vec(&doc).unwrap_or_default()
}

/// Seeds a complete gateway package (Bible helps, literal Bible, and OBS) under `owner` for
/// project-creation journeys (#1120).
async fn gateway_package(State(fake): Fake, body: axum::body::Bytes) -> Response {
    let body: GatewayPackageBody = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(error) => return bad(error.to_string()),
    };
    let lang = &body.language;
    let tn = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tabc1\t\trc://*/ta/man/translate/figs-metaphor\tPaulus\t1\tTest note\n".as_slice();
    let twl = b"Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n1:1\txyz1\tkeyterm\t\t1\trc://*/tw/dict/bible/kt/god\n".as_slice();
    let md = b"# Term\nDefinition\n".as_slice();
    let literal = body.literal_text.clone().unwrap_or_else(|| {
        "\\id TIT\n\\c 1\n\\p\n\\v 1 Paulus, hamba Allah dan rasul Yesus Kristus.\n".to_owned()
    });
    let obs = body.obs_text.clone().unwrap_or_else(|| {
        "# 1. Penciptaan\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nPada mulanya Allah menciptakan langit dan bumi.\n\n_Sebuah cerita Alkitab dari: Kejadian 1-2_\n".to_owned()
    });
    let obs_tn = b"Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n1:1\tobs1\t\t\t\t0\tOBS note\n".as_slice();
    let obs_twl = b"Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n1:1\tobs2\tkeyterm\t\t1\trc://*/tw/dict/bible/kt/god\n".as_slice();
    let repos = [
        (
            format!("{lang}_tn"),
            "TSV Translation Notes",
            "parascriptural",
            "x-bcvnotes",
            "ingredients/TIT.tsv",
            tn,
        ),
        (
            format!("{lang}_twl"),
            "TSV Translation Words Links",
            "parascriptural",
            "x-bcvarticles",
            "ingredients/TIT.tsv",
            twl,
        ),
        (
            format!("{lang}_tw"),
            "Translation Words",
            "peripheral",
            "x-peripheralArticles",
            "ingredients/bible/kt/god.md",
            md,
        ),
        (
            format!("{lang}_ta"),
            "Translation Academy",
            "peripheral",
            "x-peripheralArticles",
            "ingredients/translate/intro/01.md",
            md,
        ),
        (
            format!("{lang}_ult"),
            "Aligned Bible",
            "scripture",
            "textTranslation",
            "ingredients/TIT.usfm",
            literal.as_bytes(),
        ),
        (
            format!("{lang}_obs"),
            "Open Bible Stories",
            "gloss",
            "textStories",
            "ingredients/content/01.md",
            obs.as_bytes(),
        ),
        (
            format!("{lang}_obs-tn"),
            "TSV OBS Translation Notes",
            "peripheral",
            "x-obsnotes",
            "ingredients/OBS.tsv",
            obs_tn,
        ),
        (
            format!("{lang}_obs-twl"),
            "TSV OBS Translation Words Links",
            "parascriptural",
            "x-bcvarticles",
            "ingredients/OBS.tsv",
            obs_twl,
        ),
    ];
    for (name, subject, flavor_type, flavor, ingredient_path, content) in repos {
        let meta = package_metadata(&body, &name, flavor_type, flavor, ingredient_path, content);
        let seed = tc_door43_fake::RepoSeed {
            owner: body.owner.clone(),
            name,
            subject: subject.to_owned(),
            language: lang.clone(),
            topics: vec!["tc-ready".to_owned()],
            private: false,
            commits: vec![tc_door43_fake::CommitSeed {
                message: format!("Release {}", body.tag),
                files: vec![
                    tc_door43_fake::SeedFile::regular("metadata.json", meta),
                    tc_door43_fake::SeedFile::regular(ingredient_path, content.to_vec()),
                ],
                tag: Some(body.tag.clone()),
                release: Some(tc_door43_fake::ReleaseKind::Published),
            }],
        };
        if let Err(error) = fake.add_repo(seed).await {
            return bad(error.to_string());
        }
    }
    axum::Json(json!({})).into_response()
}
