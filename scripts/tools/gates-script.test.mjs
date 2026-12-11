// The gate script's own behavior: it never blesses, it lists every step, and a receipt exists
// only for the exact clean tree a full run passed on.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, dirname, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const SCRIPT = join(ROOT, 'scripts', 'gates.sh');
const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(UPDATE_|TC_JOURNAL_BLESS|TC_WRITE_PROBE|PR_BODY)/.test(k)));
/** The `"name|command"` entries of a bash array `NAME=( ... )`. */
const arrayEntries = (script, name) => [...(script.split(`${name}=(`)[1]?.split('\n)')[0] ?? '').matchAll(/^\s*"([^|"]+)\|([^"]*)"/gm)].map(m => ({ name: m[1], command: m[2] }));
const run = (args, cwd = ROOT, env = {}) => spawnSync('bash', [SCRIPT, ...args], { cwd, env: { ...clean, ...env }, encoding: 'utf8' });

test('INV-GATES-NEVER-BLESS: the gate script refuses a blessing environment', () => {
  for (const name of ['UPDATE_REPORT', 'UPDATE_GOLDEN', 'UPDATE_PREPARE', 'TC_JOURNAL_BLESS', 'TC_WRITE_PROBE']) {
    const r = run(['--list'], ROOT, { [name]: '' });
    assert.equal(r.status, 2, `${name} set: exit ${r.status}, stderr: ${r.stderr}`);
    assert.match(r.stderr, new RegExp(`${name} is set.*INV-GATES-NEVER-BLESS`));
  }
});

test('--list prints every step', () => {
  const script = readFileSync(SCRIPT, 'utf8');
  const expected = [...arrayEntries(script, 'STEPS').map((s, i) => `${i + 1}\t${s.name}\t${s.command}`), ...arrayEntries(script, 'NIGHTLY').map(s => `nightly\t${s.name}\t${s.command}`)];
  const r = run(['--list']);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(r.stdout.trimEnd().split('\n'), expected);
});

// INV-PR-NAMES-REUSE-AND-RUN before the pull request exists: PR 1190 left out the template's
// lines and only CI found it, after the push.
test('INV-PR-NAMES-REUSE-AND-RUN: the pr-description step checks PR_BODY_FILE and fails without one', () => {
  // Inside the tree, so a relative path to it means something only from where it was written.
  mkdirSync(join(ROOT, 'target'), { recursive: true });
  const dir = mkdtempSync(join(ROOT, 'target', 'gates-pr-'));
  try {
    const filled = join(dir, 'filled.md');
    const missing = join(dir, 'missing.md');
    writeFileSync(filled, 'Closes #1.\n\n- **Existing code for this job:** none: docs only\n- **Ran it:** read it\n');
    writeFileSync(missing, 'Closes #1.\n\n- **Existing code for this job:** none: docs only\n');
    const none = run(['--step', 'pr-description']);
    assert.equal(none.status, 1, none.stderr);
    assert.match(none.stderr, /PR_BODY_FILE/);
    const bad = run(['--step', 'pr-description'], ROOT, { PR_BODY_FILE: missing });
    assert.equal(bad.status, 1, bad.stderr);
    assert.match(bad.stderr, /"- \*\*Ran it:\*\*"/);
    // A path relative to where the caller stands, though the script moves to the root.
    const scripts = join(ROOT, 'scripts');
    const good = run(['--step', 'pr-description'], scripts, { PR_BODY_FILE: relative(scripts, filled) });
    assert.equal(good.status, 0, good.stderr);
    assert.equal(run(['--step', 'pr-description'], ROOT, { PR_BODY: readFileSync(filled, 'utf8') }).status, 0, 'CI passes the description as PR_BODY');
  } finally {
    rmSync(dir, { recursive: true });
  }
});
