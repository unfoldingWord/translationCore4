// Downloading a missing pinned source version directly from a source pane (#1024; J3):
// Understand, Translate, and Check name the pinned version that is missing, offer Download
// inline, ask before turning on the internet, install the exact pinned commit without changing
// resources.json, refresh the pane immediately with no reload, withhold Download on other panes
// while one runs, and keep Download offered after a failure or cancel.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_DOOR43_FAKE=target/debug/tc-door43-fake \
//     node --test parity/app/journeys/pane-download.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, catalog, sleep, until, withApp } from './kit.mjs';

const en = catalog('en');
const rebuild = JSON.parse(
  fs.readFileSync(path.join(REPO, 'crates', 'tc-ui', 'assets', 'i18n-rebuild', 'en.json'), 'utf8'),
);
const BIBLE = 'sample_burrito';

const pinsPath = (env) =>
  path.join(env.projectsDir, BIBLE, 'ingredients', 'checking', 'resources.json');

const ultDir = (env) =>
  path.join(env.appData, 'resources', 'dcs', 'unfoldingword', 'en_ult');

const installs = (env) => {
  const dir = ultDir(env);
  if (!fs.existsSync(dir)) return [];
  return fs
    .readdirSync(dir)
    .map((sha) => JSON.parse(fs.readFileSync(path.join(dir, sha, 'receipt.json'), 'utf8')).pin);
};

const internet = (page) => page.getByTestId('account-menu').getAttribute('data-internet');

async function openSample(page) {
  await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
  await page.getByTestId('understand').waitFor();
}

async function turnInternetOff(page) {
  await page.getByTestId('account-menu').waitFor();
  if ((await internet(page)) === 'on') {
    await page.getByTestId('account-menu').click();
    await page.getByTestId('account-internet').click();
    await until('internet is off', async () => (await internet(page)) === 'off');
    await page.keyboard.press('Escape');
  }
  assert.equal(await internet(page), 'off', 'internet must be off before testing the prompt');
}

/** Move en_ult to the fake's release through the upgrade screen, then delete its install so
 *  the pinned version is missing on this computer while the fake can serve it. */
async function prepareMissingUlt(page, env) {
  await page
    .getByTestId(`project-${BIBLE}`)
    .getByRole('button', { name: en['home.settings'], exact: true })
    .click();
  await page.getByTestId('settings-manage-sources').click();
  await page.getByTestId('sources-modal').waitFor();
  await page.getByTestId('understand').waitFor();
  await page.getByTestId('check-updates').click();
  await page.getByTestId('net-ask').waitFor();
  await page.getByTestId('net-confirm').click();
  await page.getByTestId('upgrade-text-apply-en_ult').click();
  const confirm = page.getByTestId('upgrade-confirm');
  await confirm.waitFor();
  await confirm.getByTestId('upgrade-apply').click();
  await confirm.waitFor({ state: 'detached', timeout: 60_000 });
  const ult = (
    await (await fetch(`${env.door43.url}/api/v1/catalog/search?owner=unfoldingWord`)).json()
  ).data.find((entry) => entry.name === 'en_ult');
  await until(
    'en_ult is pinned at the fake release',
    () =>
      JSON.parse(fs.readFileSync(pinsPath(env), 'utf8')).extraScripture.find((p) =>
        p.repoPath.endsWith('unfoldingWord/en_ult'),
      )?.sha === ult.commit_sha,
    30_000,
  );
  const pinnedUlt = JSON.parse(fs.readFileSync(pinsPath(env), 'utf8')).extraScripture.find((p) =>
    p.repoPath.endsWith('unfoldingWord/en_ult'),
  );
  assert.ok(pinnedUlt?.version, 'pinned en_ult must carry a version');
  await page.keyboard.press('Escape');
  await page.getByTestId('sources-modal').waitFor({ state: 'detached' });
  fs.rmSync(ultDir(env), { recursive: true, force: true });
  assert.deepEqual(installs(env), []);
  await turnInternetOff(page);
  await page.getByTestId('project-switch').click();
  await page.getByTestId(`project-${BIBLE}`).waitFor();
  await env.door43.clear();
  return { commit_sha: pinnedUlt.sha, tag_name: pinnedUlt.version };
}

