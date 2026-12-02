'use strict';

// The window as tC4 frames it on each system, its menu keys, the text menu, and the feedback
// send without a help-desk key (card G1 step 7). A system's frame test exists only on that
// system: CI runs the file on all three, and a skipped test would fail its zero-skip check.

const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const h = require('./harness.cjs');

// OS input belongs on an isolated runner, since it changes foreground focus and loaded layouts.
if (process.platform === 'win32' && process.env.GITHUB_ACTIONS === 'true') h.shellTest('spanish_layout_native_zoom_keys', async () => {
  const app = await h.launch(h.appDataDir('spanish-zoom'));
  const nativeKeys = (...args) => execFileSync('powershell.exe', ['-NoProfile', '-File', path.join(__dirname, 'spanish-keys.ps1'), ...args], { windowsHide: true, timeout: 15000, encoding: 'utf8' });
  let handle;
  let snapshot;
  try {
    await h.home(app);
    handle = await app.evaluate(({ BrowserWindow }) => {
      const win = BrowserWindow.getAllWindows()[0];
      win.focus();
      win.webContents.focus();
      win.webContents.on('before-input-event', (_e, input) => {
        if (input.type === 'keyDown' && input.key !== 'Control') globalThis.zoomInput = input;
      });
      return win.getNativeWindowHandle().readBigUInt64LE().toString();
    });
    snapshot = nativeKeys('-Window', handle, '-Snapshot').trim();
    for (const [key, expected] of [[0xbb, 0.5], [0x6b, 1], [0x6d, 0.5], [0xbd, 0], [0xbb, 0.5], [0x30, 0]]) {
      nativeKeys('-Window', handle, '-Key', String(key));
      await h.until(`INV-ZOOM-KEYS: native ${key}`, () => app.evaluate(({ BrowserWindow }, expected) => BrowserWindow.getAllWindows()[0].webContents.getZoomLevel() === expected, expected), 10000);
      const input = await app.evaluate(() => globalThis.zoomInput);
      assert.equal(input.control, true, 'INV-ZOOM-KEYS: Ctrl is held');
      assert.equal(input.shift, false, 'INV-ZOOM-KEYS: Spanish plus needs no Shift');
    }
  } finally {
    try {
      if (snapshot) {
        nativeKeys('-Window', handle, '-Restore', snapshot);
        assert.deepEqual(JSON.parse(nativeKeys('-Window', handle, '-Snapshot')), JSON.parse(snapshot),
          'INV-ZOOM-KEYS: native test restores the original keyboard layouts');
      }
    } finally {
      await h.finish(app);
    }
  }
});

h.shellTest('zoom_keys_follow_the_layout_and_numeric_keypad', async () => {
  const app = await h.launch(h.appDataDir('zoom-keys'));
  try {
    await h.home(app);
    for (const [keyCode, expected] of [['+', 0.5], ['numadd', 1], ['numsub', 0.5], ['-', 0], ['+', 0.5], ['0', 0]]) {
      const level = await app.evaluate(async ({ BrowserWindow }, keyCode) => {
        const contents = BrowserWindow.getAllWindows()[0].webContents;
        const modifiers = [process.platform === 'darwin' ? 'meta' : 'control'];

        contents.sendInputEvent({ type: 'keyDown', keyCode, modifiers });
        contents.sendInputEvent({ type: 'keyUp', keyCode, modifiers });
        await new Promise((resolve) => setImmediate(resolve));
        return contents.getZoomLevel();
      }, keyCode);
      assert.equal(level, expected, `INV-ZOOM-KEYS: ${keyCode}`);
    }
  } finally {
    await h.finish(app);
  }
});

const frame = (app, page) =>
  Promise.all([
    page.evaluate(() => ({
      titleBar: document.documentElement.dataset.titleBar || null,
      overlay: Boolean(navigator.windowControlsOverlay && navigator.windowControlsOverlay.visible),
    })),
    app.evaluate(({ BrowserWindow }) => {
      const win = BrowserWindow.getAllWindows()[0];
      return {
        menuBar: win.isMenuBarVisible(),
        buttons: process.platform === 'darwin' ? win.getWindowButtonPosition() : null,
      };
    }),
  ]).then(([page, win]) => ({ ...page, ...win }));

