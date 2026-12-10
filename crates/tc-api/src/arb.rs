//! Strategies for the tc-core types inside wire types, which have no `Arbitrary` of their
//! own.

use proptest::prelude::*;
use tc_core::BookId;

pub fn book() -> impl Strategy<Value = BookId> {
    proptest::sample::select(&BookId::ALL[..])
}

/// Any value, from a strategy that is one pointer wide. A derived strategy holds the strategy
/// of every variant and field by value, and the one for every error the API can answer
/// (`any::<ApiError>()`) runs on a test thread's small stack: a field that brings a tree of
/// its own goes in a box.
pub fn boxed<T: Arbitrary + 'static>() -> BoxedStrategy<T> {
    any::<T>().boxed()
}

/// A few values. The helps and the source panes nest lists four deep (a chapter's notes, each
/// note's panes, each pane's lit verses, their tokens), and proptest's default of up to 100 at
/// each level makes millions of values for one case.
pub fn few<T: Arbitrary>() -> impl Strategy<Value = Vec<T>> {
    proptest::collection::vec(any::<T>(), 0..3)
}

/// At least one value, and at most a few.
pub fn some_few<T: Arbitrary>() -> impl Strategy<Value = Vec<T>> {
    proptest::collection::vec(any::<T>(), 1..4)
}

/// A few lists of a few values.
pub fn few_lists<T: Arbitrary>() -> impl Strategy<Value = Vec<Vec<T>>> {
    proptest::collection::vec(few::<T>(), 0..3)
}

/// No list, or a few values.
pub fn maybe_few<T: Arbitrary>() -> impl Strategy<Value = Option<Vec<T>>> {
    proptest::option::of(few::<T>())
}

/// A valid release version (`app_update::ReleaseVersion`): three numbers, a pre-release part of
/// numeric and alphanumeric identifiers or none, and build metadata or none.
#[expect(clippy::unreachable, reason = "the patterns are literals that compile")]
pub fn release_version() -> impl Strategy<Value = crate::app_update::ReleaseVersion> {
    let alnum = proptest::string::string_regex("[A-Za-z-][0-9A-Za-z-]{0,6}")
        .unwrap_or_else(|_| unreachable!("a valid regex"));
    let id = prop_oneof![(0u64..200).prop_map(|n| n.to_string()), alnum];
    let build = proptest::string::string_regex("[0-9A-Za-z-]{1,5}")
        .unwrap_or_else(|_| unreachable!("a valid regex"));
    (
        0u64..20,
        0u64..20,
        0u64..20,
        proptest::collection::vec(id, 0..3),
        proptest::option::of(proptest::collection::vec(build, 1..3)),
    )
        .prop_filter_map("a valid version", |(major, minor, patch, pre, build)| {
            let mut text = format!("{major}.{minor}.{patch}");
            if !pre.is_empty() {
                text.push('-');
                text.push_str(&pre.join("."));
            }
            if let Some(build) = build {
                text.push('+');
                text.push_str(&build.join("."));
            }
            crate::app_update::ReleaseVersion::parse(&text).ok()
        })
}
