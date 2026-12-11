//! The client against the local fake BT Servant (`tc-bts-fake`). Nothing here touches the
//! network. The time limits run on tokio's paused clock, which the fake's waits share.

// The helpers sit outside `#[test]` functions, where clippy.toml already allows expect.
#![allow(
    clippy::expect_used,
    reason = "test code: a failed expect is a failed test"
)]

use std::time::Duration;

use serde_json::{Value, json};
use tc_bts::{
    Ask, AskState, AskStream, Bts, BtsClient, BtsError, BtsKey, BtsUserId, BusyCause, Failure,
    History, Pair, Place, Question, StreamEvent,
};
use tc_bts_fake::{FAKE_KEY, FakeBts, Reply, Step, frame};
use tc_core::{BookId, ChapterNo, VerseNo};
use tc_door43::InternetSwitch;

fn client(fake: &FakeBts, key: &str, internet: &InternetSwitch) -> BtsClient {
    BtsClient::new(
        fake.url().parse().expect("the fake's url"),
        BtsKey::new(key).expect("a key"),
        BtsUserId::from_installation_secret(&[9; 32]),
        internet.clone(),
    )
    .expect("a client")
}

fn on() -> InternetSwitch {
    let internet = InternetSwitch::new();
    internet.turn_on();
    internet
}

fn titus(question: &str, history: History) -> Ask {
    Ask {
        place: Place::Verse {
            book: "TIT".parse::<BookId>().expect("Titus"),
            chapter: ChapterNo::new(1).expect("1"),
            verse: VerseNo::new(3).expect("3"),
        },
        question: Question::new(question).expect("a question"),
        history,
    }
}

/// Every event until the end, and the failure that ended it, if one did.
async fn read_all(mut stream: AskStream) -> (Vec<StreamEvent>, Option<Failure>) {
    let mut events = Vec::new();
    while let Some(next) = stream.next().await {
        match next {
            Ok(event) => events.push(event),
            Err(failure) => {
                assert!(stream.next().await.is_none(), "nothing follows a failure");
                return (events, Some(failure));
            }
        }
    }
    (events, None)
}

async fn answer_to(fake: &FakeBts, reply: Reply) -> (Vec<StreamEvent>, Option<Failure>) {
    fake.reply(reply);
    let stream = client(fake, FAKE_KEY, &on())
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect("the stream starts");
    read_all(stream).await
}

async fn refusal(fake: &FakeBts, reply: Reply) -> BtsError {
    fake.reply(reply);
    client(fake, FAKE_KEY, &on())
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect_err("refused")
}

fn sent_body(fake: &FakeBts) -> Value {
    let heard = fake.heard();
    assert_eq!(heard.len(), 1, "one request");
    serde_json::from_str(&heard[0].body).expect("a JSON body")
}

