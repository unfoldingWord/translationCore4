// INV-LOCAL-PASS-MEANS-CI-PASS: scripts/gates.sh is the one gate list. CI runs each step by
// name, the Windows VM's list equals it, and the workflows run the script.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync, readdirSync, mkdtempSync, writeFileSync, chmodSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const read = file => readFileSync(join(ROOT, file), 'utf8');

/** The `"name|command"` entries of a bash array `NAME=( ... )`. */
export function arrayEntries(script, name) {
  const body = script.split(`${name}=(`)[1]?.split('\n)')[0] ?? '';
  return [...body.matchAll(/^\s*"([^|"]+)\|([^"]*)"/gm)].map(m => ({ name: m[1], command: m[2] }));
}

const gates = read('scripts/gates.sh');
const steps = arrayEntries(gates, 'STEPS');
const nightly = arrayEntries(gates, 'NIGHTLY');
const ci = read('.github/workflows/ci.yml');
const ciLines = ci.split('\n').map(line => line.trim().replace(/^(- )?run: /, ''));
const ciSteps = ciLines.flatMap(line => (line.match(/scripts\/gates\.sh --step (\S+)/g) ?? []).map(m => m.split(' ').at(-1)));
const ciCommands = ciLines.filter(line => line.startsWith('cargo ') || line.startsWith('node --test'));

test('INV-LOCAL-PASS-MEANS-CI-PASS: every gate step runs in a CI job', () => {
  for (const step of steps) {
    assert.ok(ciSteps.includes(step.name), `gate drift: scripts/gates.sh step "${step.name}" has no "scripts/gates.sh --step ${step.name}" line in .github/workflows/ci.yml`);
  }
});

test('INV-LOCAL-PASS-MEANS-CI-PASS: CI runs no command outside the gate list', () => {
  const commands = [...steps, ...nightly].map(step => step.command);
  for (const command of ciCommands) {
    assert.ok(commands.includes(command), `gate drift: ci.yml runs "${command}" but scripts/gates.sh does not`);
  }
});

test('INV-LOCAL-PASS-MEANS-CI-PASS: the Windows VM runs the same commands', () => {
  const ps1 = read('scripts/tools/winvm/gates.ps1');
  const body = ps1.split('$gates = [ordered]@{')[1].split('\n}')[0];
  const entries = [...body.matchAll(/^\s*'?([\w-]+)'?\s*=\s*'([^']*)'/gm)];
  assert.ok(entries.length > 0, 'gate drift: gates.ps1 has no $gates entries');
  for (const [, name, command] of entries) {
    const step = steps.find(s => s.name === name);
    assert.ok(step, `gate drift: gates.ps1 step "${name}" is not a scripts/gates.sh step`);
    // These change how much a failure reports, not what passes.
    const report = (c) => c.replace(' --keep-going', '').replace(' --no-fail-fast', '');
    assert.equal(report(command), report(step.command), `gate drift: gates.ps1 step "${name}" runs "${command}" but scripts/gates.sh runs "${step.command}"`);
  }
});

test('INV-LOCAL-PASS-MEANS-CI-PASS: the gate runner runs the gate script', () => {
  if (existsSync(join(ROOT, 'scripts/tools/run-gates.mjs'))) {
    const body = read('scripts/tools/run-gates.mjs').split('export function defaultSteps() {')[1]?.split('\n}')[0] ?? '';
    assert.ok(body.includes('scripts/gates.sh') && !body.includes("'cargo'"), 'gate drift: scripts/tools/run-gates.mjs defaultSteps() lists its own cargo commands instead of scripts/gates.sh');
  }
});

/** The jobs of a workflow file: each job id with the text of its block. */
function jobsOf(text) {
  const body = text.split(/^jobs:\s*$/m)[1] ?? '';
  return [...body.matchAll(/^ {2}([a-z0-9-]+):\s*$([\s\S]*?)(?=^ {2}[a-z0-9-]+:\s*$|(?![\s\S]))/gm)].map((m) => ({ id: m[1], text: m[2] }));
}

