//! The hand test of #1115: one question to BT Servant's staging API, the raw answer lines
//! printed and read by the crate's own frame parser and ask machine. Never run by the tests.
//! The key is compiled in from `TC_BTS_KEY_STAGING` and never printed:
//!
//! ```sh
//! set -a; . ~/.config/tc-bts.env; set +a
//! cargo run -p tc-bts --example hand_test
//! ```

use std::time::Duration;

use serde_json::json;
use tc_bts::machine::{AskEvent, AskState, parse_line, step};
use tc_bts::{BtsUserId, STAGING_API};
use tc_door43::{Http, HttpSpec, InternetSwitch, RedirectRule};
use url::Url;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(key) = option_env!("TC_BTS_KEY_STAGING").filter(|k| !k.trim().is_empty()) else {
        return Err("built without TC_BTS_KEY_STAGING".into());
    };
    let api = Url::parse(STAGING_API)?;
    let internet = InternetSwitch::new();
    internet.turn_on();
    let http = Http::with_finder(
        HttpSpec {
            user_agent: "tc-bts-hand-test",
            connect_timeout: Duration::from_secs(30),
            read_timeout: Duration::from_secs(300),
            redirects: RedirectRule {
                origins: Vec::new(),
                https_hosts: Vec::new(),
                max: 0,
            },
            origins: vec![api.clone()],
            loopback: false,
        },
        internet,
        tc_door43::system_proxy_finder(),
    )?;

    let health = http
        .get(api.join("health")?, "application/json", &[])
        .await?;
    println!("GET /health -> {}", health.status());
    println!(
        "{}",
        String::from_utf8_lossy(&health.body(64 * 1024).await?)
    );

    // The body the client sends, field for field (pinned by
    // `inv_bts_sends_no_project_text_the_body_has_only_the_six_fields`).
    let user = BtsUserId::from_installation_secret(b"tc4 hand test of #1115, 2026-12\0");
    let body = json!({
        "user_id": user.as_str(),
        "message": "Titus 1:3\n\nWho is speaking in this verse?",
        "message_type": "text",
        "history": [],
        "suppress_memory": true,
        "suppress_welcome": true,
    });
    let response = http
        .post_json(
            api.join("api/v1/chat/stream")?,
            key,
            "text/event-stream",
            &body,
        )
        .await?;
    println!("POST /api/v1/chat/stream -> {}", response.status());
    for name in ["content-type", "cache-control", "transfer-encoding"] {
        println!("  {name}: {:?}", response.header(name));
    }
    if response.status() != 200 {
        println!(
            "{}",
            String::from_utf8_lossy(&response.body(64 * 1024).await?)
        );
        return Ok(());
    }
    let started = tokio::time::Instant::now();
    let mut lines = response.lines(1024 * 1024);
    let mut state = AskState::Waiting;
    while let Some(line) = lines.next_line().await? {
        let at = started.elapsed().as_secs_f32();
        println!("[{at:6.1}s] {line}");
        match parse_line(&line) {
            Ok(None) => {}
            Ok(Some(frame)) => {
                let (next, told) = step(state, AskEvent::Frame(frame.clone()));
                println!("          -> {frame:?} => {told:?}");
                state = next;
            }
            Err(error) => println!("          -> NOT READ: {error}"),
        }
    }
    println!("end of stream; state: {state:?}");
    Ok(())
}
