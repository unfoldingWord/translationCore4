import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const workflow = name => {
  const text = readFileSync(new URL(`../../.github/workflows/${name}.yml`, import.meta.url), 'utf8');
  return new Map([...text.matchAll(/^  ([\w-]+):\r?\n([\s\S]*?)(?=^  [\w-]+:|$(?![\s\S]))/gm)]
    .map(([, id, body]) => [id, body]));
};
const condition = body => body.match(/^    if: (.+)$/m)?.[1].trim();

for (const [name, planner, skipped] of [
  ['ci', 'plan', ['lint-wasm', 'test-app-shard', 'test-app', 'alignment-budget', 'format-older-reader']],
  ['shell', 'changes', ['tc4', 'e2e-windows', 'e2e-macos']],
  ['app-e2e', 'changes', []],
]) {
  test(`INV-HELP-CI: ${name} gates exactly the jobs that cannot read help`, () => {
    const jobs = workflow(name);
    assert.match(jobs.get(planner), /help: \$\{\{ steps.changes.outputs.help \}\}/);
    const gated = [];
    for (const [id, body] of jobs) {
      if (condition(body)?.includes('.outputs.help')) {
        gated.push(id);
        assert.ok(condition(body).includes(`needs.${planner}.outputs.help != 'true'`), id);
        assert.ok(condition(body).includes('!cancelled()'), id);
      }
    }
    assert.deepEqual(gated.sort(), [...skipped].sort());
    for (const pair of name === 'ci' ? [['test', 'test-shard'], ['test', 'test-extra'],
      ['test-app', 'test-app-shard']] : name === 'shell' ? [['tc4', 'e2e-windows'],
      ['tc4', 'e2e-macos']] : [['journeys', 'journeys-shard']]) {
      assert.equal(condition(jobs.get(pair[0])), condition(jobs.get(pair[1])), pair.join(' / '));
    }
  });
}