// The application menu's View and Window items, and what running them does.
async function menuKeys(app) {
  return app.evaluate(async ({ Menu, BrowserWindow }) => {
    const win = BrowserWindow.getAllWindows()[0];
    const items = Menu.getApplicationMenu().items.flatMap((menu) => menu.submenu.items);
    const find = (key) => items.find((i) => i.accelerator === key || i.role === key);
    // Since Electron 44 a role item also reports its default accelerator, so both are read.
    const keys = items.flatMap((i) => [i.accelerator, i.role]).filter(Boolean);
    const zoom = [];
    find('zoomin').click(undefined, win, win.webContents);
    zoom.push(win.webContents.getZoomLevel());
    find(process.platform === 'darwin' ? 'Cmd+0' : 'Ctrl+0').click(undefined, win, win.webContents);
    zoom.push(win.webContents.getZoomLevel());
    find('zoomout').click(undefined, win, win.webContents);
    zoom.push(win.webContents.getZoomLevel());
    win.webContents.setZoomLevel(0);
    const reloaded = new Promise((resolve) => win.webContents.once('did-finish-load', () => resolve(true)));
    find(process.platform === 'darwin' ? 'Cmd+R' : 'Ctrl+R').click(undefined, win, win.webContents);
    return { keys, zoom, reloaded: await Promise.race([reloaded, new Promise((r) => setTimeout(() => r(false), 30000))]) };
  });
}

function assertKeys(got) {
  const mod = process.platform === 'darwin' ? 'Cmd' : 'Ctrl';
  for (const key of [`${mod}+0`, 'zoomin', 'zoomout', `${mod}+R`]) assert.ok(got.keys.includes(key), `${key} in ${got.keys}`);
  assert.ok(got.zoom[0] > 0, 'zoom in');
  assert.equal(got.zoom[1], 0, 'default zoom');
  assert.ok(got.zoom[2] < 0, 'zoom out');
  assert.equal(got.reloaded, true, 'reload');
}

// Windows and Linux alike: the controls draw over the header, and no menu row shows (#639, #642).
async function noNativeBar() {
  const dir = h.appDataDir('frame');
  const app = await h.launch(dir);
  try {
    const page = await h.home(app);
    const got = await frame(app, page);
    assert.equal(got.titleBar, 'overlay');
    assert.equal(got.overlay, true, 'the window controls draw over the header');
    if (process.platform === 'linux') assert.equal(got.menuBar, false, 'no menu row');
    assertKeys(await menuKeys(app));
  } finally {
    await h.finish(app);
  }
}

if (process.platform === 'win32') h.shellTest('windows_window_has_no_native_bar_and_keeps_zoom_and_reload', noNativeBar);
if (process.platform === 'linux') h.shellTest('linux_window_has_no_native_bar_and_keeps_zoom_and_reload', noNativeBar);

if (process.platform === 'win32' || process.platform === 'linux') {
  h.shellTest('title_bar_overlay_matches_header_height_across_zoom_levels', async () => {
    const app = await h.launch(h.appDataDir('zoom-overlay'));
    try {
      const page = await h.home(app);
      const sendZoomKey = (keyCode) =>
        app.evaluate(async ({ BrowserWindow }, keyCode) => {
          const contents = BrowserWindow.getAllWindows()[0].webContents;
          contents.sendInputEvent({ type: 'keyDown', keyCode, modifiers: ['control'] });
          contents.sendInputEvent({ type: 'keyUp', keyCode, modifiers: ['control'] });
          await new Promise((resolve) => setImmediate(resolve));
        }, keyCode);

      const measure = () =>
        page.evaluate(() => {
          const header = document.querySelector('header').getBoundingClientRect();
          const wco = navigator.windowControlsOverlay.getTitlebarAreaRect();
          const diff = +(wco.bottom - header.bottom).toFixed(2);
          return {
            aligned: header.top === 0 && wco.y === 0 && Math.abs(diff) <= 2,
            headerTop: header.top,
            headerBottom: header.bottom,
            wcoY: wco.y,
            wcoBottom: wco.bottom,
            diff,
          };
        });

      const assertAligned = async (expectedLevel, label) => {
        await h.until(
          `INV-TITLEBAR-OVERLAY-FOLLOWS-ZOOM: ${label} zoom ${expectedLevel}`,
          () => app.evaluate(({ BrowserWindow }, expected) => BrowserWindow.getAllWindows()[0].webContents.getZoomLevel() === expected, expectedLevel),
          10000,
        );
        let last;
        try {
          await h.until(
            `INV-TITLEBAR-OVERLAY-FOLLOWS-ZOOM: ${label} overlay aligns`,
            async () => (last = await measure()).aligned,
            5000,
          );
        } catch (error) {
          throw new Error(
            `INV-TITLEBAR-OVERLAY-FOLLOWS-ZOOM: ${label} (level ${expectedLevel}): headerBottom=${last?.headerBottom}, wcoBottom=${last?.wcoBottom}, diff=${last?.diff}`,
            { cause: error },
          );
        }
      };

      await assertAligned(0, 'default');
      for (const expected of [-0.5, -1, -1.5, -2]) {
        await sendZoomKey('-');
        await assertAligned(expected, 'zoom out');
      }

      await page.reload({ waitUntil: 'domcontentloaded' });
      await page.getByTestId('account-menu').waitFor({ timeout: 60000 });
      await assertAligned(-2, 'after reload at -2');

      await sendZoomKey('0');
      await assertAligned(0, 'reset to 0');

      for (const expected of [0.5, 1, 1.5, 2]) {
        await sendZoomKey('+');
        await assertAligned(expected, 'zoom in');
      }

      await sendZoomKey('0');
      await assertAligned(0, 'reset before menu zoomOut');

      await app.evaluate(({ Menu, BrowserWindow }) => {
        const win = BrowserWindow.getAllWindows()[0];
        const items = Menu.getApplicationMenu().items.flatMap((m) => m.submenu.items);
        items.find((i) => i.role === 'zoomout').click(undefined, win, win.webContents);
      });
      await assertAligned(-0.5, 'menu zoomOut');

      await sendZoomKey('0');
      await assertAligned(0, 'final reset');
    } finally {
      await h.finish(app);
    }
  });
}

