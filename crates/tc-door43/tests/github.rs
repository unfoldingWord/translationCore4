//! The GitHub releases client (J31) against the fake's GitHub: the listing, a verified
//! download, and every refusal, each leaving no file behind.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: a failed unwrap is a failed test"
)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use common::left_in;
use tc_door43::github::{Expected, GithubBases, GithubClient, GithubError};
use tc_door43::{DownloadTo, DownloadWatch, InternetSwitch};
use tc_door43_fake::github::{DigestSeed, GithubAssetSeed, GithubReleaseSeed, SizeSeed};
use tc_door43_fake::{FakeDoor43, Fault, FaultRule};

const OWNER: &str = "unfoldingWord";
const REPO: &str = "translationCore4";
const TAG: &str = "v4.2.0";
const NAME: &str = "translationCore4-4.2.0-linux-x64.zip";

fn bases(fake: &FakeDoor43) -> GithubBases {
    GithubBases::parse_single(&format!("{}/github", fake.url())).unwrap()
}

fn client_with(fake: &FakeDoor43, switch: InternetSwitch) -> GithubClient {
    GithubClient::new(bases(fake), switch, None).unwrap()
}

fn client(fake: &FakeDoor43) -> GithubClient {
    let switch = InternetSwitch::new();
    switch.turn_on();
    client_with(fake, switch)
}

/// Seeds one release holding `asset` and answers what a caller would expect of it: the
/// listed size and digest.
fn seed(fake: &FakeDoor43, asset: GithubAssetSeed) -> Expected {
    let facts = fake.set_github_releases(
        OWNER,
        REPO,
        vec![GithubReleaseSeed {
            tag: TAG.to_owned(),
            draft: false,
            prerelease: false,
            assets: vec![asset],
        }],
    );
    Expected {
        size: facts[0].size,
        sha256: hex32(&facts[0].sha256),
    }
}

fn hex32(hex: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    }
    out
}

async fn download(
    client: &GithubClient,
    folder: &std::path::Path,
    expect: Expected,
    watch: &dyn DownloadWatch,
) -> Result<tc_door43::github::VerifiedAsset, GithubError> {
    client
        .download_asset(
            OWNER,
            REPO,
            TAG,
            NAME,
            expect,
            DownloadTo::folder(folder).watched_by(watch),
        )
        .await
}

/// Counts what it hears and cancels once `cancel_after` bytes have arrived.
struct Watch {
    received: AtomicU64,
    cancel_after: Option<u64>,
    asked: AtomicBool,
}

impl Watch {
    fn new(cancel_after: Option<u64>) -> Self {
        Self {
            received: AtomicU64::new(0),
            cancel_after,
            asked: AtomicBool::new(false),
        }
    }
}

