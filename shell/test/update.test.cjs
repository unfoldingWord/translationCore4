'use strict';

// The app's own install (J31; SHELL.md item 12): the names, the launch, and the file check the
// shell makes before it runs or copies an installer, on real files in temporary folders.

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const lib = require('../lib.cjs');
const update = require('../update.cjs');

const VERSION = '4.2.0';
const NAMES = {
  win32: `translationCore4-${VERSION}-windows-x64.exe`,
  darwin: `translationCore4-${VERSION}-macos-arm64-unsigned.pkg`,
  linux: `translationCore4-${VERSION}-linux-x64.zip`,
};
// tc4's `installer` value for each platform, from lib.cjs, which
// crates/tc-ui/tests/app/shell_contract.rs ties to tc-api's InstallerKind.
const INSTALLER = Object.fromEntries(['win32', 'darwin', 'linux'].map((p) => [p, lib.installerOf(p).installer]));
// tc4's reply to `app/updateStatus` as tc-api serializes it: crates/tc-api/tests/golden.rs pins
// this file to the Rust types, so a renamed variant, field or installer fails here too.
const GOLDEN_STATUS = require('../../crates/tc-api/tests/golden/endpoints/app/updateStatus.json');
const BYTES = Buffer.from('an installer, as tc4 downloaded and checked it\n');
const SHA = crypto.createHash('sha256').update(BYTES).digest('hex');

// A temporary app-data folder with `updates/` and the installer of `platform` in it.
function setUp(platform = 'linux') {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'tc4-update-'));
  const updates = path.join(root, lib.UPDATES_FOLDER);
  fs.mkdirSync(updates);
  const file = path.join(updates, NAMES[platform]);
  fs.writeFileSync(file, BYTES);
  const request = { path: file, sha256: SHA, size: BYTES.length, version: VERSION };
  return { root, updates, file, request, done: () => fs.rmSync(root, { recursive: true, force: true }) };
}

// tc4's answer to `app/updateStatus` when it holds `request` for `platform`.
const ready = (request, platform = 'linux', over = {}) => ({
  type: 'ready',
  value: { ...request, fileName: path.basename(request.path), installer: INSTALLER[platform], ...over },
});

// The check as the shell makes it, with tc4 holding exactly the request unless `status` says.
const check = (updatesDir, request, platform = 'linux', status = ready(request, platform)) =>
  update.checkInstaller({ updatesDir, platform, request, status });

// A symbolic link, or null where this system will not make one.
function symlink(target, at, type) {
  try {
    fs.symlinkSync(target, at, type);
    return at;
  } catch (_) {
    return null;
  }
}

test('the_installer_names_follow_the_release_files', () => {
  for (const platform of ['win32', 'darwin', 'linux']) assert.equal(lib.installerName(platform, VERSION, NAMES[platform]), true, platform);
  assert.equal(lib.installerName('darwin', VERSION, `translationCore4-${VERSION}-macos-arm64.pkg`), true, 'a signed pkg');
  assert.equal(lib.installerName('win32', '4.1.0-preview2', 'translationCore4-4.1.0-preview2-windows-x64.exe'), true);
  assert.equal(lib.installerName('linux', '4.2.0+b7', 'translationCore4-4.2.0+b7-linux-x64.zip'), true, 'build metadata is part of the name');
  const refused = [
    ['win32', VERSION, `translationCore4-${VERSION}-windows-x64-unsigned.exe`],
    ['win32', VERSION, NAMES.linux],
    ['linux', VERSION, NAMES.win32],
    ['darwin', VERSION, `translationCore4-${VERSION}-macos-x64.pkg`],
    ['linux', '4.1.0', NAMES.linux],
    ['linux', '4.2.0.0', 'translationCore4-4.2.0.0-linux-x64.zip'],
    ['linux', 'v4.2.0', 'translationCore4-v4.2.0-linux-x64.zip'],
    ['linux', '4.2.0', `${NAMES.linux}.part`],
    ['linux', '4.2.0', `x${NAMES.linux}`],
    ['linux', '4.2', 'translationCore4-4.2-linux-x64.zip'],
    ['linux', '4.2.0', `../${NAMES.linux}`],
    ['freebsd', VERSION, NAMES.linux],
    ['linux', null, NAMES.linux],
  ];
  // A dot in the version is a dot, not any character.
  refused.push(['linux', '4.2.0', 'translationCore4-4x2x0-linux-x64.zip']);
  for (const [platform, version, name] of refused) assert.equal(lib.installerName(platform, version, name), false, `${platform} ${version} ${name}`);
});

