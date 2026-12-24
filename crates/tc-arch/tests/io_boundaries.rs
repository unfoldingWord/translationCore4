//! INV-PURE-CRATES-DO-NO-IO, INV-ATOMIC-WRITES, INV-ONE-PARSER-OWNER, INV-ONE-JOB-ONE-OWNER and
//! INV-LOCAL-SERVER-IS-CLOSED, by scanning the product source of every crate.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is a failed test"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const PURE: &[&str] = &[
    "tc-core",
    "tc-usfm",
    "tc-versification",
    "tc-helps",
    "tc-journal",
    "tc-check",
    "tc-align",
    "tc-obs",
    "tc-export",
    "tc-api",
];

fn crate_dirs() -> Vec<(String, PathBuf)> {
    common::members()
        .into_iter()
        .map(|m| (m.name, m.manifest.parent().unwrap().to_path_buf()))
        .collect()
}

#[test]
fn pure_crates_do_no_io() {
    let mut problems = Vec::new();
    for (name, dir) in crate_dirs()
        .iter()
        .filter(|(n, _)| PURE.contains(&n.as_str()))
    {
        for file in common::product_sources(dir) {
            let text = std::fs::read_to_string(&file).unwrap();
            for f in tc_arch::scan_io(&common::rel(&file), &text) {
                problems.push(format!(
                    "INV-PURE-CRATES-DO-NO-IO: {}:{} {} ({name} is pure logic)",
                    f.path, f.line, f.what
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn only_listed_files_write_files() {
    let allowed: BTreeMap<String, String> = common::allow_lines("fs_writes.txt")
        .into_iter()
        .map(|l| (l[0].clone(), l.get(1).cloned().unwrap_or_default()))
        .collect();
    assert!(
        allowed.values().all(|r| !r.trim().is_empty()),
        "every allowed file names its reason"
    );
    let mut writers = BTreeSet::new();
    let mut problems = Vec::new();
    for (name, dir) in crate_dirs() {
        if name == "tc-arch" {
            continue;
        }
        for file in common::product_sources(&dir) {
            let text = std::fs::read_to_string(&file).unwrap();
            let path = common::rel(&file);
            let found = tc_arch::scan_writes(&path, &text);
            if found.is_empty() {
                continue;
            }
            writers.insert(path.clone());
            if !allowed.contains_key(&path) {
                for f in found {
                    problems.push(format!(
                        "INV-ATOMIC-WRITES: {}:{} {}; write project files through tc_store::atomic, or list the file with its reason in crates/tc-arch/allow/fs_writes.txt",
                        f.path, f.line, f.what
                    ));
                }
            }
        }
    }
    for path in allowed.keys().filter(|p| !writers.contains(*p)) {
        problems.push(format!("INV-ATOMIC-WRITES: stale entry in crates/tc-arch/allow/fs_writes.txt: {path} writes no file any more"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn low_level_types_stay_in_their_owning_crate() {
    let dirs = crate_dirs();
    let mut problems = Vec::new();
    for rule in common::allow_lines("imports.txt") {
        let [root, items, owner, readers, why] = &rule[..] else {
            panic!(
                "crates/tc-arch/allow/imports.txt: a rule needs five tab-separated fields: {rule:?}"
            );
        };
        assert!(
            !why.trim().is_empty(),
            "the rule for {root} names its reason"
        );
        let items: Vec<&str> = items.split(',').map(str::trim).collect();
        let readers: Vec<&str> = if readers == "-" {
            Vec::new()
        } else {
            readers.split(',').map(str::trim).collect()
        };
        let mut used_by = BTreeSet::new();
        for (name, dir) in &dirs {
            if name == owner || name == "tc-arch" {
                continue;
            }
            for file in common::product_sources(dir) {
                let text = std::fs::read_to_string(&file).unwrap();
                let path = common::rel(&file);
                let found = if items == ["*"] {
                    let (parent, module) = root.rsplit_once("::").unwrap();
                    tc_arch::scan_names(&path, &text, parent, &[module])
                } else {
                    tc_arch::scan_names(&path, &text, root, &items)
                };
                if found.is_empty() {
                    continue;
                }
                if let Some(reader) = readers.iter().find(|r| **r == name.as_str() || **r == path) {
                    used_by.insert(reader.to_string());
                    continue;
                }
                for f in found {
                    problems.push(format!(
                        "INV-ONE-PARSER-OWNER: {}:{} {}; {root} belongs to {owner}, call its functions instead",
                        f.path, f.line, f.what
                    ));
                }
            }
        }
        for reader in readers.iter().filter(|r| !used_by.contains(**r)) {
            problems.push(format!("INV-ONE-PARSER-OWNER: stale reader in crates/tc-arch/allow/imports.txt: {reader} no longer uses {root}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn each_job_has_one_owner() {
    // Recovery also runs in the shell and the page before WebAssembly is available.
    // The shipped scripts sit directly in these directories, apart from the tests and tools.
    let workspace = common::root();
    let scripts = [("shell", "cjs"), ("crates/tc-ui/app", "js")]
        .into_iter()
        .flat_map(|(dir, ext)| {
            std::fs::read_dir(workspace.join(dir))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(move |path| path.extension().is_some_and(|e| e == ext))
        });
    let sources: Vec<(String, String)> = crate_dirs()
        .iter()
        .filter(|(name, _)| name != "tc-arch")
        .flat_map(|(_, dir)| common::product_sources(dir))
        .chain(scripts)
        .map(|file| (common::rel(&file), std::fs::read_to_string(&file).unwrap()))
        .collect();
    let mut problems = Vec::new();
    for rule in common::allow_lines("owners.txt") {
        let [job, root, items, allowed, instead] = &rule[..] else {
            panic!(
                "crates/tc-arch/allow/owners.txt: a job needs five tab-separated fields: {rule:?}"
            );
        };
        let list = |field: &str| -> Vec<String> {
            if field == "-" {
                Vec::new()
            } else {
                field.split(',').map(|s| s.trim().to_owned()).collect()
            }
        };
        let (items, allowed) = (list(items), list(allowed));
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        let mut using = BTreeSet::new();
        for (path, text) in &sources {
            // Only raw tokens apply to scripts. Qualified names are Rust paths.
            if root != "-" && !path.ends_with(".rs") {
                continue;
            }
            // The scan is slow in a test build; most files hold none of the items.
            if !items.iter().any(|item| text.contains(item)) {
                continue;
            }
            let found = if root == "-" {
                tc_arch::scan_tokens(path, text, &items)
            } else {
                tc_arch::scan_names(path, text, root, &items)
            };
            if found.is_empty() {
                continue;
            }
            let by = allowed
                .iter()
                .find(|a| *a == path || (a.ends_with('/') && path.starts_with(a.as_str())));
            if let Some(by) = by {
                using.insert(by.clone());
                continue;
            }
            for f in found {
                problems.push(format!(
                    "INV-ONE-JOB-ONE-OWNER: {}:{} {} outside the allowed files for “{job}”. Reuse or extract the logic in {instead} (crates/tc-arch/allow/owners.txt)",
                    f.path, f.line, f.what
                ));
            }
        }
        for stale in allowed.iter().filter(|a| !using.contains(*a)) {
            problems.push(format!(
                "INV-ONE-JOB-ONE-OWNER: stale entry in crates/tc-arch/allow/owners.txt: {stale} no longer uses {}; take it off the line for: {job}",
                items.join(", ")
            ));
        }
        // The owner function carries the job's words, so a search for the job lands on it.
        let (function, file) = instead.split_once(" (").unwrap_or((instead, ""));
        let function = function.rsplit("::").next().unwrap_or_default();
        let file = file.trim_end_matches(')');
        let marker = format!("/// One owner: {job}");
        let marked = sources
            .iter()
            .find(|(path, _)| path == file)
            .is_some_and(|(_, text)| tc_arch::owner_is_marked(text, &marker, function));
        if !marked {
            problems.push(format!(
                "INV-ONE-JOB-ONE-OWNER: {function} in {file} needs the doc comment line `{marker}`, with the job's words as crates/tc-arch/allow/owners.txt has them"
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_route_is_behind_guard() {
    let dir = common::root().join("crates/tc-server/src");
    let mut problems = Vec::new();
    let mut routers = 0;
    for file in common::rust_files(&dir) {
        let text = std::fs::read_to_string(&file).unwrap();
        let path = common::rel(&file);
        routers += tc_arch::code_lines(&text)
            .iter()
            .filter(|(_, l)| l.contains("Router::new()"))
            .count();
        if path.ends_with("/lib.rs") {
            for f in tc_arch::scan_routes(&path, &text, "security::guard") {
                problems.push(format!(
                    "INV-LOCAL-SERVER-IS-CLOSED: {}:{} {}",
                    f.path, f.line, f.what
                ));
            }
        }
    }
    if routers != 1 {
        problems.push(format!("INV-LOCAL-SERVER-IS-CLOSED: crates/tc-server/src has {routers} Router::new() calls; only the guarded one may serve"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn account_state_changes_only_in_the_transition_function() {
    let root = common::root();
    let machine_rel = "crates/tc-app/src/account/machine.rs";
    let machine_path = root.join(machine_rel);
    assert!(
        machine_path.exists(),
        "INV-ACCOUNT-ONE-TRANSITION: {machine_rel} does not exist"
    );

    let machine_text = std::fs::read_to_string(&machine_path).unwrap();
    let mut problems = Vec::new();
    for f in tc_arch::scan_io(machine_rel, &machine_text) {
        problems.push(format!(
            "INV-ACCOUNT-ONE-TRANSITION: {}:{} {} (the account machine must be pure)",
            f.path, f.line, f.what
        ));
    }
    let machine_lines = tc_arch::code_lines(&machine_text);
    for (line, code) in &machine_lines {
        for forbidden in ["tokio", "Door43Client", "Mutex"] {
            if code.contains(forbidden) {
                problems.push(format!(
                    "INV-ACCOUNT-ONE-TRANSITION: {machine_rel}:{line} references {forbidden} (the account machine must be pure)"
                ));
            }
        }
        if code.contains("dyn Keychain")
            || code.contains("impl Keychain")
            || code.contains("Keychain::")
        {
            problems.push(format!(
                "INV-ACCOUNT-ONE-TRANSITION: {machine_rel}:{line} references Keychain trait (the account machine must be pure)"
            ));
        }
    }

    // `AccountMachine.state` must be private, and `apply(&mut self, ...)` its only `&mut self` method.
    let mut in_machine_struct = false;
    let mut struct_depth = 0i64;
    let mut saw_private_state = false;
    let mut in_machine_impl = false;
    let mut impl_depth = 0i64;
    let mut mut_methods = Vec::new();
    for (line, code) in &machine_lines {
        let trimmed = code.trim();
        let brace_delta = code
            .chars()
            .map(|c| match c {
                '{' => 1,
                '}' => -1,
                _ => 0,
            })
            .sum::<i64>();

        if trimmed.contains("struct AccountMachine") {
            in_machine_struct = true;
            struct_depth = 0;
        }
        if in_machine_struct {
            if trimmed.starts_with("state:") {
                saw_private_state = true;
            } else if trimmed.contains("state:") && trimmed.starts_with("pub") {
                problems.push(format!(
                    "INV-ACCOUNT-ONE-TRANSITION: {machine_rel}:{line} makes AccountMachine.state public"
                ));
            }
            struct_depth += brace_delta;
            if struct_depth <= 0 && code.contains('}') {
                in_machine_struct = false;
            }
        }

        if trimmed.starts_with("impl AccountMachine") {
            in_machine_impl = true;
            impl_depth = 0;
        }
        if in_machine_impl {
            if trimmed.contains("fn ") && trimmed.contains("&mut self") {
                mut_methods.push((*line, trimmed.to_owned()));
            }
            impl_depth += brace_delta;
            if impl_depth <= 0 && code.contains('}') {
                in_machine_impl = false;
            }
        }
    }
    if !saw_private_state {
        problems.push(format!(
            "INV-ACCOUNT-ONE-TRANSITION: {machine_rel} has no private `state:` field on AccountMachine"
        ));
    }
    if mut_methods.len() != 1 || !mut_methods[0].1.contains("fn apply(&mut self") {
        problems.push(format!(
            "INV-ACCOUNT-ONE-TRANSITION: {machine_rel} must have exactly one `&mut self` method (`fn apply`) on AccountMachine, found {mut_methods:?}"
        ));
    }

    let tc_app_dir = root.join("crates/tc-app");
    for file in common::product_sources(&tc_app_dir) {
        let rel = common::rel(&file);
        if rel == machine_rel {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (line, code) in tc_arch::code_lines(&text) {
            if code.contains("AccountState::") {
                problems.push(format!(
                    "INV-ACCOUNT-ONE-TRANSITION: {rel}:{line} accesses AccountState:: directly outside {machine_rel}"
                ));
            }
            if rel == "crates/tc-app/src/account.rs" {
                for removed in ["revision", "CancelToken", "SignIns"] {
                    if code.contains(removed) {
                        problems.push(format!(
                            "INV-ACCOUNT-ONE-TRANSITION: {rel}:{line} still contains `{removed}`"
                        ));
                    }
                }
            }
        }
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
