// J31 Update translationCore itself: "Check for a new version of translationCore" in the account
// menu (and the macOS app menu's "Check for Updates…"), against the fake Door43's GitHub
// (`/github`, which tc4 reads through `--test-github`). Nothing is asked of GitHub before the
// press and the internet's yes; "Not now" sends nothing; a newer release is downloaded with its
// progress, checked against the size and SHA-256 GitHub lists, and handed to the shell only on the
// press of its button; a download that does not match is refused and leaves no file.
//
// The shell is a stub (`window.tc4Shell`): `installUpdate` records what the page hands it and
// answers as the Linux shell does (CI is Linux, so tc4 offers the linux-x64 zip). The shell's own
// checks of the file and its close flow are tested in shell/test/update.test.cjs and
// shell/test/lifecycle.test.cjs.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_DOOR43_FAKE=target/debug/tc-door43-fake \
//     node --test parity/app/journeys/app-update.test.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { browserTest, openMenu, rebuildCatalog, sleep, trigger, until, withApp } from './kit.mjs';

const en = rebuildCatalog('en');
const OWNER = 'unfoldingWord';
const REPO_NAME = 'translationCore4';

/** The shell stub: `installUpdate` records its request and saves to a Downloads folder, as the
 * Linux shell answers; `onCheckForUpdates` keeps the macOS menu's listener for the test to call. */
const init = (context) => context.addInitScript(() => {
  window.tc4Shell = {
    installUpdate: (request) => {
      window.__tcInstall = request;
      const name = request.path.split(/[\\/]/).pop();
      return Promise.resolve({ ok: true, action: 'saved', file: `/home/translator/Downloads/${name}` });
    },
    onCheckForUpdates: (fn) => {
      window.__tcAppMenu = fn;
      return () => { window.__tcAppMenu = undefined; };
    },
  };
});
const opts = { door43: true, init };

const dialog = (page) => page.getByTestId('app-update-dialog');
const stateOf = (page) => dialog(page).getAttribute('data-state');
const githubRequests = async (door43) => (await door43.requests()).filter((r) => r.path.startsWith('/github'));
const updatesDir = (env) => path.join(env.appData, 'updates');
const filesIn = (dir) => (fs.existsSync(dir) ? fs.readdirSync(dir) : []);

/** The running build's version (`app/hello`), and the next patch version after it. */
async function versions(env) {
  const { build } = await env.call('app/hello', {});
  const [, major, minor, patch] = /^(\d+)\.(\d+)\.(\d+)/.exec(build.version);
  return { running: build.version, next: `${major}.${minor}.${Number(patch) + 1}` };
}

/** GitHub lists `version` as a stable release with all three platforms' installers; `linux`
 * sets the zip's bytes, digest and pace. Answers the zip's real size and SHA-256. */
async function publish(env, version, linux = {}) {
  const file = (platform) => `translationCore4-${version}-${platform}`;
  const { assets } = await env.door43.githubReleases({
    owner: OWNER,
    repo: REPO_NAME,
    releases: [{
      tag: `v${version}`, draft: false, prerelease: false,
      assets: [
        { name: file('windows-x64.exe'), bytes: 2048 },
        { name: file('macos-arm64-unsigned.pkg'), bytes: 2048 },
        { name: file('linux-x64.zip'), bytes: 300_000, ...linux },
      ],
    }],
  });
  return assets.find((a) => a.name === file('linux-x64.zip'));
}

/** Account menu → "Check for a new version of translationCore". */
async function openRow(page) {
  await openMenu(page);
  const row = page.getByTestId('account-app-update');
  assert.equal((await row.textContent()).trim(), en['account.appUpdate']);
  await row.click();
  await dialog(page).waitFor();
}

/** The internet question for GitHub, answered with `yes`. */
async function answer(page, yes) {
  await page.locator('[data-testid="net-ask"][data-kind="appUpdate"]').waitFor();
  await page.getByTestId(yes ? 'net-confirm' : 'net-cancel').click();
}