test('INV-CI-IS-THE-GATE: every cargo step builds --locked with the pinned toolchain', () => {
  const toolchain = read('rust-toolchain.toml');
  assert.match(toolchain, /^channel = "\d+\.\d+\.\d+"$/m, 'INV-CI-IS-THE-GATE: rust-toolchain.toml pins an exact version');
  const unlocked = [...steps, ...nightly].filter((s) => s.command.startsWith('cargo ') && !s.command.startsWith('cargo fmt') && !s.command.includes(' --locked'));
  assert.deepEqual(unlocked.map((s) => `INV-CI-IS-THE-GATE: step ${s.name} builds without --locked`), []);
  const cargoSteps = new Set([...steps, ...nightly].filter((s) => s.command.startsWith('cargo ')).map((s) => s.name).concat('journeys'));
  const problems = [];
  for (const file of ['.github/workflows/ci.yml', '.github/workflows/app-e2e.yml']) {
    const text = read(file);
    if (text.includes('dtolnay/rust-toolchain')) problems.push(`INV-CI-IS-THE-GATE: ${file} installs a floating toolchain`);
    for (const job of jobsOf(text)) {
      const builds = [...job.text.matchAll(/scripts\/gates\.sh --step (\S+)/g)].some((m) => cargoSteps.has(m[1]));
      if (builds && !job.text.includes('rustup toolchain install')) problems.push(`INV-CI-IS-THE-GATE: ${file} job ${job.id} builds without installing rust-toolchain.toml's toolchain`);
    }
  }
  assert.deepEqual(problems, []);
});

test('INV-BUILDS-ON-WINDOWS: the gate list builds for Windows, and CI runs it', () => {
  const windows = steps.find((s) => s.name === 'clippy-windows');
  assert.ok(windows?.command.includes('--target x86_64-pc-windows-gnu'), 'INV-BUILDS-ON-WINDOWS: scripts/gates.sh has no clippy-windows step for x86_64-pc-windows-gnu');
  assert.ok(ciSteps.includes('clippy-windows'), 'INV-BUILDS-ON-WINDOWS: ci.yml does not run scripts/gates.sh --step clippy-windows');
});

test('INV-JOURNEYS-RUN: every browser journey runs in CI on every main, gate and release push', () => {
  const e2e = read('.github/workflows/app-e2e.yml');
  assert.match(e2e.split(/^jobs:/m)[0], /^\s+push:\n\s+branches: \[main, 'gate\/\*\*', 'release\/\*'\]/m, 'INV-JOURNEYS-RUN: app-e2e does not run on pushes to main, gate/** and release/*');
  assert.match(e2e, /scripts\/gates\.sh --step journeys/, 'INV-JOURNEYS-RUN: app-e2e does not run scripts/gates.sh --step journeys');
  assert.match(gates, /node --test[^\n]*parity\/app\/journeys\/\*\.test\.mjs/, 'INV-JOURNEYS-RUN: the journeys step does not run every parity/app/journeys/*.test.mjs');
});

test('INV-FULL-TESTS-GATE-MERGES: the full tests run on main, gate/*, release/*, in the merge queue and on request, not on other pushes', () => {
  const ci = read('.github/workflows/ci.yml');
  for (const job of ['test', 'test-app', 'alignment-budget', 'parity-baseline']) {
    const body = ci.split(new RegExp(`^  ${job}:$`, 'm'))[1]?.split(/^  [a-z-]+:$/m)[0] ?? '';
    assert.match(body, /if: .*format\('refs\/heads\/\{0\}', github\.event\.repository\.default_branch\).*startsWith\(github\.ref, 'refs\/heads\/gate\/'\).*startsWith\(github\.ref, 'refs\/heads\/release\/'\).*github\.event_name == 'merge_group'.*workflow_dispatch/, `INV-FULL-TESTS-GATE-MERGES: ci.yml job ${job} runs on every push, or is skipped on a release branch or in the merge queue`);
  }
});