fn piece(text: &str) -> StreamEvent {
    StreamEvent::Piece(text.to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_streamed_answer_arrives_in_pieces_and_completes() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(&fake, Reply::answer("Paul writes.")).await;
    assert_eq!(failure, None);
    assert_eq!(
        events,
        [
            StreamEvent::Working {
                status: "status_processing".into()
            },
            StreamEvent::Working {
                status: "status_preparing".into()
            },
            piece("Paul w"),
            piece("rites."),
            StreamEvent::Complete("Paul writes.".into()),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn inv_bts_needs_internet_the_fake_hears_nothing_while_off() {
    let fake = FakeBts::start().await.expect("the fake");
    let off = InternetSwitch::new();
    let refused = client(&fake, FAKE_KEY, &off)
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect_err("refused while off");
    assert_eq!(refused, BtsError::Offline);
    assert!(
        fake.heard().is_empty(),
        "INV-BTS-NEEDS-INTERNET: the fake heard {:?}",
        fake.heard()
    );
}

#[tokio::test(start_paused = true)]
async fn the_switch_turned_off_ends_the_answer_at_the_next_frame_with_what_arrived() {
    let fake = FakeBts::start().await.expect("the fake");
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Paul")),
        Step::Wait(Duration::from_secs(20)),
        Step::Frame(frame::keepalive()),
        Step::Frame(frame::complete("Paul writes.", true)),
    ]));
    let internet = on();
    let mut stream = client(&fake, FAKE_KEY, &internet)
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect("the stream starts");
    assert_eq!(stream.next().await, Some(Ok(piece("Paul"))));
    internet.turn_off();
    let (events, failure) = read_all(stream).await;
    assert!(events.is_empty());
    assert_eq!(
        failure,
        Some(Failure {
            so_far: "Paul".into(),
            error: BtsError::Offline
        })
    );
}

#[tokio::test(start_paused = true)]
async fn inv_bts_sends_no_project_text_the_body_has_only_the_six_fields() {
    let fake = FakeBts::start().await.expect("the fake");
    let history = History::from_finished([Pair {
        question: "Titus 1:2\n\nWhat is hope?".into(),
        answer: "Hope is waiting.".into(),
    }]);
    answer_to_ask(&fake, titus("Who is speaking?", history)).await;
    assert_eq!(
        sent_body(&fake),
        json!({
            "user_id": BtsUserId::from_installation_secret(&[9; 32]).as_str(),
            "message": "Titus 1:3\n\nWho is speaking?",
            "message_type": "text",
            "history": [{
                "user_message": "Titus 1:2\n\nWhat is hope?",
                "assistant_response": "Hope is waiting."
            }],
            "suppress_memory": true,
            "suppress_welcome": true,
        }),
        "INV-BTS-SENDS-NO-PROJECT-TEXT: the body holds exactly the six fields"
    );
}

async fn answer_to_ask(fake: &FakeBts, ask: Ask) {
    let stream = client(fake, FAKE_KEY, &on())
        .ask(ask)
        .await
        .expect("the stream starts");
    let (_, failure) = read_all(stream).await;
    assert_eq!(failure, None);
}

#[tokio::test(start_paused = true)]
async fn inv_bts_history_always_sent() {
    let fake = FakeBts::start().await.expect("the fake");
    answer_to_ask(&fake, titus("Who is speaking?", History::empty())).await;
    assert_eq!(
        sent_body(&fake)["history"],
        json!([]),
        "INV-BTS-HISTORY-ALWAYS-SENT: an empty history is sent as []"
    );
}

#[tokio::test(start_paused = true)]
async fn inv_bts_memory_off() {
    let fake = FakeBts::start().await.expect("the fake");
    answer_to_ask(&fake, titus("Who is speaking?", History::empty())).await;
    let body = sent_body(&fake);
    assert_eq!(body["suppress_memory"], json!(true), "INV-BTS-MEMORY-OFF");
    assert_eq!(body["suppress_welcome"], json!(true));
}

#[tokio::test(start_paused = true)]
async fn inv_bts_place_leads_the_message_for_a_question_that_starts_with_hash_or_at() {
    for question in ["#notes Who?", "@es Who?"] {
        let fake = FakeBts::start().await.expect("the fake");
        answer_to_ask(&fake, titus(question, History::empty())).await;
        let message = sent_body(&fake)["message"]
            .as_str()
            .expect("a message")
            .to_owned();
        assert!(
            message.starts_with('T'),
            "INV-BTS-PLACE-LEADS-THE-MESSAGE: {message:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn inv_bts_key_stays_in_the_client_it_is_only_the_bearer() {
    let fake = FakeBts::start().await.expect("the fake");
    answer_to_ask(&fake, titus("Who is speaking?", History::empty())).await;
    let heard = &fake.heard()[0];
    assert_eq!(
        heard.authorization.as_deref(),
        Some(format!("Bearer {FAKE_KEY}").as_str())
    );
    assert!(
        !heard.body.contains(FAKE_KEY) && !heard.other_headers.contains(FAKE_KEY),
        "INV-BTS-KEY-STAYS-IN-THE-CLIENT: the key is outside the Authorization header"
    );
}

#[tokio::test(start_paused = true)]
async fn inv_bts_tool_data_is_dropped() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::tool_use()),
            Step::Frame(frame::progress("Paul")),
            Step::Frame(frame::tool_result()),
            Step::Frame(json!({ "type": "something_new", "text": "UNKNOWN" })),
            Step::Frame(frame::complete("Paul", false)),
        ]),
    )
    .await;
    assert_eq!(failure, None);
    assert_eq!(
        events,
        [piece("Paul"), StreamEvent::Complete("Paul".into())],
        "INV-BTS-TOOL-DATA-IS-DROPPED"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refused_key_is_key_refused() {
    let fake = FakeBts::start().await.expect("the fake");
    let refused = client(&fake, "some-other-key", &on())
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect_err("refused");
    assert_eq!(refused, BtsError::KeyRefused);
}

#[tokio::test(start_paused = true)]
async fn each_busy_refusal_is_busy_with_its_cause_and_wait() {
    for (code, cause) in [
        ("RATE_LIMIT_EXCEEDED", BusyCause::RateLimit),
        ("QUEUE_DEPTH_EXCEEDED", BusyCause::QueueDepth),
        ("QUEUE_BYTES_EXCEEDED", BusyCause::QueueBytes),
    ] {
        let fake = FakeBts::start().await.expect("the fake");
        let refused = refusal(
            &fake,
            Reply::Refuse {
                status: 429,
                body: json!({ "error": "Too many", "code": code }),
                retry_after: Some(12),
            },
        )
        .await;
        assert_eq!(
            refused,
            BtsError::Busy {
                retry_after: Some(Duration::from_secs(12)),
                cause
            }
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_bad_request_is_refused_and_a_server_failure_is_server() {
    let fake = FakeBts::start().await.expect("the fake");
    let refused = refusal(
        &fake,
        Reply::refuse(400, json!({ "error": "history is not valid" })),
    )
    .await;
    assert_eq!(
        refused,
        BtsError::Refused {
            status: 400,
            reason: "history is not valid".into()
        }
    );
    for status in [500, 503] {
        let refused = refusal(&fake, Reply::refuse(status, json!({ "error": "down" }))).await;
        assert_eq!(refused, BtsError::Server { status });
    }
}

#[tokio::test(start_paused = true)]
async fn an_error_frame_fails_with_the_text_so_far() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::progress("Paul")),
            Step::Frame(frame::error()),
        ]),
    )
    .await;
    assert_eq!(events, [piece("Paul")]);
    assert_eq!(
        failure,
        Some(Failure {
            so_far: "Paul".into(),
            error: BtsError::Failed
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_complete_without_its_history_entry_keeps_the_pieces() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::progress("Paul ")),
            Step::Frame(frame::progress("writes.")),
            Step::Frame(frame::complete("ignored", false)),
        ]),
    )
    .await;
    assert_eq!(failure, None);
    assert_eq!(
        events.last(),
        Some(&StreamEvent::Complete("Paul writes.".into()))
    );
}

