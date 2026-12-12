//! The Leptos UI of the tC4 rebuild.
//!
//! [`ds`] is tC4's design system (`src/ds` in translationCore 4): one Leptos component per
//! React component, with the same name, the same props and the same DOM (elements, `data-*`
//! hooks, inline styles, ARIA attributes, test ids), so tC4's own CSS in `assets/` applies
//! unchanged. The `gallery` feature adds the page that draws every case of
//! `parity/ds-gallery/gallery-spec.json` for browsing and behavior checks.
//!
//! [`i18n`] is tC4's locale registry, `t()`, and the message catalogs in `assets/i18n`.
//!
//! [`app`] is the application's runtime: the API client, the event stream, the query cache and
//! the server state. Its decisions are pure and tested on the host; its browser glue is behind
//! the `app` feature. `views` (with `app`) are tC4's views, drawn over `use_app()`.
//!
//! The components only run in a browser, so they compile for `wasm32` only. The pure parts
//! (inline-style building, keyword enums, layout arithmetic, string rules, keyed lists, the
//! locale registry) compile everywhere and are tested on the host.

#[macro_use]
pub mod css;
pub mod app;
pub mod attrs;
pub mod geometry;
pub mod i18n;
pub mod keyed;
pub mod quotation;
pub mod roving;
pub mod scrim;
pub mod tab_form;
pub mod text;
pub mod tokens;

#[cfg(target_arch = "wasm32")]
pub mod ds;

/// The design system's part that needs no browser: how a scripture text reads. The components
/// compile for `wasm32` only; this compiles everywhere, so its rules are tested on the host.
#[cfg(not(target_arch = "wasm32"))]
pub mod ds {
    #[path = "translation/look.rs"]
    mod look;
    pub use look::{
        Original, PhraseDir, ScriptureLook, ScriptureStep, ScriptureTone, first_with_letters,
        scripture_family_plain, scripture_plain_css,
    };
}

#[cfg(all(target_arch = "wasm32", feature = "gallery"))]
pub mod gallery;

#[cfg(all(target_arch = "wasm32", feature = "app"))]
pub mod views;