test('the_ready_status_the_shell_reads_is_tc4s_golden_reply', () => {
  // main.cjs `query` hands the shell the ok reply's value.
  assert.equal(GOLDEN_STATUS.reply.type, 'ok');
  const status = GOLDEN_STATUS.reply.value;
  const { path: file, sha256, size, version } = status.value;
  const request = lib.installRequest({ path: file, sha256, size, version });
  assert.notEqual(request, null, 'the page sends tc4 values back as a request the shell accepts');
  assert.equal(lib.readyMatches(status, request, 'linux'), true, 'tc4 Ready, as serialized, is the request');
  assert.equal(lib.readyMatches(status, request, 'win32'), false, 'a Linux zip is no Windows installer');
  // The status these tests make by hand has the shape tc4 sends.
  const made = ready(request, 'linux');
  assert.equal(made.type, status.type);
  assert.deepEqual(Object.keys(made.value).sort(), Object.keys(status.value).sort());
});

test('an_unsigned_windows_installer_is_refused', async () => {
  const t = setUp('win32');
  try {
    const unsigned = path.join(t.updates, `translationCore4-${VERSION}-windows-x64-unsigned.exe`);
    fs.renameSync(t.file, unsigned);
    const request = { ...t.request, path: unsigned };
    assert.deepEqual(await check(t.updates, request, 'win32'), { ok: false, reason: 'refused' });
    fs.renameSync(unsigned, t.file);
    assert.equal((await check(t.updates, t.request, 'win32')).ok, true, 'the signed one is taken');
  } finally {
    t.done();
  }
});

test('the_launch_plan_follows_the_platform', () => {
  assert.deepEqual(lib.installerOf('win32'), { installer: 'windowsExe', kind: 'exe' });
  assert.deepEqual(lib.installerOf('darwin'), { installer: 'macosPkg', kind: 'pkg' });
  assert.deepEqual(lib.installerOf('linux'), { installer: 'linuxZip', kind: 'zip' });
  assert.equal(lib.installerOf('freebsd'), null);
  assert.equal(lib.installerOf('constructor'), null);
  const exe = 'C:\\Users\\Ana\\AppData\\Roaming\\translationCore4\\updates\\translationCore4-4.2.0-windows-x64.exe';
  // Inno Setup's own wizard, with no flags; detached, so it outlives the shell (AD39).
  assert.deepEqual(lib.launchPlan(lib.installerOf('win32').kind, exe), {
    how: 'spawn',
    command: exe,
    args: [],
    options: { detached: true, stdio: 'ignore', windowsHide: false },
  });
  const pkg = '/Users/ana/Library/Application Support/translationCore4/updates/translationCore4-4.2.0-macos-arm64-unsigned.pkg';
  assert.deepEqual(lib.launchPlan(lib.installerOf('darwin').kind, pkg), {
    how: 'execFile',
    command: '/usr/bin/open',
    args: ['-b', 'com.apple.installer', pkg],
  });
  // Linux has no in-place install: nothing is launched, the zip is copied to Downloads.
  assert.equal(lib.launchPlan(lib.installerOf('linux').kind, '/x/updates/a.zip'), null);
  assert.equal(lib.launchPlan('exe', ''), null);
  assert.equal(lib.launchPlan(undefined, exe), null);
});

test('a_ready_installer_inside_the_updates_folder_is_accepted', async () => {
  for (const platform of ['win32', 'darwin', 'linux']) {
    const t = setUp(platform);
    try {
      assert.deepEqual(await check(t.updates, t.request, platform), { ok: true, file: t.file, name: NAMES[platform] }, platform);
    } finally {
      t.done();
    }
  }
});