browserTest('the check asks first, and Not now sends nothing to GitHub', async () => {
  await withApp(async ({ page, env }) => {
    const { next } = await versions(env);
    await publish(env, next);
    await env.door43.clear();
    await openRow(page);
    await page.locator('[data-testid="net-ask"][data-kind="appUpdate"]').waitFor();
    assert.equal(await stateOf(page), 'checking');
    // Behind the question the dialog waits; it does not say GitHub is being asked.
    assert.equal(
      (await dialog(page).getByTestId('app-update-waiting').textContent()).trim(),
      en['appUpdate.waiting'],
    );
    assert.equal(await dialog(page).getByTestId('app-update-checking').count(), 0);
    assert.deepEqual(await githubRequests(env.door43), [], 'nothing before the answer');
    await answer(page, false);
    await dialog(page).waitFor({ state: 'detached' });
    assert.equal(await page.getByTestId('net-ask').count(), 0);
    assert.deepEqual(await githubRequests(env.door43), [], 'Not now sends nothing');
    assert.deepEqual(filesIn(updatesDir(env)), [], 'nothing was downloaded');
    assert.equal(await page.evaluate(() => window.__tcInstall), undefined);
  }, opts);
});

browserTest('a check closed while GitHub is slow asks nothing again when the internet goes off under it', async () => {
  await withApp(async ({ page, env }) => {
    const { next } = await versions(env);
    await publish(env, next);
    await env.door43.clear();
    const listing = `/github/repos/${OWNER}/${REPO_NAME}/releases`;
    await env.door43.fault({ method: 'GET', path: listing, times: 1, fault: { type: 'hold' } });
    await openRow(page);
    await answer(page, true);
    await until('GitHub holds the listing', async () => (await env.door43.held()) === 1);
    await page.getByTestId('app-update-not-now').click();
    await dialog(page).waitFor({ state: 'detached' });
    // The switch goes off before GitHub's answer arrives: tc4 reads it as NeedsInternet.
    await openMenu(page);
    await page.getByTestId('account-internet').click();
    await until('off', async () => (await trigger(page).getAttribute('data-internet')) === 'off');
    await page.keyboard.press('Escape');
    await env.door43.release();
    await until('the server is quiet', async () => !(await env.call('test/quiet', {})).busy);
    await sleep(500);
    assert.equal(await page.getByTestId('net-ask').count(), 0, 'the closed check asks nothing again');
    assert.equal(await dialog(page).count(), 0, 'the dialog stays closed');
    assert.deepEqual(
      (await githubRequests(env.door43)).map((r) => r.path),
      [listing],
      'the closed check sends nothing more',
    );
  }, opts);
});

