//! The behaviour of the app runtime's pure parts through the public API of tc-ui. One test
//! binary, so the crate and its dependencies link once.
#![cfg(not(target_arch = "wasm32"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is a failed test"
)]

mod app {
    mod account;
    mod app_update;
    mod buffer;
    mod burrito_books;
    mod cache;
    mod check_words;
    mod client;
    mod draft_machine;
    mod effects;
    mod exchange;
    mod feedback;
    mod fix;
    mod forms;
    mod home;
    mod indicator;
    mod internet;
    mod jobs;
    mod language;
    mod latest;
    mod lint;
    mod offer;
    mod outside;
    mod pane_download;
    mod print;
    pub mod property;
    mod recovery;
    mod review;
    mod save;
    pub mod save_kit;
    mod save_props;
    mod save_refresh;
    mod scripture_look;
    mod section;
    mod share;
    mod shell;
    mod shell_contract;
    mod sources;
    mod sse;
    mod story;
    mod submit;
    mod sync;
    mod translate;
    mod typed;
    mod understand;
    mod upgrades;
}