browserTest('j3_missing_pane_names_version_asks_internet_and_downloads_exact_pin', async () => {
  await withApp(async ({ page, env }) => {
    const ult = await prepareMissingUlt(page, env);
    const pinsBefore = fs.readFileSync(pinsPath(env));
    await openSample(page);

    // Understand names the missing pinned version and offers Download.
    const expectedName = rebuild['source.notInstalledNamed'].replace(
      '{name}',
      `ULT ${ult.tag_name}`,
    );
    await page.getByTestId('missing-source-name').first().waitFor();
    assert.equal(await page.getByTestId('missing-source-name').first().textContent(), expectedName);
    await page.getByTestId('pane-download-go').first().waitFor();

    // Translate shows the same named missing pane and Download button.
    await page.getByRole('tab', { name: en['nav.draft'], exact: true }).click();
    await page.getByTestId('missing-source-name').first().waitFor();
    assert.equal(await page.getByTestId('missing-source-name').first().textContent(), expectedName);

    // Check's gateway card names the missing version too.
    await page.getByRole('tab', { name: en['nav.check'], exact: true }).click();
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('ult-pane').waitFor();
    const checkMissing = page.getByTestId('ult-pane').getByTestId('missing-source-name');
    await checkMissing.waitFor();
    assert.equal(await checkMissing.textContent(), expectedName);

    // Offline click must ask first; Not now sends nothing.
    const download = page.getByTestId('ult-pane').getByTestId('pane-download-go');
    await download.click();
    const ask = page.getByTestId('net-ask');
    await ask.waitFor();
    assert.equal(await ask.getAttribute('data-kind'), 'sources');
    await page.getByTestId('net-cancel').click();
    await sleep(300);
    assert.deepEqual(
      (await env.door43.requests()).filter((r) => r.path.startsWith('/unfoldingWord/en_ult/')),
      [],
      'Not now sends no request',
    );

    // Confirming downloads the exact pinned commit and updates the pane with no reload.
    await download.click();
    await ask.waitFor();
    await page.getByTestId('net-confirm').click();
    await page.getByTestId('ult-pane-text').waitFor({ timeout: 60_000 });
    assert.equal(installs(env).length, 1);
    assert.equal(installs(env)[0].sha, ult.commit_sha);
    assert.deepEqual(fs.readFileSync(pinsPath(env)), pinsBefore, 'pin file unchanged');
  }, { door43: true });
});

browserTest('j3_missing_pane_failure_and_cancel_leave_nothing_installed_and_retry_available', async () => {
  await withApp(async ({ page, env }) => {
    const ult = await prepareMissingUlt(page, env);
    await openSample(page);

    // Switch to Translate and start a held download on ULT, then switch to the installed UST
    // tab: progress, bar, and Cancel must stay visible and cancelling there must stop the job.
    await page.getByRole('tab', { name: en['nav.draft'], exact: true }).click();
    await env.door43.clear();
    await env.door43.fault({
      method: 'GET',
      path: '/unfoldingWord/en_ult/',
      times: 1,
      fault: { type: 'hold' },
    });
    const go = page.getByTestId('pane-download-go').first();
    await go.waitFor();
    await go.click();
    await page.getByTestId('net-ask').waitFor();
    await page.getByTestId('net-confirm').click();
    const cancel = page.getByTestId('pane-download-cancel').first();
    await cancel.waitFor();
    await page.getByTestId('pane-download-progress').first().waitFor();
    await page.getByTestId('pane-download-bar').first().waitFor();
    assert.equal(await page.getByTestId('pane-download-go').count(), 0, 'Download hidden while running');
    await until('Door43 holds the pane download', async () => (await env.door43.held()) > 0);
    await page.getByTestId('source-tab-ust').click();
    await page.getByTestId('pane-download-progress').first().waitFor();
    await page.getByTestId('pane-download-bar').first().waitFor();
    const ustCancel = page.getByTestId('pane-download-cancel').first();
    await ustCancel.waitFor();
    await ustCancel.click();
    await env.door43.release();
    await page.getByTestId('source-tab-ult').click();
    const cancelled = page.getByTestId('pane-download-cancelled').first();
    await cancelled.waitFor({ timeout: 30_000 });
    assert.match(await cancelled.textContent(), new RegExp(`ULT ${ult.tag_name}`));
    assert.deepEqual(installs(env), [], 'cancelled download installs nothing');
    await go.waitFor();

    // Force a failing download (server 500): error shown, nothing installed, Download stays offered.
    await env.door43.fault({
      method: 'GET',
      path: '/unfoldingWord/en_ult/',
      times: 1,
      fault: { type: 'status', status: 500, message: 'server error' },
    });
    await go.click();
    const error = page.getByTestId('pane-download-error').first();
    await error.waitFor({ timeout: 30_000 });
    assert.match(await error.textContent(), new RegExp(`ULT ${ult.tag_name}`));
    assert.deepEqual(installs(env), [], 'failed download installs nothing');
    await go.waitFor();
  }, { door43: true });
});