// tC4 #525: Electronite takes the system's language, and with none saved the app starts in it. On
// Linux the system's language is the environment's, so a run can set it.
if (process.platform === 'linux') {
  h.shellTest('linux_first_launch_starts_in_the_system_language', async () => {
    const dir = h.appDataDir('system-language');
    const app = await h.launch(dir, { env: { LANG: 'fr_FR.UTF-8', LANGUAGE: 'fr', LC_ALL: '' } });
    try {
      const page = await h.home(app);
      const languages = await page.evaluate(() => navigator.languages);
      assert.equal(languages[0].split('-')[0], 'fr', `navigator.languages: ${languages}`);
      await h.until('the page in French', () => page.evaluate(() => document.documentElement.lang === 'fr'));
    } finally {
      await h.finish(app);
    }
  });
}

if (process.platform === 'darwin') {
  h.shellTest('macos_window_hides_the_frame_and_centres_the_traffic_lights', async () => {
    const dir = h.appDataDir('frame');
    const app = await h.launch(dir);
    try {
      const page = await h.home(app);
      const got = await frame(app, page);
      assert.equal(got.titleBar, 'hidden');
      assert.deepEqual(got.buttons, { x: 20, y: 21 });
      assertKeys(await menuKeys(app));
    } finally {
      await h.finish(app);
    }
  });
}

h.shellTest(
  'a_text_field_right_click_offers_cut_copy_paste',
  async () => {
    const dir = h.appDataDir('text-menu');
    const app = await h.launch(dir, { hooks: true });
    try {
      const page = await h.home(app);
      await app.evaluate(({ Menu }) => {
        globalThis.__menus = [];
        const build = Menu.buildFromTemplate.bind(Menu);
        Menu.buildFromTemplate = (template) => {
          const menu = build(template);
          if (template.some((i) => i.role === 'cut')) {
            globalThis.__menus.push(template.map((i) => i.role));
            menu.popup = () => {};
          }
          return menu;
        };
      });
      await page.evaluate(() => {
        location.href = `/?probe=fields#t=${sessionStorage.getItem('tc4.token')}`;
      });
      const field = page.locator('[data-testid="probe-field-a"][data-ready="true"]');
      await field.waitFor({ timeout: 60000 });
      await page.locator('body').click({ button: 'right', position: { x: 2, y: 2 } });
      await field.click({ button: 'right' });
      await h.until('the text menu', async () => (await app.evaluate(() => globalThis.__menus.length)) > 0, 30000);
      assert.deepEqual(await app.evaluate(() => globalThis.__menus), [['cut', 'copy', 'paste', 'selectAll']], 'only the text field has the menu');
    } finally {
      await h.finish(app);
    }
  },
  { hooks: true },
);

// The title the page gives a download's Save dialog in language `id`: that language's catalog
// text, or English's while the key is pending there (crates/tc-ui/assets/i18n-rebuild/README.md).
const SAVE_TITLE_KEY = 'export.saveDialogTitle';
const rebuildCatalog = (id) => JSON.parse(fs.readFileSync(path.join(h.REPO, 'crates', 'tc-ui', 'assets', 'i18n-rebuild', `${id}.json`), 'utf8'));
const saveTitleIn = (id) => rebuildCatalog(id)[SAVE_TITLE_KEY] ?? rebuildCatalog('en')[SAVE_TITLE_KEY];