browserTest('a newer release is offered, downloaded with progress, checked, and handed to the shell', async () => {
  await withApp(async ({ page, env }) => {
    const { running, next } = await versions(env);
    const zip = await publish(env, next, { paceMs: 50 });
    await env.door43.clear();
    await openRow(page);
    await answer(page, true);
    const offer = page.getByTestId('app-update-offer');
    await offer.waitFor();
    assert.equal(await offer.getAttribute('data-version'), next);
    assert.equal(
      (await page.getByTestId('app-update-available').textContent()).trim(),
      en['appUpdate.available'].replace('{version}', next).replace('{current}', running),
    );
    await page.getByTestId('app-update-notes').waitFor();
    // The check read the listing and nothing else.
    assert.deepEqual(
      (await githubRequests(env.door43)).map((r) => [r.method, r.path]),
      [['GET', `/github/repos/${OWNER}/${REPO_NAME}/releases`]],
    );
    await page.getByTestId('app-update-download').click();
    // The bar shows the bytes as they come (64 KiB every 50 ms).
    await until('the download shows progress', async () => {
      const state = await stateOf(page);
      if (state === 'ready') return true;
      const done = Number(await page.getByTestId('app-update-progress').getAttribute('data-done').catch(() => '0'));
      return state === 'downloading' && done > 0;
    });
    const ready = page.getByTestId('app-update-ready');
    await ready.waitFor();
    assert.equal(await ready.getAttribute('data-installer'), 'linuxZip');
    assert.equal(
      (await ready.textContent()).trim(),
      en['appUpdate.ready.linux'].replace('{version}', next),
    );
    // Downloaded and checked, but nothing is handed to the shell before the press.
    assert.equal(await page.evaluate(() => window.__tcInstall), undefined);
    const kept = filesIn(updatesDir(env));
    assert.deepEqual(kept, [zip.name], 'the verified installer is kept under its own name');
    const bytes = fs.readFileSync(path.join(updatesDir(env), zip.name));
    assert.equal(bytes.length, zip.size);
    assert.equal(crypto.createHash('sha256').update(bytes).digest('hex'), zip.sha256);

    const install = page.getByTestId('app-update-install');
    assert.equal((await install.textContent()).trim(), en['appUpdate.saveToDownloads']);
    await install.click();
    const saved = page.getByTestId('app-update-saved');
    await saved.waitFor();
    const handed = await page.evaluate(() => window.__tcInstall);
    assert.equal(path.dirname(handed.path), updatesDir(env), 'the path is inside the updates folder');
    assert.equal(path.basename(handed.path), zip.name);
    assert.equal(handed.sha256, zip.sha256);
    assert.equal(handed.size, zip.size);
    assert.equal(handed.version, next);
    assert.equal(
      (await saved.textContent()).trim(),
      en['appUpdate.saved'].replace('{version}', next).replace('{file}', `/home/translator/Downloads/${zip.name}`),
    );
    // Only the listing and the one installer, through GitHub's redirect, were asked for: the
    // download listed the releases again before it started.
    const asked = (await githubRequests(env.door43)).map((r) => r.path);
    assert.ok(asked.every((p) => p === `/github/repos/${OWNER}/${REPO_NAME}/releases` || p.endsWith(`/${zip.name}`)), asked.join(', '));
    assert.ok(asked.some((p) => p === `/github/${OWNER}/${REPO_NAME}/releases/download/v${next}/${zip.name}`), asked.join(', '));
    await page.getByTestId('app-update-close').click();
    await dialog(page).waitFor({ state: 'detached' });
  }, opts);
});

browserTest('without the shell the offer points to the download page and downloads nothing', async () => {
  // No `init`: the page has no `window.tc4Shell`, as in a browser, so nothing could install or
  // save an installer it downloaded.
  await withApp(async ({ page, env }) => {
    const { next } = await versions(env);
    await publish(env, next);
    await env.door43.clear();
    const asked = [];
    page.on('request', (request) => asked.push(new URL(request.url()).pathname));
    assert.equal(await page.evaluate(() => typeof window.tc4Shell), 'undefined');
    await openRow(page);
    await answer(page, true);
    const offer = page.getByTestId('app-update-offer');
    await offer.waitFor();
    assert.equal(await offer.getAttribute('data-version'), next);
    assert.equal(await stateOf(page), 'offer');
    const downloadPage = dialog(page).getByTestId('app-update-download-page');
    await downloadPage.waitFor();
    assert.equal((await downloadPage.textContent()).trim(), en['appUpdate.downloadPage']);
    assert.equal(await dialog(page).getByTestId('app-update-download').count(), 0, 'no download button');
    await until('the server is quiet', async () => !(await env.call('test/quiet', {})).busy);
    assert.deepEqual(asked.filter((p) => p.endsWith('/app/downloadUpdate')), [], 'no app/downloadUpdate request');
    assert.deepEqual(
      (await githubRequests(env.door43)).map((r) => r.path),
      [`/github/repos/${OWNER}/${REPO_NAME}/releases`],
      'only the listing was read',
    );
    assert.deepEqual(filesIn(updatesDir(env)), [], 'nothing was downloaded');
    await page.getByTestId('app-update-not-now').click();
    await dialog(page).waitFor({ state: 'detached' });
  }, { door43: true });
});

