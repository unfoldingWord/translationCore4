'use strict';

// The shell's side of the app's own update (J31; SHELL.md items 5 and 12): `installUpdate`
// checks the installer tc4 downloaded once more, then hands it to the lifecycle machine
// (Windows, macOS) or copies it to Downloads (Linux). The file checks and the copy are here,
// apart from Electronite, so that node can test them on real files; lib.cjs holds the pure rules.

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const lib = require('./lib.cjs');

const MAX_COPY_NAMES = 100;

const refuse = (reason) => ({ ok: false, reason });

// The SHA-256 (hex) and byte count of an open file, read from its start.
async function digestOf(handle) {
  const hash = crypto.createHash('sha256');
  const buffer = Buffer.alloc(1 << 16);
  let size = 0;
  for (;;) {
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, null);
    if (bytesRead === 0) break;
    hash.update(buffer.subarray(0, bytesRead));
    size += bytesRead;
  }
  return { sha256: hash.digest('hex'), size };
}

// Whether `request` names the installer tc4 says is ready, as a regular file directly inside
// `updatesDir` with this platform's name, and the bytes tc4 checked. { ok: true, file, name }
// or { ok: false, reason: 'refused' | 'mismatch' }.
//
// A file changed between this check and the launch is accepted as out of reach: only a program
// running as the same person can write in app data, and it could change the installed app too.
async function checkInstaller({ updatesDir, platform, request: raw, status, fsp = fs.promises }) {
  const request = lib.installRequest(raw);
  if (!request || !lib.readyMatches(status, request, platform)) return refuse('refused');
  const file = request.path;
  if (!path.isAbsolute(file) || lib.climbs(file)) return refuse('refused');
  const name = path.basename(file);
  if (!lib.installerName(platform, request.version, name)) return refuse('refused');
  try {
    // lstat, so a link is seen as a link; the real path of the file would hide it.
    const stat = await fsp.lstat(file);
    if (stat.isSymbolicLink() || !stat.isFile()) return refuse('refused');
    // The real folders compared, so a `..`, another drive or a folder link out of the updates
    // folder fails here.
    const [folder, updates] = await Promise.all([fsp.realpath(path.dirname(file)), fsp.realpath(updatesDir)]);
    if (folder !== updates || !lib.directChild(updates, path.join(folder, name))) return refuse('refused');
  } catch (_) {
    return refuse('refused');
  }
  let handle;
  try {
    // O_NOFOLLOW where the system has it: a link put in its place since the lstat is not read.
    handle = await fsp.open(file, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW || 0));
    const stat = await handle.stat();
    if (!stat.isFile()) return refuse('refused');
    const got = await digestOf(handle);
    if (got.size !== request.size || got.sha256 !== request.sha256) return refuse('mismatch');
  } catch (_) {
    return refuse('refused');
  } finally {
    if (handle) await handle.close().catch(() => {});
  }
  return { ok: true, file, name };
}

// Copies `file` into `downloads` under the first free name ("name", "name (2).zip", ...). It
// never overwrites: the copy itself refuses a name that exists, so there is no gap between
// looking and copying. The copied path, or null.
async function copyToDownloads(file, downloads, name, fsp = fs.promises) {
  for (let n = 1; n <= MAX_COPY_NAMES; n++) {
    const target = path.join(downloads, lib.nextDownloadsName(name, n));
    try {
      await fsp.copyFile(file, target, fs.constants.COPYFILE_EXCL);
      return target;
    } catch (error) {
      if (error && error.code === 'EEXIST') continue;
      return null;
    }
  }
  return null;
}

// The bridge's `installUpdate` for one shell. `ctx` gives:
// - platform: process.platform;
// - updatesDir(): `<app-data>/updates`, the folder tc4 was given;
// - updateStatus(): tc4's answer to `app/updateStatus`, read from the main process; null when
//   tc4 does not answer;
// - downloads(): the Downloads folder; showItemInFolder(file);
// - requestInstall({ path, kind }): dispatches `installRequested` and answers the machine's
//   answer (quitting, unsaved, failed or busy);
// - log(ev, data).
// One install at a time: a second call while one is under way is busy.
function installer(ctx) {
  let underWay = false;
  return async (raw) => {
    if (underWay) return refuse('busy');
    underWay = true;
    try {
      const own = lib.installerOf(ctx.platform);
      if (!own) return refuse('refused');
      const status = await ctx.updateStatus();
      if (status === null || status === undefined) return refuse('busy');
      const checked = await checkInstaller({ updatesDir: ctx.updatesDir(), platform: ctx.platform, request: raw, status, fsp: ctx.fsp });
      if (!checked.ok) {
        ctx.log('install refused', { reason: checked.reason });
        return checked;
      }
      if (own.kind === 'zip') {
        const saved = await copyToDownloads(checked.file, ctx.downloads(), checked.name, ctx.fsp);
        if (!saved) return refuse('failed');
        ctx.showItemInFolder(saved);
        ctx.log('installer saved', { name: path.basename(saved) });
        return { ok: true, action: 'saved', file: saved };
      }
      return await ctx.requestInstall({ path: checked.file, kind: own.kind });
    } catch (error) {
      ctx.log('install failed', { message: error && error.message });
      return refuse('failed');
    } finally {
      underWay = false;
    }
  };
}

module.exports = { checkInstaller, copyToDownloads, installer, MAX_COPY_NAMES };
