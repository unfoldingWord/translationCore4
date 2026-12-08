# The Electronite shell

The desktop app's main process: it keeps one running copy, starts and supervises `tc4`, gives
the browser's own requests the token, mirrors typed text to `drafts-buffer.log`, asks before
closing over unsaved text, answers `window.tc4Shell`, and starts the app's own installer when the
translator chose it. The interface is `docs/contracts/SHELL.md` version 3.

| File | What |
|---|---|
| `lib.cjs` | The pure decisions: the lifecycle machine (`State`, `TRANSITIONS`, `next()`), the arguments, the address line, the token filter, links, window options, the menus, and the installer's names and launch |
| `mirror.cjs` | The one writer of `drafts-buffer.log`, and its reduction (`current_lines`) |
| `bridge.cjs` | `BRIDGE`, one entry per member of `docs/contracts/shell-bridge.json` |
| `update.cjs` | `installUpdate`: the installer's file checked again, then handed to the machine or copied to Downloads |
| `main.cjs` | The executor: `dispatch()` runs the machine's actions against Electronite |
| `preload.cjs` | `window.tc4Shell` in the page |

Run it:

```bash
electron shell/main.cjs --tc4 <exe> --ui <dir> --app-data <dir> [--bundle <dir>] [-- <more tc4 arguments>]
```

The shell writes `shell.log` in the app-data folder, with every token taken out.

## The app's own update (J31)

The page's `installUpdate` hands the shell an installer tc4 downloaded into
`<app-data>/updates/`, a folder tc4 empties before each new download (`SHELL.md` item 12). The
shell trusts none of the page's values: it asks tc4 itself (`app/updateStatus`) whether that
exact file is ready, then checks that it is a regular file directly in that folder, not a link, named as
`docs/RELEASE.md` names this platform's installer, with the size and SHA-256 tc4 checked against
GitHub's listing. On Windows and macOS the install then goes through the close flow, so the page
saves everything first or the install is refused; the machine's `Launching` state starts the
installer (Inno Setup's wizard, or the pkg in the system Installer) and the app quits only once
it has started. On Linux the zip is copied to Downloads under a free name and shown in the file
manager; nothing closes. On macOS the app menu's "Check for Updates…" opens the page's dialog
(`onCheckForUpdates`).

## Tests

The unit tests need only Node 22:

```bash
node --test 'shell/test/*.test.cjs'
```

`SHELL_MODEL_SEED=<n>` runs the two model tests from a given seed; a failure prints its seed.

The end-to-end tests run the real shell in Electronite v44.9.3-graphite over a test build of
`tc4`, driven by Playwright (`npm ci` in `parity/tc4-baseline`, or `PLAYWRIGHT_MODULE`):

```bash
cargo build -p tc4 --features test-hooks,fixture-backend
crates/tc-ui/build-app.sh --out target/tc-ui-app
crates/tc-ui/build-app.sh --test-hooks --out target/tc-ui-app-hooks
cargo run -p tc-app --example bundle_store -- --from bundle/en --only en_obs-tn --out target/shell-bundle
TC4_ELECTRON=<electronite>/electron TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app \
  TC4_UI_HOOKS=target/tc-ui-app-hooks TC4_BUNDLE=target/shell-bundle \
  xvfb-run -a node --test --test-concurrency=1 'shell/e2e/*.test.cjs'
```

Without a build a test is skipped and says why; `.github/workflows/shell.yml` fails a run with a
skip. Each system's frame test exists only on that system.