// A required check whose workflow never runs in the merge queue holds every pull request there.
test('INV-MERGE-QUEUE-RUNS-CI: ci, app-e2e and shell run in the merge queue', () => {
  for (const name of ['ci', 'app-e2e', 'shell']) {
    const on = read(`.github/workflows/${name}.yml`).split(/^jobs:/m)[0];
    assert.match(on, /^  merge_group:$/m, `INV-MERGE-QUEUE-RUNS-CI: ${name}.yml has no merge_group trigger`);
    assert.match(on, /^  pull_request:$/m, `INV-MERGE-QUEUE-RUNS-CI: ${name}.yml never reports on a pull request, so its required checks keep it out of the queue`);
  }
});

// A release branch has no merge queue: its pull requests and its pushes run what the queue runs
// (docs/rulings/2026-11-19-release-branches.md). A job that the queue runs and a pull request to
// release/* skips reports success there, so the fix would merge with the test never run.
test('INV-RELEASE-BRANCH-RUNS-THE-FULL-CHECKS: every job the merge queue runs also runs for a pull request to release/* and a push to release/*', () => {
  const problems = [];
  const toRelease = "startsWith(github.base_ref, 'release/')";
  const onRelease = "startsWith(github.ref, 'refs/heads/release/')";
  for (const name of ['ci', 'app-e2e', 'shell']) {
    const text = read(`.github/workflows/${name}.yml`);
    if (!/^\s+push:\n\s+branches: \[main, 'gate\/\*\*', 'release\/\*'\]/m.test(text.split(/^jobs:/m)[0])) {
      problems.push(`${name}.yml does not run on a push to release/*`);
    }
    for (const job of jobsOf(text)) {
      const condition = job.text.match(/^ {4}if: (.*)$/m)?.[1] ?? '';
      // A condition folded over several lines is one this check cannot read.
      if (/^[>|]/.test(condition)) problems.push(`${name}.yml job ${job.id} has an if: over several lines; write it on one line`);
      // ci.yml names the refs and events that run a job in full.
      if (condition.includes("github.event_name == 'merge_group'") && !(condition.includes(toRelease) && condition.includes(onRelease))) {
        problems.push(`${name}.yml job ${job.id} runs in the merge queue but not for a release branch`);
      }
      // app-e2e.yml and shell.yml run a job in full on every event but a pull request.
      const skipsPullRequests = condition.split("github.event_name != 'pull_request'").slice(1);
      if (skipsPullRequests.some((rest) => !rest.startsWith(` || ${toRelease}`))) {
        problems.push(`${name}.yml job ${job.id} is skipped on a pull request to release/*`);
      }
    }
  }
  assert.deepEqual(problems.map((p) => `INV-RELEASE-BRANCH-RUNS-THE-FULL-CHECKS: ${p}`), []);
});