impl DownloadWatch for Watch {
    fn received(&self, received: u64, _announced: Option<u64>) {
        self.received.store(received, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.asked.store(true, Ordering::SeqCst);
        self.cancel_after
            .is_some_and(|after| self.received.load(Ordering::SeqCst) >= after)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_listing_reads_tags_assets_and_digests() {
    let fake = FakeDoor43::start().await.unwrap();
    let mut no_digest = GithubAssetSeed::new("b.zip", 5);
    no_digest.digest = DigestSeed::None;
    let facts = fake.set_github_releases(
        OWNER,
        REPO,
        vec![
            GithubReleaseSeed {
                tag: "v4.3.0-preview1".into(),
                draft: false,
                prerelease: true,
                assets: vec![GithubAssetSeed::new("a.zip", 10), no_digest],
            },
            GithubReleaseSeed {
                tag: TAG.into(),
                draft: true,
                prerelease: false,
                assets: Vec::new(),
            },
        ],
    );
    let releases = client(&fake).releases(OWNER, REPO).await.unwrap();
    assert_eq!(releases.len(), 2);
    assert_eq!(releases[0].tag, "v4.3.0-preview1");
    assert!(releases[0].prerelease && !releases[0].draft);
    assert!(releases[1].draft);
    let assets = &releases[0].assets;
    assert_eq!(assets[0].name, "a.zip");
    assert_eq!(assets[0].size, 10);
    assert!(assets[0].uploaded);
    assert_eq!(assets[0].sha256, Some(hex32(&facts[0].sha256)));
    assert_eq!(assets[1].sha256, None);
    let request = fake.requests().pop().unwrap();
    assert_eq!(
        request.path,
        "/github/repos/unfoldingWord/translationCore4/releases"
    );
    assert_eq!(request.query.as_deref(), Some("per_page=30"));
    assert_eq!(
        client(&fake).release_page(OWNER, REPO, TAG).as_str(),
        format!("{}/github/{OWNER}/{REPO}/releases/tag/{TAG}", fake.url())
    );
}

/// INV-APP-UPDATE-VERIFIED: a download whose size and SHA-256 match is kept under its asset
/// name, and nothing else is left in the folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_is_verified_and_kept_under_its_name() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let expect = seed(&fake, GithubAssetSeed::new(NAME, 300_000));
    let watch = Watch::new(None);
    let asset = download(&client(&fake), dl.path(), expect, &watch)
        .await
        .unwrap();
    assert_eq!(asset.size(), 300_000);
    assert_eq!(asset.sha256(), expect.sha256);
    assert_eq!(watch.received.load(Ordering::SeqCst), 300_000);
    let kept = asset.keep_as(NAME).unwrap();
    assert_eq!(kept.size(), 300_000);
    assert_eq!(kept.path(), dl.path().join(NAME));
    assert_eq!(
        std::fs::read(kept.path()).unwrap(),
        tc_door43_fake::github::asset_bytes(NAME, 300_000)
    );
    assert_eq!(left_in(dl.path()), vec![NAME.to_owned()]);
    // The download followed the redirect to the asset host.
    let paths: Vec<String> = fake.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(
        paths,
        [
            format!("/github/{OWNER}/{REPO}/releases/download/{TAG}/{NAME}"),
            format!("/github/_assets/{OWNER}/{REPO}/{TAG}/{NAME}"),
        ]
    );
}

/// INV-APP-UPDATE-VERIFIED: a digest or a size that differs from the listing's is refused,
/// and the file is removed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_digest_or_size_is_refused_and_the_file_removed() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let client = client(&fake);
    let watch = Watch::new(None);

    // The listing's digest is of other bytes.
    let mut wrong_digest = GithubAssetSeed::new(NAME, 1000);
    wrong_digest.digest = DigestSeed::Wrong;
    let mut expect = seed(&fake, wrong_digest);
    expect.sha256 = hex32(&"00".repeat(32));
    let refused = download(&client, dl.path(), expect, &watch).await;
    assert!(matches!(refused, Err(GithubError::Mismatch)), "{refused:?}");
    assert_eq!(left_in(dl.path()), Vec::<String>::new());

    // The listing says one byte more than is served.
    let mut wrong_size = GithubAssetSeed::new(NAME, 1000);
    wrong_size.size = SizeSeed::Wrong;
    let mut expect = seed(&fake, wrong_size);
    expect.size += 1;
    let refused = download(&client, dl.path(), expect, &watch).await;
    assert!(matches!(refused, Err(GithubError::Mismatch)), "{refused:?}");
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

/// A stream longer than the listed size stops at once: by its `Content-Length` before a file
/// is made, or, with none announced, at the first byte past the size.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_longer_than_listed_stops_at_once() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let client = client(&fake);
    let watch = Watch::new(None);
    let mut expect = seed(&fake, GithubAssetSeed::new(NAME, 200_000));
    expect.size = 100;
    let refused = download(&client, dl.path(), expect, &watch).await;
    assert!(matches!(refused, Err(GithubError::Mismatch)), "{refused:?}");
    assert_eq!(watch.received.load(Ordering::SeqCst), 0);
    assert_eq!(left_in(dl.path()), Vec::<String>::new());

    fake.inject(FaultRule::once(
        "GET",
        "/github/_assets/",
        Fault::NoContentLength,
    ));
    let refused = download(&client, dl.path(), expect, &watch).await;
    assert!(matches!(refused, Err(GithubError::Mismatch)), "{refused:?}");
    assert!(watch.received.load(Ordering::SeqCst) <= 100);
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_broken_off_download_is_interrupted_and_leaves_no_file() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let expect = seed(&fake, GithubAssetSeed::new(NAME, 300_000));
    fake.inject(FaultRule::once(
        "GET",
        "/github/_assets/",
        Fault::BreakOff { after: 100_000 },
    ));
    let refused = download(&client(&fake), dl.path(), expect, &Watch::new(None)).await;
    assert!(
        matches!(refused, Err(GithubError::Interrupted { .. })),
        "{refused:?}"
    );
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rate_limits_and_server_errors_are_told_apart() {
    let fake = FakeDoor43::start().await.unwrap();
    let client = client(&fake);
    let path = "/github/repos/";
    fake.inject(FaultRule::once(
        "GET",
        path,
        Fault::RateLimited {
            retry_after_secs: 60,
        },
    ));
    let refused = client.releases(OWNER, REPO).await;
    assert!(
        matches!(refused, Err(GithubError::RateLimited)),
        "{refused:?}"
    );

    let forbidden = |remaining: &str| Fault::Raw {
        status: 403,
        headers: vec![("x-ratelimit-remaining".into(), remaining.into())],
        body: b"{}".to_vec(),
    };
    fake.inject(FaultRule::once("GET", path, forbidden("0")));
    let refused = client.releases(OWNER, REPO).await;
    assert!(
        matches!(refused, Err(GithubError::RateLimited)),
        "{refused:?}"
    );
    fake.inject(FaultRule::once("GET", path, forbidden("12")));
    let refused = client.releases(OWNER, REPO).await;
    assert!(
        matches!(refused, Err(GithubError::Status { status: 403 })),
        "{refused:?}"
    );

    fake.inject(FaultRule::once(
        "GET",
        path,
        Fault::Status {
            status: 500,
            message: "boom".into(),
        },
    ));
    let refused = client.releases(OWNER, REPO).await;
    assert!(
        matches!(refused, Err(GithubError::Status { status: 500 })),
        "{refused:?}"
    );

    let dl = tempfile::tempdir().unwrap();
    let expect = seed(&fake, GithubAssetSeed::new(NAME, 10));
    fake.inject(FaultRule::once(
        "GET",
        "/github/unfoldingWord/",
        Fault::Status {
            status: 404,
            message: "gone".into(),
        },
    ));
    let refused = download(&client, dl.path(), expect, &Watch::new(None)).await;
    assert!(
        matches!(refused, Err(GithubError::Status { status: 404 })),
        "{refused:?}"
    );
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreadable_listing_is_refused() {
    let fake = FakeDoor43::start().await.unwrap();
    fake.inject(FaultRule::once(
        "GET",
        "/github/repos/",
        Fault::Raw {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: b"{\"not\": \"a list\"}".to_vec(),
        },
    ));
    let refused = client(&fake).releases(OWNER, REPO).await;
    assert!(
        matches!(refused, Err(GithubError::Unreadable { .. })),
        "{refused:?}"
    );
}

/// P5: nothing is sent while the internet switch is off.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_sent_while_the_switch_is_off() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let expect = seed(&fake, GithubAssetSeed::new(NAME, 10));
    let client = client_with(&fake, InternetSwitch::new());
    let refused = client.releases(OWNER, REPO).await;
    assert!(matches!(refused, Err(GithubError::Offline)), "{refused:?}");
    let refused = download(&client, dl.path(), expect, &Watch::new(None)).await;
    assert!(matches!(refused, Err(GithubError::Offline)), "{refused:?}");
    assert!(fake.requests().is_empty(), "{:?}", fake.requests());
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

/// The switch turned off mid-download ends it as offline, and nothing is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_switch_off_mid_download_ends_it() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let mut slow = GithubAssetSeed::new(NAME, 4 << 20);
    slow.pace = Some(std::time::Duration::from_millis(20));
    let expect = seed(&fake, slow);
    let switch = InternetSwitch::new();
    switch.turn_on();
    let client = client_with(&fake, switch.clone());
    let watch = Watch::new(None);
    let running = download(&client, dl.path(), expect, &watch);
    let stop = async {
        while watch.received.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        switch.turn_off();
    };
    let (refused, ()) = tokio::join!(running, stop);
    assert!(matches!(refused, Err(GithubError::Offline)), "{refused:?}");
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

/// A cancelled download ends as cancelled and leaves no file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancelled_download_leaves_no_file() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let mut slow = GithubAssetSeed::new(NAME, 4 << 20);
    slow.pace = Some(std::time::Duration::from_millis(5));
    let expect = seed(&fake, slow);
    let watch = Watch::new(Some(1));
    let refused = download(&client(&fake), dl.path(), expect, &watch).await;
    assert!(
        matches!(refused, Err(GithubError::Cancelled)),
        "{refused:?}"
    );
    assert!(watch.asked.load(Ordering::SeqCst));
    assert!(watch.received.load(Ordering::SeqCst) < 4 << 20);
    assert_eq!(left_in(dl.path()), Vec::<String>::new());
}

/// `keep_as` takes one file name; anything else removes the file and is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keep_as_refuses_a_name_that_is_not_one_file_name() {
    let fake = FakeDoor43::start().await.unwrap();
    let dl = tempfile::tempdir().unwrap();
    let expect = seed(&fake, GithubAssetSeed::new(NAME, 10));
    let client = client(&fake);
    for bad in ["", ".", "..", "../x.zip", "a/b.zip", "a\\b.zip", "c:x.zip"] {
        let asset = download(&client, dl.path(), expect, &Watch::new(None))
            .await
            .unwrap();
        let refused = asset.keep_as(bad);
        assert!(matches!(refused, Err(GithubError::Disk { .. })), "{bad:?}");
        assert_eq!(left_in(dl.path()), Vec::<String>::new(), "{bad:?}");
    }
}