#[tokio::test(start_paused = true)]
async fn a_stream_that_closes_before_complete_is_dropped() {
    let fake = FakeBts::start().await.expect("the fake");
    let (_, failure) = answer_to(
        &fake,
        Reply::Stream(vec![Step::Frame(frame::progress("Paul"))]),
    )
    .await;
    assert_eq!(
        failure,
        Some(Failure {
            so_far: "Paul".into(),
            error: BtsError::Dropped
        }),
        "INV-BTS-ANSWER-IS-WHOLE-OR-MARKED"
    );
}

#[tokio::test(start_paused = true)]
async fn no_response_within_30_seconds_is_dropped() {
    let fake = FakeBts::start().await.expect("the fake");
    let refused = refusal(&fake, Reply::Silent).await;
    assert_eq!(refused, BtsError::Dropped);
}

#[tokio::test(start_paused = true)]
async fn silence_for_75_seconds_after_a_frame_is_dropped_and_keepalives_hold_it_open() {
    let fake = FakeBts::start().await.expect("the fake");
    let wait = |s| Step::Wait(Duration::from_secs(s));
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::progress("Paul")),
            wait(70),
            Step::Frame(frame::keepalive()),
            wait(70),
            Step::Frame(frame::progress(" writes")),
            wait(76),
            Step::Frame(frame::complete("too late", true)),
        ]),
    )
    .await;
    assert_eq!(events, [piece("Paul"), piece(" writes")]);
    assert_eq!(
        failure,
        Some(Failure {
            so_far: "Paul writes".into(),
            error: BtsError::Dropped
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_queued_question_waits_through_a_long_silence_for_its_answer() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::status("status_queued")),
            Step::Wait(Duration::from_secs(200)),
            Step::Frame(frame::progress("Paul")),
            Step::Frame(frame::complete("Paul", true)),
        ]),
    )
    .await;
    assert_eq!(failure, None);
    assert_eq!(
        events,
        [
            StreamEvent::Queued,
            piece("Paul"),
            StreamEvent::Complete("Paul".into())
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_queued_question_is_dropped_300_seconds_after_the_send() {
    let fake = FakeBts::start().await.expect("the fake");
    let (events, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::status("status_queued")),
            Step::Wait(Duration::from_secs(301)),
            Step::Frame(frame::complete("too late", true)),
        ]),
    )
    .await;
    assert_eq!(events, [StreamEvent::Queued]);
    assert_eq!(failure.map(|f| f.error), Some(BtsError::Dropped));
}