browserTest('a download whose digest does not match is refused and leaves no file', async () => {
  await withApp(async ({ page, env }) => {
    const { next } = await versions(env);
    await publish(env, next, { digest: 'wrong' });
    await openRow(page);
    await answer(page, true);
    await page.getByTestId('app-update-download').click();
    const error = page.getByTestId('app-update-error');
    await error.waitFor();
    assert.equal(await stateOf(page), 'downloadFailed');
    assert.equal((await error.textContent()).trim(), en['appUpdate.error.mismatch']);
    assert.deepEqual(filesIn(updatesDir(env)), [], 'the file was removed');
    // The download page is a link under the message, so the footer keeps two buttons, and
    // every button is drawn inside the dialog (three in a row did not fit its width).
    await dialog(page).getByTestId('app-update-download-page').waitFor();
    const outside = await dialog(page).evaluate((root) => {
      // The dialog's card: the DS Modal's surface, which clips what does not fit.
      const card = root.querySelector('[role="dialog"]').firstElementChild;
      const c = card.getBoundingClientRect();
      return [...card.querySelectorAll('button')]
        .filter((b) => { const r = b.getBoundingClientRect(); return r.left < c.left || r.right > c.right; })
        .map((b) => b.textContent.trim() || b.getAttribute('aria-label'));
    });
    assert.deepEqual(outside, [], 'every button is drawn inside the dialog');
    assert.equal(await page.getByTestId('app-update-install').count(), 0, 'nothing to install');
    assert.equal(await page.evaluate(() => window.__tcInstall), undefined);
    await page.getByTestId('app-update-close').click();
    await dialog(page).waitFor({ state: 'detached' });
  }, opts);
});

browserTest('the newest version says so', async () => {
  await withApp(async ({ page, env }) => {
    const { running } = await versions(env);
    await publish(env, running);
    // The macOS app menu's "Check for Updates…" opens the same dialog.
    await until('the page listens to the app menu', () => page.evaluate(() => typeof window.__tcAppMenu === 'function'));
    await page.evaluate(() => window.__tcAppMenu());
    await dialog(page).waitFor();
    await answer(page, true);
    const current = page.getByTestId('app-update-current');
    await current.waitFor();
    assert.equal((await current.textContent()).trim(), en['appUpdate.current'].replace('{version}', running));
    assert.equal(await page.getByTestId('app-update-download').count(), 0);
    // The internet is on now: the account menu's row asks nothing and answers the same.
    await page.getByTestId('app-update-close').click();
    await dialog(page).waitFor({ state: 'detached' });
    await openRow(page);
    await current.waitFor();
    assert.equal(await page.getByTestId('net-ask').count(), 0);
    await page.keyboard.press('Escape');
    await dialog(page).waitFor({ state: 'detached' });
  }, opts);
});

browserTest('cancel stops the download and leaves no file', async () => {
  await withApp(async ({ page, env }) => {
    const { next } = await versions(env);
    // 64 chunks of 64 KiB, one every 200 ms: about 13 s, still running when Cancel lands.
    await publish(env, next, { bytes: 4_194_304, paceMs: 200 });
    await openRow(page);
    await answer(page, true);
    await page.getByTestId('app-update-download').click();
    await until('some bytes arrived', async () => Number(await page.getByTestId('app-update-progress').getAttribute('data-done')) > 0);
    const cancel = page.getByTestId('app-update-cancel');
    await until('Cancel can be pressed', async () => !(await cancel.isDisabled()));
    await cancel.click();
    await dialog(page).waitFor({ state: 'detached' });
    await until('the part file is gone', async () => filesIn(updatesDir(env)).length === 0);
    // Opening again finds nothing held: it checks again.
    await openRow(page);
    await page.getByTestId('app-update-offer').waitFor();
    assert.deepEqual(filesIn(updatesDir(env)), []);
    assert.equal(await page.evaluate(() => window.__tcInstall), undefined);
  }, opts);
});
