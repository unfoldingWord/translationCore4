# BT Servant staging: the first question from tC4 (#1115, 2026-12-11)

Issue #1115 describes BT Servant's API as it was read in BTS's code
(`unfoldingWord/bt-servant-worker`, `develop`, 8c71679). Nobody had sent BTS a request from tC4
before. This file records the hand test the issue requires before its merge: one question,
sent to staging with the staging key and the internet switch on. It lists what differed from
that reading, and how `tc-bts-fake` was changed to match.

## How it was run

- **Machine:** the owner's Linux PC.
- **Code:** branch `claude/1115-tc-bts-df8464`, after `324a70c0`.
- **Command:** `set -a; . ~/.config/tc-bts.env; set +a; cargo run -p tc-bts --example hand_test`.
  The example is `crates/tc-bts/examples/hand_test.rs`.
- **Key:** compiled in from `TC_BTS_KEY_STAGING`. It was never printed. A search of the run's
  whole output found neither the key nor its first 12 characters.
- **The request:** `tc_door43::Http::post_json` sent it, with a `tc_door43::InternetSwitch`
  turned on. Its body is the one the client sends: the same six fields, pinned by
  `inv_bts_sends_no_project_text_the_body_has_only_the_six_fields`.
  - `user_id` is derived from a fixed test secret, not from an installation.
  - `message` is `"Titus 1:3\n\nWho is speaking in this verse?"`.
  - `history` is `[]`, and `suppress_memory` and `suppress_welcome` are `true`.
- **Reading the answer:** each line went through `tc_bts::machine::parse_line` and `step`, the
  parser and state machine the client uses.

BT Servant keeps this question and its answer under the test `user_id`, and logs both, as the
issue says it does for every question.

## What came back

- **`GET /health`:** `200`, `{"status":"healthy","version":"2.65.1"}`.
- **`POST /api/v1/chat/stream`:** `200`, `content-type: text/event-stream`,
  `cache-control: no-cache`, chunked.
- **The stream:** 175 frames in 15.5 seconds:
  - 3 `status`;
  - 1 `tool_use` and 1 `tool_result`;
  - 169 `progress`;
  - 1 `complete`.
- **Line format:** every frame was one `data: {json}` line followed by a blank line. There was
  no `event:` line and no other kind of line.
- **Reading:** every line was read. The state machine ended in `Done`.
  `history_entry.assistant_response` equals the `progress` pieces joined (1,347 bytes), and
  `responses` held that same text as its only entry.
- **No `keepalive`:** none came. The answer took less than the 30 seconds between keepalives.

## What differed from the reading

None of these changes what the client sends, or what it reads. The client ignores fields it
does not use, and drops tool frames whole.

| Reading in #1115 | Staging | Effect |
|---|---|---|
| A `status` frame holds `key` and `message`. The issue names the key `status_queued`. | The keys were `status_processing`, `status_executing_tools` and `status_preparing`. | None: each one reaches the caller as `StreamEvent::Working`. The fake now sends these keys, not the made-up `status_thinking`. |
| `complete.response` can hold `attachments` and `voice_audio_url`. | It held `responses`, `history_entry`, `history_length`, `input_language`, `response_language`, `voice_audio_url` and `voice_audio_base64`, and no `attachments`. | None: tC4 reads only `history_entry.assistant_response`. The fake's `complete` now has these fields. |
| `history_entry` is `{ user_message, assistant_response }`. | It also held `timestamp`. `user_message` was the message as it was sent: the place, a blank line, then the question. | None. The fake adds `timestamp`. |
| `tool_use` and `tool_result` hold raw tool input and output. | `tool_use` was `{ tool: "execute_code", input: { code } }`. `tool_result` was `{ tool, result: { result, logs, duration_ms } }`, about 7 KB. | None: both are dropped (INV-BTS-TOOL-DATA-IS-DROPPED). The fake's tool frames now have these shapes. |

## Not observed

This one question did not cover:
- a `keepalive` frame;
- `status_queued`;
- an `error` frame;
- any refusal (`403`, `429`, `400`, `5xx`).

The fake still serves these as BTS's code describes them.