#[tokio::test(start_paused = true)]
async fn a_line_that_is_not_json_is_malformed() {
    let fake = FakeBts::start().await.expect("the fake");
    let (_, failure) = answer_to(
        &fake,
        Reply::Stream(vec![
            Step::Frame(frame::progress("Paul")),
            Step::Line("data: {not json".into()),
            Step::Frame(frame::complete("Paul", true)),
        ]),
    )
    .await;
    assert_eq!(
        failure,
        Some(Failure {
            so_far: "Paul".into(),
            error: BtsError::Malformed
        })
    );
}

#[tokio::test(start_paused = true)]
async fn an_answer_larger_than_256_kb_is_too_large() {
    let fake = FakeBts::start().await.expect("the fake");
    let chunk = "a".repeat(64 * 1024);
    let mut steps: Vec<Step> = (0..5)
        .map(|_| Step::Frame(frame::progress(&chunk)))
        .collect();
    steps.push(Step::Frame(frame::complete("a", true)));
    let (events, failure) = answer_to(&fake, Reply::Stream(steps)).await;
    assert_eq!(events.len(), 4);
    assert_eq!(failure.map(|f| f.error), Some(BtsError::TooLarge));
}

#[tokio::test(start_paused = true)]
async fn the_person_stops_and_keeps_the_text_so_far() {
    let fake = FakeBts::start().await.expect("the fake");
    fake.reply(Reply::Stream(vec![
        Step::Frame(frame::progress("Paul")),
        Step::Wait(Duration::from_secs(10)),
        Step::Frame(frame::complete("Paul writes.", true)),
    ]));
    let mut stream = client(&fake, FAKE_KEY, &on())
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect("the stream starts");
    assert_eq!(stream.next().await, Some(Ok(piece("Paul"))));
    assert_eq!(
        stream.stop(),
        AskState::Stopped {
            so_far: "Paul".into()
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_build_without_the_key_is_not_set_up_and_sends_nothing() {
    let fake = FakeBts::start().await.expect("the fake");
    let refused = Bts::NotSetUp
        .ask(titus("Who is speaking?", History::empty()))
        .await
        .expect_err("not set up");
    assert_eq!(refused, BtsError::NotSetUp);
    assert!(fake.heard().is_empty());
    assert_eq!(BtsKey::new("  "), None, "a blank build key is no key");
}