test('an_installer_outside_the_updates_folder_or_with_a_wrong_name_size_or_digest_is_refused', async () => {
  const t = setUp('linux');
  const refused = { ok: false, reason: 'refused' };
  try {
    // `..` in the path, even when it comes back to the same file, and when it leads out.
    const viaDots = `${t.updates}${path.sep}..${path.sep}${lib.UPDATES_FOLDER}${path.sep}${NAMES.linux}`;
    const outOf = `${t.updates}${path.sep}..${path.sep}${NAMES.linux}`;
    for (const p of [viaDots, outOf]) assert.deepEqual(await check(t.updates, { ...t.request, path: p }), refused, p);
    // A file next to the updates folder, in app data.
    const outside = path.join(t.root, NAMES.linux);
    fs.writeFileSync(outside, BYTES);
    assert.deepEqual(await check(t.updates, { ...t.request, path: outside }), refused, 'outside');
    // A relative path.
    const relative = path.relative(process.cwd(), t.file);
    assert.deepEqual(await check(t.updates, { ...t.request, path: relative }), refused, 'relative');
    assert.deepEqual(await check(t.updates, { ...t.request, path: NAMES.linux }), refused, 'a bare name');
    // A file in a subfolder.
    const sub = path.join(t.updates, 'sub');
    fs.mkdirSync(sub);
    fs.writeFileSync(path.join(sub, NAMES.linux), BYTES);
    assert.deepEqual(await check(t.updates, { ...t.request, path: path.join(sub, NAMES.linux) }), refused, 'subfolder');
    // A folder of the installer's name.
    const folder = setUp('linux');
    try {
      fs.rmSync(folder.file);
      fs.mkdirSync(folder.file);
      assert.deepEqual(await check(folder.updates, folder.request), refused, 'a folder');
    } finally {
      folder.done();
    }
    // A name of another version or platform.
    for (const name of [`translationCore4-4.1.0-linux-x64.zip`, NAMES.win32, NAMES.darwin]) {
      const other = path.join(t.updates, name);
      fs.writeFileSync(other, BYTES);
      assert.deepEqual(await check(t.updates, { ...t.request, path: other }), refused, name);
    }
    // A missing file.
    const missing = setUp('linux');
    missing.done();
    assert.deepEqual(await check(missing.updates, missing.request), refused, 'missing');
    // A wrong size or digest of the bytes on disk: tc4 and the page agree, the file does not.
    const changed = setUp('linux');
    try {
      fs.writeFileSync(changed.file, Buffer.concat([BYTES, Buffer.from('x')]));
      assert.deepEqual(await check(changed.updates, changed.request), { ok: false, reason: 'mismatch' }, 'longer');
      const same = Buffer.from(BYTES);
      same[0] ^= 1;
      fs.writeFileSync(changed.file, same);
      assert.deepEqual(await check(changed.updates, changed.request), { ok: false, reason: 'mismatch' }, 'same size, other bytes');
      fs.writeFileSync(changed.file, '');
      assert.deepEqual(await check(changed.updates, changed.request), { ok: false, reason: 'mismatch' }, 'empty');
    } finally {
      changed.done();
    }
  } finally {
    t.done();
  }
});

test('an_installer_reached_through_a_symbolic_link_is_refused', async (t) => {
  const s = setUp('linux');
  try {
    // The file itself is a link to an installer elsewhere.
    const elsewhere = path.join(s.root, 'elsewhere');
    fs.mkdirSync(elsewhere);
    const real = path.join(elsewhere, NAMES.linux);
    fs.writeFileSync(real, BYTES);
    fs.rmSync(s.file);
    if (!symlink(real, s.file, 'file')) {
      t.skip('this system does not make symbolic links');
      return;
    }
    assert.deepEqual(await check(s.updates, s.request), { ok: false, reason: 'refused' }, 'a linked file');
    // A folder link that leads out of the updates folder: `<app-data>/link/<name>`.
    const link = symlink(elsewhere, path.join(s.root, 'link'), 'dir');
    const viaLink = { ...s.request, path: path.join(link, NAMES.linux) };
    assert.deepEqual(await check(s.updates, viaLink), { ok: false, reason: 'refused' }, 'a linked folder');
    // A link inside the updates folder to a folder elsewhere.
    const inner = symlink(elsewhere, path.join(s.updates, 'inner'), 'dir');
    const viaInner = { ...s.request, path: path.join(inner, NAMES.linux) };
    assert.deepEqual(await check(s.updates, viaInner), { ok: false, reason: 'refused' }, 'a link inside the folder');
    // The updates folder's own path through a link is the same folder: its real file is taken.
    fs.rmSync(s.file);
    fs.writeFileSync(s.file, BYTES);
    const alias = symlink(s.updates, path.join(s.root, 'alias'), 'dir');
    assert.equal((await check(alias, s.request)).ok, true, 'the folder named through a link');
  } finally {
    s.done();
  }
});

