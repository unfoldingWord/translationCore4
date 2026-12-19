//! The runner for properties over tc-api's deeper types.

use proptest::strategy::Strategy;
use proptest::test_runner::{Config, TestCaseError, TestRunner};

/// Runs `cases` cases of a property on a thread with room for proptest's nested strategies,
/// whose debug-build frames overflow the default test stack for the deeper types (`ApiError`
/// overflowed it on Windows, issue #1215).
pub fn property<S: Strategy>(
    cases: u32,
    strategy: impl FnOnce() -> S + Send + 'static,
    check: impl Fn(S::Value) -> Result<(), TestCaseError> + Send + 'static,
) {
    let outcome = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let mut runner = TestRunner::new(Config {
                cases,
                failure_persistence: None,
                ..Config::default()
            });
            runner.run(&strategy(), check).map_err(|e| e.to_string())
        })
        .unwrap()
        .join()
        .unwrap();
    if let Err(failure) = outcome {
        panic!("{failure}");
    }
}
