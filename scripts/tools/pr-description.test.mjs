// INV-PR-NAMES-REUSE-AND-RUN: the description check passes a filled template and fails an empty
// or missing line (#1165).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { problems, valueOf } from './pr-description.mjs';

const REPO = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const template = fs.readFileSync(path.join(REPO, '.github/pull_request_template.md'), 'utf8');

test('the_template_as_it_stands_fails_until_both_lines_are_filled', () => {
  const found = problems(template);
  assert.equal(found.length, 2, found.join('\n'));
  assert.ok(found.every((p) => p.includes('is empty')), found.join('\n'));
});

test('a_filled_template_passes', () => {
  const body = template
    .replace('- **Existing code for this job:**', '- **Existing code for this job:** `crates/tc-app/src/resources.rs:48` gateway_dir')
    .replace('- **Ran it:**', '- **Ran it:**\n  - `cargo test -p tc-arch`: 6 passed');
  assert.deepEqual(problems(body), []);
  assert.equal(valueOf(body, 'Ran it'), '- `cargo test -p tc-arch`: 6 passed');
});

test('a_missing_line_or_a_comment_alone_fails', () => {
  assert.equal(problems('Closes #1.').length, 2);
  const commented = '- **Existing code for this job:** <!-- fill me -->\n- **Ran it:** none: docs only';
  assert.deepEqual(problems(commented).map((p) => p.includes('Existing code')), [true]);
  assert.equal(problems(null).length, 2);
});

test('the_workflow_reads_the_description_from_the_environment', () => {
  const workflow = fs.readFileSync(path.join(REPO, '.github/workflows/pr-description.yml'), 'utf8');
  assert.match(workflow, /PR_BODY: \$\{\{ github\.event\.pull_request\.body \}\}/);
  assert.match(workflow, /run: node scripts\/tools\/pr-description\.mjs/);
  assert.ok(!/run:.*\$\{\{/.test(workflow), 'no expression in a run line: the description is untrusted text');
});
