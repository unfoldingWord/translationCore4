// CI classifies prose, help and code; unknown input runs every existing check.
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
  assert.equal(run('crates/tc-ui/help/index.html\nREADME.md'), 'code=true\nhelp=true');
  assert.equal(run('README.md'), 'code=false\nhelp=false');
  for (const overrides of [{ BASE: '' }, { BASE: '0000' }, { HEAD: '' }, { COMPARE_EXIT: '1' }]) {
    assert.equal(run('crates/tc-ui/help/index.html', overrides), 'code=true\nhelp=false');
  }
  assert.equal(run(''), 'code=true\nhelp=false');
});
