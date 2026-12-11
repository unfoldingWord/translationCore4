// CI classifies prose, help, version bumps and code; unknown input runs every existing check.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), '..', 'ci-changes.sh');
const classify = (...paths) =>
  execFileSync('bash', [SCRIPT, '--classify'], { input: paths.join('\n') }).toString().trim();

test('a change wholly in docs/ or top-level markdown skips the code checks', () => {
  assert.equal(classify('docs/evidence/fixed-in-4.1-2026-10-29/README.md', 'docs/MAP.md'), 'false');
  assert.equal(classify('AGENTS.md', 'docs/rulings/2026-10-29-x.md'), 'false');
});

test('docs/contracts/, which tests read, is code', () => {
  assert.equal(classify('docs/contracts/SHELL.md'), 'true');
  assert.equal(classify('docs/MAP.md', 'docs/contracts/shell-bridge.json'), 'true');
});

test('any file outside the prose is code', () => {
  assert.equal(classify('docs/MAP.md', 'crates/tc-ui/src/ds/select.rs'), 'true');
  assert.equal(classify('crates/tc-ui/README.md'), 'true');
  assert.equal(classify('Cargo.lock'), 'true');
  assert.equal(classify('.github/workflows/ci.yml'), 'true');
});

test('an empty list, which a failed compare gives, is code', () => {
  assert.equal(classify(), 'true');
});

const classifyHelp = (...paths) =>
  execFileSync('bash', [SCRIPT, '--classify-help'], { input: paths.join('\n') }).toString().trim();

test('INV-HELP-CI: only the help allowlist, optionally with prose, is help', () => {
  const help = ['crates/tc-ui/help/index.html', 'crates/tc-ui/help/es/index.html',
    'crates/tc-ui/help-pages.txt', 'crates/tc-ui/vendor-help.sh', 'crates/tc-ui/tests/help_pages.rs'];
  for (const path of help) {
    assert.equal(classify(path), 'true', path);
    assert.equal(classifyHelp(path), 'true', path);
    assert.equal(classifyHelp(path, 'docs/MAP.md', 'README.md'), 'true', path);
  }
  assert.equal(classifyHelp(...help), 'true');
  for (const path of ['crates/tc-ui/app/help-shim.js', 'crates/tc-ui/helpers/x',
    'crates/tc-ui/tests/help_pagesx.rs', 'docs/contracts/SHELL.md', 'Cargo.lock']) {
    assert.equal(classifyHelp(help[0], path), 'false', path);
  }
  assert.equal(classifyHelp('docs/MAP.md'), 'false');
  assert.equal(classifyHelp(), 'false');
});

test('INV-HELP-CI: CI emits both outputs and unknown comparisons run all checks', () => {
  const run = (files, overrides = {}) => execFileSync('bash', ['-c', `
    gh() { printf '%s\\n' "$COMPARE_FILES"; return "$COMPARE_EXIT"; }
    export -f gh
    bash "$1"
  `, 'ci-changes-test', SCRIPT], { env: { ...process.env, BASE: 'base', HEAD: 'head',
    GITHUB_REPOSITORY: 'local/fixture', GITHUB_OUTPUT: '', COMPARE_FILES: files,
    COMPARE_EXIT: '0', ...overrides } }).toString().trim();
  assert.equal(run('crates/tc-ui/help/index.html\nREADME.md'), 'code=true\nhelp=true\nversion=false');
  assert.equal(run('README.md'), 'code=false\nhelp=false\nversion=false');
  for (const overrides of [{ BASE: '' }, { BASE: '0000' }, { HEAD: '' }, { COMPARE_EXIT: '1' }]) {
    assert.equal(run('crates/tc-ui/help/index.html', overrides), 'code=true\nhelp=false\nversion=false');
  }
  assert.equal(run(''), 'code=true\nhelp=false\nversion=false');
});

// The hunks of a real version bump (#1156): Cargo.toml's workspace version and each workspace
// crate's entry in Cargo.lock.
const hunk = (name, from, to, extra = '') => `@@ -3595,7 +3595,7 @@ dependencies = [

 [[package]]
 name = "${name}"
-version = "${from}"
+version = "${to}"${extra}
 dependencies = [
  "proptest",`;