test('a_request_that_differs_from_tc4s_ready_update_is_refused', async () => {
  const t = setUp('linux');
  try {
    const refused = { ok: false, reason: 'refused' };
    const statuses = [
      ['idle', { type: 'idle' }],
      ['downloading', { type: 'downloading', value: { version: VERSION, job: 'job-1' } }],
      ['no answer', null],
      ['a ready of another path', ready({ ...t.request, path: path.join(t.updates, `translationCore4-4.1.0-linux-x64.zip`) })],
      ['another sha256', ready({ ...t.request, sha256: 'b'.repeat(64) })],
      ['another size', ready({ ...t.request, size: BYTES.length + 1 })],
      ['another version', ready({ ...t.request, version: '4.2.1' })],
      ['another installer kind', ready(t.request, 'linux', { installer: 'windowsExe' })],
      ['a ready with no value', { type: 'ready' }],
    ];
    for (const [what, status] of statuses) assert.deepEqual(await check(t.updates, t.request, 'linux', status), refused, what);
    // The page's own values must be of their types, whatever tc4 says.
    const bad = [
      null,
      'x',
      { ...t.request, sha256: SHA.toUpperCase() },
      { ...t.request, sha256: SHA.slice(1) },
      { ...t.request, size: String(BYTES.length) },
      { ...t.request, size: 0 },
      { ...t.request, size: 1.5 },
      { ...t.request, version: 'v4.2.0' },
      { ...t.request, path: '' },
      { ...t.request, path: `${t.file}\0` },
    ];
    for (const request of bad) assert.deepEqual(await check(t.updates, request, 'linux', ready(t.request)), refused, JSON.stringify(request));
    assert.equal((await check(t.updates, t.request)).ok, true, 'and the same values are taken');
  } finally {
    t.done();
  }
});

test('the_directory_check_takes_only_a_direct_child', () => {
  const p = path.posix;
  assert.equal(lib.directChild('/a/updates', '/a/updates/x.zip', p), true);
  assert.equal(lib.directChild('/a/updates', '/a/updates', p), false);
  assert.equal(lib.directChild('/a/updates', '/a/updates/s/x.zip', p), false);
  assert.equal(lib.directChild('/a/updates', '/a/x.zip', p), false);
  assert.equal(lib.directChild('/a/updates', '/a/updates/../x.zip', p), false);
  const w = path.win32;
  assert.equal(lib.directChild('C:\\a\\updates', 'C:\\a\\updates\\x.exe', w), true);
  assert.equal(lib.directChild('C:\\a\\updates', 'D:\\a\\updates\\x.exe', w), false, 'another drive');
  assert.equal(lib.directChild('C:\\a\\updates', 'C:\\a\\updates\\s\\x.exe', w), false);
  assert.equal(lib.climbs('C:\\a\\updates\\..\\updates\\x.exe'), true);
  assert.equal(lib.climbs('/a/updates/../updates/x.zip'), true);
  assert.equal(lib.climbs('/a/updates/x..zip'), false);
});

test('the_linux_zip_is_copied_to_downloads_under_a_free_name', async () => {
  const t = setUp('linux');
  try {
    const downloads = path.join(t.root, 'Downloads');
    fs.mkdirSync(downloads);
    // A file of that name is already there: it is never overwritten.
    fs.writeFileSync(path.join(downloads, NAMES.linux), 'the translator\'s own file');
    const first = await update.copyToDownloads(t.file, downloads, NAMES.linux);
    assert.equal(first, path.join(downloads, `translationCore4-${VERSION}-linux-x64 (2).zip`));
    const second = await update.copyToDownloads(t.file, downloads, NAMES.linux);
    assert.equal(second, path.join(downloads, `translationCore4-${VERSION}-linux-x64 (3).zip`));
    assert.equal(fs.readFileSync(path.join(downloads, NAMES.linux), 'utf8'), 'the translator\'s own file');
    assert.deepEqual(fs.readFileSync(first), BYTES);
    assert.deepEqual(fs.readFileSync(second), BYTES);
    // No Downloads folder: nothing is made, and the answer says the copy failed.
    assert.equal(await update.copyToDownloads(t.file, path.join(t.root, 'none'), NAMES.linux), null);
    assert.equal(lib.nextDownloadsName('a.zip', 1), 'a.zip');
    assert.equal(lib.nextDownloadsName('a.zip', 12), 'a (12).zip');
    assert.equal(lib.nextDownloadsName('noext', 2), 'noext (2)');
  } finally {
    t.done();
  }
});

test('the_copy_gives_up_after_a_hundred_taken_names', async () => {
  const t = setUp('linux');
  try {
    const downloads = path.join(t.root, 'Downloads');
    fs.mkdirSync(downloads);
    for (let n = 1; n <= update.MAX_COPY_NAMES; n++) fs.writeFileSync(path.join(downloads, lib.nextDownloadsName(NAMES.linux, n)), 'taken');
    assert.equal(await update.copyToDownloads(t.file, downloads, NAMES.linux), null);
    assert.equal(fs.readdirSync(downloads).length, update.MAX_COPY_NAMES, 'nothing was written');
  } finally {
    t.done();
  }
});