// GitHub starts no run when the base of a pull request changes, so a pull request opened against
// main and then pointed at release/* keeps its skipped, passed checks. The `release-base` check,
// which the "release branches" ruleset requires, is what that pull request lacks: it must come
// only from a run that started for a release/* base, and never from a skipped job.
test('INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: release-base runs for a pull request to release/* and for nothing else', () => {
  const text = read('.github/workflows/release-base.yml');
  const on = text.split(/^jobs:/m)[0].split(/^on:\s*$/m)[1] ?? '';
  assert.equal(on.replace(/\s+/g, ' ').trim(), "pull_request: branches: ['release/*']", 'INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: release-base.yml starts on something other than a pull request to release/*');
  const jobs = jobsOf(text);
  assert.deepEqual(jobs.map((job) => job.id), ['release-base'], 'INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: release-base.yml has one job, release-base');
  assert.doesNotMatch(jobs[0].text, /^\s*(- )?["']?if["']?:/m, 'INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: a skipped release-base job or step reports success');
  assert.doesNotMatch(jobs[0].text, /^ {4}name:/m, 'INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: a name: on the job renames the check the ruleset requires');
  // No other workflow may report a check of the same name: it would start for other bases.
  for (const file of readdirSync(join(ROOT, '.github/workflows')).filter((f) => f !== 'release-base.yml')) {
    assert.doesNotMatch(read(`.github/workflows/${file}`), /^ {2}release-base:\s*$|^\s+name:\s*["']?release-base["']?\s*$/m, `INV-RELEASE-BASE-IS-REPORTED-ONLY-FOR-A-RELEASE-BASE: ${file} also reports a check named release-base`);
  }
});

test('INV-A-HUNG-TEST-IS-NAMED-AND-STOPPED: every gate test has a time limit (CHK-8)', () => {
  const problems = [];
  for (const step of steps) {
    const libtest = step.command.split('&&').filter((c) => /cargo test /.test(c) && !/ --doc\b| --list\b/.test(c));
    if (libtest.length) problems.push(`step ${step.name} runs Rust tests through cargo test, which stops no hung test; use cargo nextest run`);
  }
  const nextest = read('.config/nextest.toml');
  const config = nextest.split(/^\[profile\.default\]$/m)[1]?.split(/^\[/m)[0] ?? '';
  if (!/^slow-timeout = \{ period = "60s", terminate-after = 5 \}$/m.test(config)) problems.push('.config/nextest.toml [profile.default] does not stop a test after 5 periods of 60 s');
  // An override may lengthen a measured test's limit, never remove it or stretch it past 20 minutes.
  for (const line of nextest.split('\n').filter((l) => /^slow-timeout\b/.test(l))) {
    const m = line.match(/^slow-timeout = \{ period = "60s", terminate-after = (\d+) \}$/);
    if (!m || Number(m[1]) > 20) problems.push(`.config/nextest.toml: ${line} sets no limit of 20 minutes or less`);
  }
  const nextestSteps = new Set(steps.filter((s) => s.command.includes('cargo nextest')).map((s) => s.name));
  for (const job of jobsOf(ci)) {
    const runs = [...job.text.matchAll(/scripts\/gates\.sh --step (\S+)/g)].some((m) => nextestSteps.has(m[1]));
    if (runs && !job.text.includes('tool: cargo-nextest@')) problems.push(`ci.yml job ${job.id} runs a nextest step without installing a pinned cargo-nextest`);
  }
  if (!/^\s*"node\|node --test --test-timeout=\d+ /m.test(gates)) problems.push('the node step sets no --test-timeout');
  const kit = read('parity/app/journeys/kit.mjs');
  const limit = Number(kit.match(/export function browserTest\([^)]*timeout = ([\d_]+)/)?.[1].replaceAll('_', ''));
  if (!(limit > 0 && limit <= 120_000)) problems.push('browserTest in parity/app/journeys/kit.mjs has no default timeout of 2 minutes or less');
  assert.deepEqual(problems, []);
});

// #1102: each night main is built, installed and smoke-tested as a release is, unsigned and
// unpublished. The timer starts ci on main; ci starts release on its own ref; release's last job
// files an issue for each job that did not pass.
test('INV-MAIN-MEETS-THE-RELEASE-CHECKS-EVERY-NIGHT: the nightly run starts release on main, and a failed job files an issue', () => {
  const problems = [];
  if (!/gh workflow run ci --repo unfoldingWord\/translationCore4 --ref main -f nightly=true/.test(read('scripts/tools/nightly/tc-nightly.service'))) problems.push('the timer does not start ci on main with nightly=true');
  const starter = jobsOf(ci).find((job) => /gh workflow run release\.yml .*--ref "\$GITHUB_REF_NAME" -f nightly=true/.test(job.text));
  if (!starter) problems.push('no ci.yml job runs gh workflow run release.yml --ref "$GITHUB_REF_NAME" -f nightly=true');
  else {
    if (!/^ {4}if: github\.event_name == 'workflow_dispatch' && inputs\.nightly$/m.test(starter.text)) problems.push(`ci.yml job ${starter.id} does not run for the nightly run only`);
    if (!/^ {6}actions: write$/m.test(starter.text)) problems.push(`ci.yml job ${starter.id} lacks actions: write, which a workflow_dispatch needs`);
    if (/-f sign=/.test(starter.text)) problems.push(`ci.yml job ${starter.id} asks release to sign`);
  }
  const release = read('.github/workflows/release.yml');
  if (!/^ {6}nightly:\n {8}description: .*\n {8}type: boolean$/m.test(release.split(/^jobs:/m)[0])) problems.push('release.yml has no workflow_dispatch input nightly');
  const jobs = jobsOf(release);
  const publish = jobs.find((job) => job.id === 'publish');
  if (!/^ {4}if: startsWith\(github\.ref, 'refs\/tags\/v'\)$/m.test(publish?.text ?? '')) problems.push('release.yml publish runs for something other than a v* tag');
  const reporter = jobs.find((job) => job.id === 'nightly-issue');
  if (!reporter) problems.push('release.yml has no nightly-issue job');
  else {
    const needs = reporter.text.match(/^ {4}needs: \[(.*)\]$/m)?.[1].split(/,\s*/) ?? [];
    const others = jobs.map((job) => job.id).filter((id) => id !== 'publish' && id !== 'nightly-issue');
    if (others.join() !== [...needs].sort((a, b) => others.indexOf(a) - others.indexOf(b)).join()) problems.push(`release.yml nightly-issue needs [${needs}], not every job but publish [${others}]`);
    if (!/^ {4}if: \$\{\{ !cancelled\(\) \}\}$/m.test(reporter.text)) problems.push('release.yml nightly-issue is skipped when a job fails, or runs for a cancelled run');
    if (!/^ {6}issues: write$/m.test(reporter.text)) problems.push('release.yml nightly-issue cannot file an issue');
    if (!/DRY: \$\{\{ !inputs\.nightly && '--dry-run' \|\| '' \}\}/.test(reporter.text) || !/scripts\/nightly-issue\.sh "release:\$job" "job-\$id\.log" \$DRY/.test(reporter.text)) problems.push('release.yml nightly-issue does not file through scripts/nightly-issue.sh, for the nightly run only');
  }
  assert.deepEqual(problems.map((p) => `INV-MAIN-MEETS-THE-RELEASE-CHECKS-EVERY-NIGHT: ${p}`), []);
});

// A stub gh on PATH answers the open-issue lookup with $OPEN_ISSUE.
function nightlyIssue(job, log, open) {
  const dir = mkdtempSync(join(tmpdir(), 'nightly-issue-'));
  try {
    writeFileSync(join(dir, 'gh'), '#!/bin/sh\nprintf "%s" "$OPEN_ISSUE"\n');
    chmodSync(join(dir, 'gh'), 0o755);
    writeFileSync(join(dir, 'job.log'), log);
    return execFileSync('bash', [join(ROOT, 'scripts/nightly-issue.sh'), job, join(dir, 'job.log'), '--dry-run'], {
      env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, OPEN_ISSUE: open, GITHUB_REF_NAME: 'main', NIGHTLY_CHECK: 'no test hooks in the shipped binary' },
    }).toString();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test('INV-NIGHTLY-FAILURE-IS-AN-ISSUE: a release job has one open issue, and a long-run job one issue a night', () => {
  const log = '2026-12-02T15:29:28.3324291Z test release_has_no_test_hooks ... FAILED\n2026-12-02T15:29:28.3324291Z    Compiling thiserror v2.0.21\n';
  const first = nightlyIssue('release:build linux-x64', log, '');
  assert.match(first, /^Nightly release: build linux-x64 fails on main\n/);
  assert.match(first, /The release check that failed: no test hooks in the shipped binary/);
  assert.match(first, /^test release_has_no_test_hooks \.\.\. FAILED$/m);
  assert.doesNotMatch(first, /thiserror|may be a way to lose work/);
  const again = nightlyIssue('release:build linux-x64', log, '1234');
  assert.match(again, /^A comment on #1234\n\nFailed again on /);
  const pending = JSON.parse(read('crates/tc-ui/assets/i18n-rebuild/fr.pending.json'));
  const translations = nightlyIssue('release:translations', log, '');
  for (const key of pending) assert.match(translations, new RegExp(`- \`fr\`: .*\`${key.replaceAll('.', '\\.')}\``));
  const longRun = nightlyIssue('store-model-nightly', log, '1234');
  assert.match(longRun, /^Nightly store-model-nightly failed on \d{4}-\d{2}-\d{2}\n/);
  assert.match(longRun, /may be a way to lose work/);
});