// #833.2, #1098: the title is never the download's internal address, and it follows the app
// language with no restart. While the Arabic text is pending it equals the English, so the test
// also counts what the page sends: once when it starts, and again when the language changes.
h.shellTest('download_save_dialog_has_a_readable_title', async () => {
  const dir = h.appDataDir('download-title');
  const app = await h.launch(dir);
  try {
    const page = await h.home(app);
    await app.evaluate(({ ipcMain, session }) => {
      globalThis.__downloadSaveTitles = [];
      globalThis.__sentSaveTitles = [];
      ipcMain.on('shell:setSaveTitle', (_e, title) => globalThis.__sentSaveTitles.push(title));
      session.defaultSession.on('will-download', (_e, item) => {
        globalThis.__downloadSaveTitles.push(item.getSaveDialogOptions().title);
        item.cancel();
      });
    });
    const sent = () => app.evaluate(() => globalThis.__sentSaveTitles);
    // A download from the page, and the title its Save dialog was given.
    const titleOfADownload = async () => {
      const before = await app.evaluate(() => globalThis.__downloadSaveTitles.length);
      await page.evaluate(() => {
        const link = document.createElement('a');
        link.href = '/help/al-open.html';
        link.download = 'al-open.html';
        document.body.append(link);
        link.click();
        link.remove();
      });
      await h.until('the download dialog options', async () => (await app.evaluate(() => globalThis.__downloadSaveTitles.length)) > before, 30000);
      return app.evaluate((i) => globalThis.__downloadSaveTitles[i], before);
    };

    // Loaded again, so the page's first send comes after the recorder.
    await page.reload();
    await page.getByTestId('account-menu').waitFor({ timeout: 60000 });
    await h.until('the page sent its English title', async () => (await sent()).length > 0);
    assert.ok((await sent()).every((title) => title === saveTitleIn('en')), 'INV-SAVE-TITLE-FOLLOWS-THE-APP-LANGUAGE: the page sends its English title when it starts');
    assert.equal(await titleOfADownload(), saveTitleIn('en'));
    const sentBefore = (await sent()).length;

    // The App language dialog, as a person uses it.
    await page.getByTestId('account-menu').click();
    await page.getByTestId('account-menu-panel').waitFor();
    await page.getByTestId('account-language').click();
    await page.getByTestId('language-dialog').waitFor();
    await page.getByTestId('language-select').click();
    await page.getByRole('listbox').getByRole('option', { name: 'العربية', exact: true }).click();
    await page.getByTestId('language-apply').click();
    await h.until('the dialog closes', async () => (await page.getByTestId('language-dialog').count()) === 0);
    await h.until('the page in Arabic', () => page.evaluate(() => document.documentElement.lang === 'ar'));
    await h.until('the page sent its title again', async () => (await sent()).length > sentBefore);
    assert.equal((await sent()).at(-1), saveTitleIn('ar'), 'INV-SAVE-TITLE-FOLLOWS-THE-APP-LANGUAGE: the page sends the Arabic title');
    assert.equal(await titleOfADownload(), saveTitleIn('ar'), 'INV-SAVE-TITLE-FOLLOWS-THE-APP-LANGUAGE: the dialog is titled in Arabic');
  } finally {
    await h.finish(app);
  }
});

h.shellTest('feedback_send_without_a_key_answers_not_configured', async () => {
  const dir = h.appDataDir('feedback');
  const app = await h.launch(dir);
  try {
    const page = await h.home(app);
    const report = { category: 'Bug', message: 'x', name: '', email: '', version: '4.0.0', attachment: '' };
    // The internet switch is off at every launch: the shell sends nothing.
    assert.deepEqual(await page.evaluate((r) => window.tc4Shell.feedbackSend(r), report), { ok: false, reason: 'offline' });
    const on = await page.evaluate(async (request) => {
      const headers = { 'X-Tc-Token': sessionStorage.getItem('tc4.token'), 'X-Tc-Api': '1', 'Content-Type': 'application/json' };
      return (await fetch('/api/v1/net/set', { method: 'POST', headers, body: JSON.stringify({ request, on: true }) })).status;
    }, crypto.randomBytes(16).toString('hex'));
    assert.equal(on, 200);
    assert.deepEqual(await page.evaluate((r) => window.tc4Shell.feedbackSend(r), report), { ok: false, reason: 'not-configured' });
    assert.equal(await page.evaluate(() => window.tc4Shell.platform), process.platform);
  } finally {
    await h.finish(app);
  }
});
