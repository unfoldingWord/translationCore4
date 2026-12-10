# Release 4.1.2: the checks on the tag fe60a96f

Release issue #1154, "The record". translationCore 4.1.2 is a public patch release that follows
v4.1.1. It was tagged `v4.1.2` on `release/4.1` at `fe60a96fd0adb9ca613dec14dcd7c00a5bdfdcf9`
and published on 2026-12-10 at 14:54 UTC, marked Latest
(https://github.com/unfoldingWord/translationCore4/releases/tag/v4.1.2). This record was read on
2026-12-10 from the runs below, the job logs and #1154.

- **Version:** v4.1.2
- **Follows:** v4.1.1 (`edfae599958bb54576d463bdc2da63a25c75d545`)
- **Rollback target:** v4.1.1. Both read and write project format 1.0 (`FORMAT_MAJOR` 1,
  `FORMAT_MINOR` 0 at the tag), so a translator who goes back to v4.1.1 keeps their projects.
  The published notes have "Going back to 4.1.1".
- **Scope:** milestone 4.1.2: J31 (#1140, pull request #1136), and the fixes #1137, #1086,
  #1050, #1139, #1145, #1146 and #1147, picked to `release/4.1` in #1155. The version was set
  in #1156.

## Runs

All on the commit to tag, `fe60a96f`. Every job named here succeeded.

| Workflow | Run | Jobs |
|---|---|---|
| `ci` | 48444591653 (push to `release/4.1`) | `test` 1/2 and 2/2, `test-app` app-1, app-2, crash and op-counts, `parity-baseline`, `format-older-reader`, `alignment-budget`, `test-extra`, `lint-linux`, `lint-windows`, `lint-wasm` |
| `app-e2e` | 48444591761 (push to `release/4.1`) | `journeys` 1/2 and 2/2 |
| `shell` | 48444591647 (push to `release/4.1`) | `unit`, `builds`, `tc4` windows and macos, `e2e-linux`, `e2e-windows`, `e2e-macos` |
| `release` | 48444591806 (push to `release/4.1`) | the readiness run `ready.sh` read |
| `release` | 48534602357 (tag `v4.1.2`) | `common`, `translations`, `build` ×3, `smoke` ×3, `publish` |

`scripts/release/ready.sh v4.1.2 fe60a96f`, read 2026-12-10 01:34 UTC: every row green (the
comment of 2026-12-10 01:35 UTC on #1154).

Test counts from the job logs: `test` 1/2 ran 1681 tests, all passed; `test` 2/2 ran 1617, all
passed; `test-app` app-1, app-2, crash and op-counts ran 464, 440, 176 and 48, all passed;
`journeys` 1/2 and 2/2 ran 216 and 202, none failed or skipped; `e2e-linux`, `e2e-windows` and
`e2e-macos` ran 19, 18 and 16, none failed or skipped; the shell's `unit` ran 69, none failed or
skipped.
`parity-baseline` ran 537 subtests: 119 passed, 418 skipped, 0 failed. The skipped ones are the
journey specs, which skip there without a built `tc4` ("set TC4_BIN") and run in `journeys`.

## The P table

Each row of `docs/P-LEDGER.md` as it stands at the tag, read against the runs above. A test is
counted green only where its own line in a job log says it passed.

| P | Promise | Job (run) | Tests | Result |
|---|---|---|---|---|
| P1 | Every live tC4 journey has an end-to-end test | `journeys` (app-e2e 48444591761), `parity-baseline` (ci 48444591653) | `coverage.test.mjs` (the four `INV-P1-COVERED` tests and `INV-JOURNEYS-ONE-LIST`); `j4_a_mark_on_dragged_words_…`, `j5_align_steps_that_do_not_save`, `rtl_project_drafts_checks_and_aligns`, `j7_aligned_and_plain_usfm_…`, `j23_story_markdown_and_the_pdf_…`; the named journeys | green: each named test passed in `journeys`; every journey file ran in one of the two shards, none failed or skipped |
| P2 | Team work end to end | `test`, `test-app` (ci 48444591653), `journeys` (app-e2e 48444591761) | `newest_wins_converges`, `the_loser_stays_in_history`, `only_text_conflicts`; `newest_version_wins_and_history_restores_the_older`; the eleven `port_contract.rs` sync, share, open and USB exchange tests; `exchange_idempotent_and_relayed`, `a_recording_changed_on_both_sides_…` | green: each named test passed |
| P3 | No silent loss across random concurrent histories | `test` (ci 48444591653) | `fold_converges_under_any_union`, `properties::conservation`, `concurrent_differences_are_visible`, `merge_units_sound`, `resolution_always_possible` | green |
| P4 | Crash safety at every write point | `test` (ci 48444591653) | `crates/tc-store/tests/store/crash.rs` | green: 14 `tc-store::store crash::` tests passed |
| P5 | Every project a test writes is a valid Burrito | `test`, `test-app` (ci 48444591653) | `assert_valid_burrito` (a helper the store tests call, not a test of its own); `every_store_a_tc_app_test_builds_is_watched`, `p5_watch_fails_…`, `p5_watch_sees_…`, `p5_probe_names_a_planted_bad_md5` | green |
| P6 | Helps work with Door43 and Aquifer | `test` (ci 48444591653) | `crates/tc-helps/tests/aquifer.rs`, `crates/tc-resources/tests/aquifer_install.rs` | the 29 tests of those two files passed; **the promise waits for AQ1**, which the ledger marks pending |
| P7 | Every screen is built from tC4's design system | `test` (ci 48444591653) | `every_vendored_file_has_the_bytes_tc4_has`, `assets_hold_only_the_vendored_files` | green |
| P8 | Arabic and Hebrew right to left | `journeys` (app-e2e 48444591761), `e2e-linux`, `e2e-windows`, `e2e-macos` (shell 48444591647) | `arabic_helps_from_package_to_screen`, `rtl_project_drafts_checks_and_aligns`, `hebrew_original_aligns_right_to_left_on_jonah`; `graphite_shapes_awami_nastaliq_in_the_shell` on all three systems; `plain_chromium_fails_the_graphite_probe` on Linux | green |
| P9 | Projects carry over | the ledger names no job at the tag; the tests ran in `test`, `test-app` (ci 48444591653) and `journeys` (app-e2e 48444591761) | tC3 import tests and journey `import`; Update a book tests and journey `update-book` | green for the kinds the row names; **tC4 4.0, USFM and Burrito wait** (pending: DONE) |
| P10 | Old projects keep working across frozen formats | `test`, `format-older-reader` (ci 48444591653), `smoke` (release 48534602357) | the three wire pins; `format_1_0_holds_the_settled_items`; the gate tests for a newer major and minor; the four capsule tests; the smoke's reopen steps | green: each named test passed, and each smoke log has `a_newer_minor_opens_read_only_and_writes_nothing`, `a_newer_major_is_refused_and_writes_nothing` and `the_project_opens_again_once_its_format_is_back`; the ledger still marks V pending |

No row was skipped for want of a run. P6, P9 and P10 are green for what their tests hold; the
parts the ledger marks pending (AQ1, DONE, V) are the same as before this release.

## The tag run

Run 48534602357 on `v4.1.2`:

- `common`, `translations`, `build` on windows-x64, linux-x64 and macos-arm64, `smoke` on each,
  and `publish`: green.
- The Windows installer is `translationCore4-4.1.2-windows-x64.exe`, signed in the run (no
  `-unsigned` in its name). `Get-AuthenticodeSignature` on the published file (its sha256 is
  GitHub's digest), on the Windows 11 test VM on 2026-12-10: `Valid`, signer
  `CN=unfoldingWord, O=unfoldingWord`, issued by Microsoft ID Verified CS AOC CA 03, with a
  Microsoft timestamp.
- Each smoke log has `ok installed_manifest_is_the_build_s` and
  `ok installed_files_are_the_manifest_s`; macOS also `ok installed_app_seal_is_valid`.
- On Windows and macOS the smoke installed v4.1.1 first
  (`the_previous_release_installs_and_starts: edfae599…`), then installed 4.1.2 over it:
  `installing_over_leaves_one_translationcore_4` and `installing_over_keeps_app_data_and_projects`.
- The Windows build ran on runner image `20261111.635`, so the `Expand-Archive` change (#1163,
  #1164) has still not run on image `20261207.648`.

## Installed checks

All on 2026-12-10, with the published files.

- **Windows, `smoke-installed.sh` by hand:** on the Windows 11 test VM, the tag's script with the
  4.1.2 installer and the v4.1.1 installer as the previous dist: all 22 steps passed, exit 0.
  The reinstall was v4.1.1 (`edfae599`): a project 4.1.2 wrote opened read-only at a newer
  minor and was refused at a newer major, writing nothing, and opened again once its format was
  back.
- **Linux, `smoke-installed.sh` by hand:** on Debian 13 x64 with the 4.1.2 zip: all 21 steps
  passed, exit 0 (no v4.1.1 dist; the Windows run above covers that).
- **Windows, the installed app's own window:** a per-user install (`/CURRENTUSER`, no admin
  rights asked); About shows "Version 4.1.2 (fe60a96fd0adb9ca613dec14dcd7c00a5bdfdcf9)", and Help
  and guides opens with the internet switch off. The VM's account is an administrator.
- **Linux, the app's own window:** the zip's `translationCore4` under Xvfb: About and Help as on
  Windows.
- **macOS, by a person:** skipped by the owner's decision of 2026-12-10. The tag run's macOS
  `smoke` installed the `.pkg`, started the app and passed `installed_app_seal_is_valid`.
- **A v4.1.1 project in 4.1.2, on Windows:** v4.1.1 made a project and drafted Titus 1:1; 4.1.2
  installed over it opened the project, drafted 1:2, marked a Translation Notes item valid,
  placed one word in Align, and saved an exchange file ("saved and checked"). After a restart
  the verses, the decision and the link were there. The folder picker is a native window the
  test session cannot click, so for that run the shell's picker answered a test folder. With the
  owner's yes, one Feedback marked as a release test was sent from the installed 4.1.2; the app
  said "Your report was sent to the help desk."
- **Uninstall, then v4.1.1 over the kept folders, on Windows:** app data and the project were
  kept; v4.1.1 opened the project with no read-only notice (same format, 1.0), the work was
  there, and v4.1.1 saved a new draft to it.
- **The Arabic interface and BSOJ's Arabic package:** the Linux zip's own `tc4` and UI in a
  browser. The interface in Arabic reads right to left, and the tool picker puts «…» at the
  right ends (#1086). With BSOJ's package (`ar_avd` v7, `ar_arst`, `ar_tn` v7, `ar_twl`) as the
  checking language on Jonah, Understand, Translate, the helps' Bible tab, Check's gateway cards
  and Align show the Arabic as `lang=ar dir=rtl` in Amiri; the helps read right to left; the
  Hebrew is `lang=hbo dir=rtl` in Noto Serif Hebrew. Seen, not a blocker: the notes' quote
  headings are `dir=rtl` with no `lang`, in Charis SIL, so their Arabic falls back to a system
  face.

## Waiting on the owner

1. Answered 2026-12-10: the five people on the `windows-signing` reviewers and the bypass lists
   are the release managers.
2. Settled 2026-12-10: `docs/RELEASE.md` "Signing" names the admin bypass on "release branches"
   (9269d0f3), and the live rulesets match it.
3. Decided 2026-12-10: the macOS check by a person is skipped for this release, and the
   download page need not name the version.