const TOML = '@@ -6,7 +6,7 @@ resolver = "3"\n\n [workspace.package]\n-version = "4.1.1"\n+version = "4.1.2"\n edition = "2024"';
const LOCK = [hunk('tc-align', '4.1.1', '4.1.2'), hunk('tc-api', '4.1.1', '4.1.2')].join('\n');
const classifyVersion = (toml, lock) => execFileSync('bash', [SCRIPT, '--classify-version'],
  { env: { ...process.env, TOML_PATCH: toml, LOCK_PATCH: lock } }).toString().trim();

test('INV-VERSION-CI: a patch that only moves the workspace version is a version bump', () => {
  assert.equal(classifyVersion(TOML, LOCK), 'true');
});

test('INV-VERSION-CI: anything else in the Cargo patches is not a version bump', () => {
  const tableDep = '@@ -40,7 +40,7 @@\n [workspace.dependencies.serde]\n-version = "4.1.1"\n+version = "4.1.2"';
  const cases = {
    'a dependency moved too': [TOML, LOCK + '\n' + hunk('serde', '1.0.1', '1.0.2', '\n-checksum = "aaa"\n+checksum = "bbb"')],
    'two different new versions': [TOML, LOCK + '\n' + hunk('tc-app', '4.1.1', '4.1.3')],
    'two different old versions': [TOML, LOCK + '\n' + hunk('tc-app', '4.1.0', '4.1.2')],
    'a line added without one removed': [TOML, LOCK + '\n+version = "4.1.2"'],
    'a dependency added': [TOML, LOCK + '\n+ "zstd",'],
    'a feature changed': [TOML + '\n-default = []\n+default = ["x"]', LOCK],
    'a dependency table\'s version, not the workspace\'s': [tableDep, LOCK],
    'the workspace version and a dependency table\'s': [TOML + '\n' + tableDep, LOCK],
    'a file whose patch GitHub left out': [TOML, '+no patch'],
    'no Cargo.toml change': ['', LOCK],
    'no Cargo.lock change': [TOML, ''],
    'no change at all': ['', ''],
  };
  for (const [why, [toml, lock]] of Object.entries(cases)) assert.equal(classifyVersion(toml, lock), 'false', why);
});

test('INV-VERSION-CI: a version bump PR runs only the lints; its push run and anything else run all', () => {
  const run = (files, overrides = {}) => execFileSync('bash', ['-c', `
    gh() {
      case "$*" in
        *'"Cargo.toml"'*) printf '%s\\n' "$TOML"; return "$PATCH_EXIT" ;;
        *'"Cargo.lock"'*) printf '%s\\n' "$LOCK"; return "$PATCH_EXIT" ;;
        *) printf '%s\\n' "$COMPARE_FILES" ;;
      esac
    }
    export -f gh
    bash "$1"
  `, 'ci-changes-test', SCRIPT], { env: { ...process.env, BASE: 'base', HEAD: 'head',
    GITHUB_REPOSITORY: 'local/fixture', GITHUB_OUTPUT: '', GITHUB_EVENT_NAME: 'pull_request',
    COMPARE_FILES: files, TOML, LOCK, PATCH_EXIT: '0', ...overrides } }).toString().trim();
  const version = 'code=true\nhelp=false\nversion=true';
  const all = 'code=true\nhelp=false\nversion=false';
  assert.equal(run('Cargo.toml\nCargo.lock'), version);
  assert.equal(run('Cargo.toml\nCargo.lock', { GITHUB_EVENT_NAME: 'push' }), all);
  assert.equal(run('Cargo.toml\nCargo.lock', { GITHUB_EVENT_NAME: 'merge_group' }), all);
  assert.equal(run('Cargo.toml\nCargo.lock', { PATCH_EXIT: '1' }), all);
  assert.equal(run('Cargo.toml\nCargo.lock\ndocs/RELEASE.md'), all);
  assert.equal(run('Cargo.toml\nCargo.lock\nREADME.md'), all);
  assert.equal(run('Cargo.toml\nCargo.lock\ncrates/tc4/Cargo.toml'), all);
  assert.equal(run('Cargo.lock'), all);
  // The compare has no Cargo.lock entry, so its patch reads empty.
  assert.equal(run('Cargo.toml', { LOCK: '' }), all);
  assert.equal(run('Cargo.toml\nCargo.lock\ncrates/tc-ui/help/index.html'), all);
  assert.equal(run('Cargo.toml\nCargo.lock', { LOCK: hunk('serde', '1.0.1', '1.0.2', '\n-checksum = "a"\n+checksum = "b"') }), all);
  assert.equal(run('Cargo.toml\nCargo.lock', { BASE: '' }), all);
});