// The bridge's installUpdate with the shell's state faked: what each platform does with a file
// that passed, and what it answers otherwise.
function fakeShell(t, platform, over = {}) {
  const calls = [];
  const downloads = path.join(t.root, 'Downloads');
  fs.mkdirSync(downloads, { recursive: true });
  const ctx = {
    calls,
    platform,
    updatesDir: () => t.updates,
    updateStatus: async () => ready(t.request, platform),
    downloads: () => downloads,
    showItemInFolder: (file) => calls.push(['show', file]),
    requestInstall: async (install) => (calls.push(['install', install]), { ok: true, action: 'quitting' }),
    log: () => {},
    ...over,
  };
  return { ctx, install: update.installer(ctx), downloads };
}

test('install_update_hands_a_checked_installer_to_the_machine_on_windows_and_macos', async () => {
  for (const [platform, kind] of [['win32', 'exe'], ['darwin', 'pkg']]) {
    const t = setUp(platform);
    try {
      const { ctx, install } = fakeShell(t, platform);
      assert.deepEqual(await install(t.request), { ok: true, action: 'quitting' }, platform);
      assert.deepEqual(ctx.calls, [['install', { path: t.file, kind }]], platform);
    } finally {
      t.done();
    }
  }
});

test('install_update_saves_the_linux_zip_to_downloads_and_shows_it', async () => {
  const t = setUp('linux');
  try {
    const { ctx, install, downloads } = fakeShell(t, 'linux');
    const answer = await install(t.request);
    const saved = path.join(downloads, NAMES.linux);
    assert.deepEqual(answer, { ok: true, action: 'saved', file: saved });
    assert.deepEqual(ctx.calls, [['show', saved]], 'shown, and nothing closes');
    assert.deepEqual(fs.readFileSync(saved), BYTES);
    assert.ok(fs.existsSync(t.file), 'the checked file stays in the updates folder');
  } finally {
    t.done();
  }
});

test('install_update_refuses_without_tc4s_word_and_one_at_a_time', async () => {
  const t = setUp('win32');
  try {
    // tc4 does not answer the status question: busy, and nothing is checked or started.
    const silent = fakeShell(t, 'win32', { updateStatus: async () => null });
    assert.deepEqual(await silent.install(t.request), { ok: false, reason: 'busy' });
    assert.deepEqual(silent.ctx.calls, []);
    // tc4 holds nothing ready: refused.
    const idle = fakeShell(t, 'win32', { updateStatus: async () => ({ type: 'idle' }) });
    assert.deepEqual(await idle.install(t.request), { ok: false, reason: 'refused' });
    assert.deepEqual(idle.ctx.calls, []);
    // The bytes changed after tc4 checked them.
    fs.writeFileSync(t.file, 'changed');
    const changed = fakeShell(t, 'win32');
    assert.deepEqual(await changed.install(t.request), { ok: false, reason: 'mismatch' });
    assert.deepEqual(changed.ctx.calls, []);
    fs.writeFileSync(t.file, BYTES);
    // A second call while the first waits on the machine is busy at once.
    let release;
    let reached;
    const atMachine = new Promise((resolve) => (reached = resolve));
    const slow = fakeShell(t, 'win32', {
      requestInstall: () => new Promise((resolve) => {
        release = resolve;
        reached(true);
      }),
    });
    const first = slow.install(t.request);
    // Wait for the first to reach the machine: its file checks read the disk, so a count of
    // event-loop turns is not enough on a busy computer.
    const late = new Promise((resolve) => setTimeout(() => resolve(false), 10000).unref());
    assert.ok(await Promise.race([atMachine, late]), 'the first call reached the machine');
    assert.deepEqual(await slow.install(t.request), { ok: false, reason: 'busy' });
    release({ ok: false, reason: 'unsaved' });
    assert.deepEqual(await first, { ok: false, reason: 'unsaved' }, 'the machine answers the first');
    // A platform with no installer, and a status question that throws.
    const other = fakeShell(t, 'freebsd');
    assert.deepEqual(await other.install(t.request), { ok: false, reason: 'refused' });
    const throwing = fakeShell(t, 'win32', { updateStatus: async () => { throw new Error('gone'); } });
    assert.deepEqual(await throwing.install(t.request), { ok: false, reason: 'failed' });
    // After every answer the next call is heard again.
    assert.deepEqual(await fakeShell(t, 'win32').install(t.request), { ok: true, action: 'quitting' });
  } finally {
    t.done();
  }
});
