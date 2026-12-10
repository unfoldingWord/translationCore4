'use strict';

// The shell's pure decisions (docs/contracts/SHELL.md), apart from Electronite so that node can
// test them: the lifecycle machine, the arguments, the address line, the token filter, the
// redaction of log lines, and the names and launch of an app installer (item 12).

const path = require('node:path');

// branding/ sits beside shell/ both in the repository and in the staged app (stage.sh).
const BRANDING = path.join(__dirname, '..', 'branding');

// ---- The lifecycle (INV-LIFECYCLE-HAS-ONE-STATE) ----

const State = Object.freeze({
  Starting: 'Starting',
  Preparing: 'Preparing',
  Running: 'Running',
  Restarting: 'Restarting',
  Closing: 'Closing',
  // The page said everything is saved for an app install (J31); the installer is being started.
  // tc4 still runs: a failed start leaves the app as it was.
  Launching: 'Launching',
  Quitting: 'Quitting',
  // Not in the card's list: tc4 could not start, or ended three times in a row within 10 s of
  // each start. The start-error page shows and nothing restarts; closing the window ends the app.
  Stopped: 'Stopped',
});

const EVENTS = Object.freeze([
  'ready', // Electron is ready
  'address', // tc4's first stdout line named its address; { startup: 'preparing'|'ready'|'failed', at }
  'homeShown', // the page is Home: the prepare page handed off once the resources were ready
  'startError', // tc4 could not start: an error line, a spawn error, or an exit before the line; { reason, at }
  'serverExit', // the running tc4 ended; { at }
  'closeRequested', // the person closed the window
  'pageAnswered', // the page's onCloseRequested answer; { clean }
  'pageTimeout', // the page gave no answer within 5 s
  'userAnswered', // "Unsaved changes, close anyway?"; { close }
  'secondInstance', // another launch of the shell
  'quitTimeout', // tc4 did not end within 5 s of the quit message
  'installRequested', // the page's installUpdate, its file checked again; { path, kind: 'exe'|'pkg' }
  'installerStarted', // the installer process started
  'installerFailed', // the installer could not be started
]);

const QUICK_EXIT_MS = 10000;
const QUICK_EXITS_TO_STOP = 3;

const stay = (machine) => ({ machine, actions: [] });
const go = (machine, state, actions, extra) => ({ machine: { ...machine, ...extra, state }, actions });
const focus = (machine) => ({ machine, actions: ['focusWindow'] });
// An install asked for while the shell is not Running (closing, restarting, preparing, or one
// already under way) is answered at once; nothing changes.
const busy = (machine) => ({ machine, actions: ['refuseInstallBusy'] });
// Only Launching hears from the installer it started.
const NO_INSTALL = Object.freeze({ installRequested: busy, installerStarted: stay, installerFailed: stay });

const NOTHING_TO_INSTALL = Object.freeze({ install: null, serverGone: false });

// An install refused or failed: the page has its answer first, then whatever the event means
// with no install under way.
function refused(answer, step) {
  return { machine: { ...step.machine, ...NOTHING_TO_INSTALL }, actions: [answer, ...step.actions] };
}

// A tc4 that ends within 10 s of its start counts toward the stop; one that ran longer does not,
// and starts the count again.
function afterExit(machine, at) {
  const quick = machine.startedAt !== null && at - machine.startedAt < QUICK_EXIT_MS;
  const quickExits = quick ? machine.quickExits + 1 : 0;
  if (quickExits >= QUICK_EXITS_TO_STOP) {
    return go(machine, State.Stopped, ['showStartError'], { quickExits, startedAt: null, ...NOTHING_TO_INSTALL });
  }
  return go(machine, State.Restarting, ['spawnServer'], { quickExits, startedAt: at, ...NOTHING_TO_INSTALL });
}

function onAddress(machine, event, home) {
  if (event.startup === 'preparing') return go(machine, State.Preparing, ['loadPrepare'], { startedAt: event.at });
  return go(machine, State.Running, [home], { startedAt: event.at });
}

const TRANSITIONS = Object.freeze({
  [State.Starting]: {
    ...NO_INSTALL,
    // The owner's ruling: the window shows at the click, before tc4 answers.
    ready: (m) => go(m, State.Starting, ['showWindow', 'spawnServer'], { startedAt: null }),
    address: (m, e) => onAddress(m, e, 'loadHome'),
    homeShown: stay,
    startError: (m) => go(m, State.Stopped, ['showStartError']),
    // tc4 ended after its address line, before it said whether it prepares.
    serverExit: (m, e) => afterExit(m, e.at),
    // tc4 is starting: its stdin closes, which quits it, and the 5 s count starts.
    closeRequested: (m) => go(m, State.Quitting, ['sendQuit']),
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
  },
  [State.Preparing]: {
    ...NO_INSTALL,
    ready: stay,
    address: stay,
    homeShown: (m) => go(m, State.Running, []),
    startError: stay,
    serverExit: (m, e) => afterExit(m, e.at),
    // Nothing can be typed while the resources are prepared.
    closeRequested: (m) => go(m, State.Quitting, ['sendQuit']),
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
  },
  [State.Running]: {
    ready: stay,
    address: stay,
    homeShown: stay,
    startError: stay,
    serverExit: (m, e) => afterExit(m, e.at),
    closeRequested: (m) => go(m, State.Closing, ['askPage']),
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
    // An install closes the app the way a close does: the page saves everything first, or the
    // install is refused (J31; SHELL.md item 12).
    installRequested: (m, e) => go(m, State.Closing, ['askPage'], { install: { path: e.path, kind: e.kind } }),
    installerStarted: stay,
    installerFailed: stay,
  },
  [State.Restarting]: {
    ...NO_INSTALL,
    ready: stay,
    address: (m, e) => onAddress(m, e, 'reloadHome'),
    homeShown: stay,
    // Another tc4 holds the app data folder: starting again cannot help.
    startError: (m, e) => (e.held ? go(m, State.Stopped, ['showStartError']) : afterExit(m, e.at)),
    serverExit: (m, e) => afterExit(m, e.at),
    // The old page cannot reach the new port, so it holds nothing the mirror does not.
    closeRequested: (m) => go(m, State.Quitting, ['sendQuit']),
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
  },
  [State.Closing]: {
    ready: stay,
    address: stay,
    homeShown: stay,
    startError: stay,
    // The person asked to close, and every typed line is in the mirror. During an install
    // nobody asked to close: tc4 starts again as from Running, and the install is refused.
    serverExit: (m, e) =>
      m.install ? refused('refuseInstallFailed', afterExit(m, e.at)) : go(m, State.Quitting, ['exitApp']),
    // A close during an install is dropped; if the install is then refused, the app keeps
    // running and the person closes again.
    closeRequested: stay,
    // An install never asks "close anyway?": anything not saved refuses it, and the app keeps
    // running. The installer starts only after the page said everything is saved.
    pageAnswered: (m, e) => {
      if (m.install) return e.clean ? go(m, State.Launching, ['launchInstaller']) : refused('refuseInstallUnsaved', go(m, State.Running, []));
      return e.clean ? go(m, State.Quitting, ['sendQuit']) : go(m, State.Closing, ['askUser']);
    },
    pageTimeout: (m) => (m.install ? refused('refuseInstallUnsaved', go(m, State.Running, [])) : go(m, State.Closing, ['askUser'])),
    userAnswered: (m, e) => {
      if (m.install) return stay(m);
      return e.close ? go(m, State.Quitting, ['sendQuit']) : go(m, State.Running, []);
    },
    secondInstance: focus,
    quitTimeout: stay,
    ...NO_INSTALL,
  },
  [State.Launching]: {
    ready: stay,
    address: stay,
    homeShown: stay,
    startError: stay,
    // The installer may still start; the app quits then with nothing left to close.
    serverExit: (m) => go(m, State.Launching, [], { serverGone: true }),
    closeRequested: stay,
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
    installRequested: busy,
    // The installer runs on its own now: the app quits as a clean close does.
    installerStarted: (m) =>
      go(m, State.Quitting, ['answerInstallQuitting', m.serverGone ? 'exitApp' : 'sendQuit'], NOTHING_TO_INSTALL),
    // Nothing was closed: the app keeps running, or starts tc4 again if it ended meanwhile.
    installerFailed: (m, e) =>
      refused('refuseInstallFailed', m.serverGone ? afterExit(m, e.at) : go(m, State.Running, [])),
  },
  [State.Quitting]: {
    ...NO_INSTALL,
    ready: stay,
    // A close while tc4 was starting: it gets the quit message now.
    address: (m) => go(m, State.Quitting, ['sendQuit']),
    homeShown: stay,
    startError: (m) => go(m, State.Quitting, ['exitApp']),
    serverExit: (m) => go(m, State.Quitting, ['exitApp']),
    closeRequested: stay,
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: (m) => go(m, State.Quitting, ['killServer', 'exitApp']),
  },
  [State.Stopped]: {
    ...NO_INSTALL,
    ready: stay,
    address: stay,
    homeShown: stay,
    startError: stay,
    serverExit: stay,
    closeRequested: (m) => go(m, State.Quitting, ['exitApp']),
    pageAnswered: stay,
    pageTimeout: stay,
    userAnswered: stay,
    secondInstance: focus,
    quitTimeout: stay,
  },
});

function initial() {
  return { state: State.Starting, quickExits: 0, startedAt: null, ...NOTHING_TO_INSTALL };
}

// The one way the state changes. `machine` is { state, quickExits, startedAt, install,
// serverGone }, where `install` is the { path, kind } of an app install under way (Closing,
// Launching) and `serverGone` says tc4 ended while its installer started; the answer is
// { machine, actions }, where each action is a name the executor in main.cjs runs in order.
function next(machine, event) {
  const row = TRANSITIONS[machine.state];
  if (!row) throw new Error(`unknown state ${machine.state}`);
  const step = row[event.type];
  if (!step) throw new Error(`state ${machine.state} has no answer to event ${event.type}`);
  return step(machine, event);
}

// ---- Arguments ----

const USAGE = 'usage: electron main.cjs --tc4 <exe> --ui <dir> --app-data <dir> [--bundle <dir>] [-- <more tc4 arguments>]';
const OPTIONS = { '--tc4': 'tc4', '--ui': 'ui', '--app-data': 'appData', '--bundle': 'bundle' };

// The shell's own arguments. Electronite and Chromium put their own switches in argv too, so an
// unknown argument is left alone; everything after `--` goes to tc4.
function parseArgs(argv) {
  const options = { tc4: null, ui: null, appData: null, bundle: null, extra: [] };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--') {
      options.extra = argv.slice(i + 1);
      break;
    }
    const [name, inline] = arg.split(/=(.*)/s, 2);
    if (!(name in OPTIONS)) continue;
    const value = inline !== undefined ? inline : argv[++i];
    if (value === undefined || value === '') throw new Error(`${name} needs a value\n${USAGE}`);
    options[OPTIONS[name]] = value;
  }
  for (const name of ['--tc4', '--ui', '--app-data']) {
    if (!options[OPTIONS[name]]) throw new Error(`${name} is needed\n${USAGE}`);
  }
  return options;
}

function serveArgs(options) {
  const args = ['serve', '--app-data', options.appData, '--ui', options.ui];
  if (options.bundle) args.push('--bundle', options.bundle);
  return args.concat(options.extra);
}

// ---- The address line (SHELL.md item 2) ----

// { address: { origin, port, token } } or { error: { type, message } }.
function parseAddress(line) {
  let value;
  try {
    value = JSON.parse(line);
  } catch (_) {
    return { error: { type: 'garbled', message: 'tc4 did not print a JSON address line' } };
  }
  if (value && typeof value.error === 'object' && value.error !== null) {
    const type = typeof value.error.type === 'string' ? value.error.type : 'unknown';
    const detail = value.error.value;
    const message =
      detail && typeof detail.reason === 'string' ? detail.reason : typeof value.error.message === 'string' ? value.error.message : type;
    return { error: { type, message } };
  }
  const match = /^http:\/\/127\.0\.0\.1:(\d{1,5})\/$/.exec(value && value.url);
  if (!match) return { error: { type: 'garbled', message: 'the address line has no loopback url' } };
  if (typeof value.token !== 'string' || !/^[A-Za-z0-9_-]{43}$/.test(value.token)) {
    return { error: { type: 'garbled', message: 'the address line has no 43-character token' } };
  }
  const port = Number(match[1]);
  return { address: { origin: `http://127.0.0.1:${port}`, port, token: value.token } };
}

// Why tc4 ended before its address line, by its exit code (SHELL.md item 2).
function exitReason(code, signal) {
  if (code === 1) return 'tc4 stopped with a server error';
  if (code === 2) return 'tc4 was started with wrong arguments';
  if (code === 3) return 'another translationCore4 holds the app data folder';
  if (code === 4) return 'tc4 could not start';
  return `tc4 ended (${code === null ? signal : code}) before it named its address`;
}

// ---- The token filter (SHELL.md item 4, AD11) ----

// The server's paths outside /api/: the browser's own requests there get the token from the
// filter. The page sends it itself on /api/, so no API request runs the filter's listener on the
// main thread.
const FILTER_PREFIXES = ['/ui/', '/help/', '/media/', '/download/', '/print/'];
const FILTER_EXACT = ['/', '/prepare.html'];

// Electron matches a pattern against the path and the query, so an exact path also needs its
// form with a query (`/?probe=fields`).
function filterPatterns(origin) {
  return FILTER_EXACT.flatMap((p) => [`${origin}${p}`, `${origin}${p}?*`]).concat(FILTER_PREFIXES.map((p) => `${origin}${p}*`));
}

// Node's URL gives `null` as the origin of a scheme it does not know, so it is built by hand.
function originOf(url) {
  try {
    const parsed = new URL(url);
    return `${parsed.protocol}//${parsed.host}`;
  } catch (_) {
    return null;
  }
}

function sameOrigin(url, origin) {
  return origin !== null && origin !== undefined && originOf(url) === origin;
}

// Whether the filter adds the token to a request for `url`: the URL patterns decide in
// Electron, and the listener checks again, so a pattern that matches too much cannot leak it.
function wantsToken(url, origin) {
  if (!sameOrigin(url, origin)) return false;
  const path = new URL(url).pathname;
  return FILTER_EXACT.includes(path) || FILTER_PREFIXES.some((prefix) => path.startsWith(prefix));
}

// ---- Links and windows (INV-RENDERER-IS-ISOLATED) ----

function isWebUrl(url) {
  try {
    const { protocol } = new URL(url);
    return protocol === 'http:' || protocol === 'https:';
  } catch (_) {
    return false;
  }
}

// Where a link goes: the app's own origin stays in the app, where the filter adds the token
// (A-33: in the system browser it is a 401 page); another web page goes to the system browser;
// anything else nowhere.
function linkTarget(url, origin) {
  if (sameOrigin(url, origin)) return 'app';
  // This computer's own address is never a page for the system browser: an old run's port, or
  // another program's.
  if (isWebUrl(url) && !['127.0.0.1', 'localhost', '[::1]'].includes(new URL(url).hostname)) return 'browser';
  return 'refuse';
}

// The options of every window the shell makes. The renderer never sees Node: the page talks to
// the shell only through preload.cjs's bridge. Windows and Linux hide the bar and draw their
// controls over the header (#639, #642); macOS hides it and centres the traffic lights in the
// 56 px header (#214).
const HEADER_HEIGHT = 56;
const TITLE_BAR_OVERLAY = Object.freeze({ color: '#014263', symbolColor: '#FFFFFF' });

// The overlay's height is in window DIPs while the header's 56 px scales with page zoom
// (INV-TITLEBAR-OVERLAY-FOLLOWS-ZOOM).
function titleBarOverlay(zoomFactor = 1) {
  return { ...TITLE_BAR_OVERLAY, height: Math.max(1, Math.round(HEADER_HEIGHT * zoomFactor)) };
}

function windowOptions({ platform, preload, show = true, print = false }) {
  const webPreferences = {
    contextIsolation: true,
    sandbox: true,
    nodeIntegration: false,
    nodeIntegrationInSubFrames: false,
    webviewTag: false,
  };
  if (print) return { show: false, webPreferences: { ...webPreferences, javascript: false } };
  const frame =
    platform === 'darwin'
      ? { titleBarStyle: 'hidden', trafficLightPosition: { x: 20, y: 21 } }
      : { titleBarStyle: 'hidden', titleBarOverlay: titleBarOverlay(1) };
  // macOS takes the icon from the app bundle (stage.sh); Windows and Linux from the window. Every
  // window gets it, so a link opened in the app shows the translationCore mark too (#871).
  const icon = platform === 'darwin' ? {} : { icon: path.join(BRANDING, platform === 'win32' ? 'icon.ico' : 'icon-1024.png') };
  return {
    width: 1024,
    height: 768,
    minWidth: 900,
    minHeight: 600,
    show,
    // The app's own background, so the first paint before the page is not a white flash.
    backgroundColor: '#F7FAFC',
    title: 'translationCore4',
    ...frame,
    ...icon,
    webPreferences: { ...webPreferences, preload },
  };
}

// tC4's application menu (its template's InitializeMenu): Edit, the zoom keys Ctrl or Cmd with
// +, - and 0, and Reload, the way back from a blank window (#435). A window without a native bar
// never shows the menu row, but its keys still work.
function menuTemplate(platform) {
  const mac = platform === 'darwin';
  const template = [
    {
      label: 'Edit',
      submenu: [
        { role: 'undo' }, { role: 'redo' }, { type: 'separator' }, { role: 'cut' }, { role: 'copy' },
        { role: 'paste' }, { role: 'pasteAndMatchStyle' }, { role: 'selectAll' },
      ],
    },
    {
      label: 'View',
      submenu: [
        { label: 'Default Zoom', accelerator: mac ? 'Cmd+0' : 'Ctrl+0', action: 'resetZoom' },
        { role: 'zoomIn' },
        { role: 'zoomOut' },
      ],
    },
    {
      label: 'Window',
      submenu: [
        { label: 'Reload', accelerator: mac ? 'Cmd+R' : 'Ctrl+R', action: 'reload' },
        { label: 'Force Reload', accelerator: mac ? 'Shift+Cmd+R' : 'Ctrl+Shift+R', action: 'forceReload' },
        { label: 'Toggle Developer Tools', accelerator: mac ? 'Alt+Cmd+I' : 'Ctrl+Shift+I', action: 'toggleDevTools' },
      ],
    },
  ];
  if (mac) {
    // The app's own update (J31). It is English like the rest of these menus; on Windows and
    // Linux the bar is hidden, and the page's account menu is the way in.
    template.unshift({
      label: 'translationCore4',
      submenu: [
        { label: 'Check for Updates…', action: 'checkForUpdates' },
        { type: 'separator' },
        { role: 'hide' }, { role: 'hideOthers' }, { role: 'unhide' }, { type: 'separator' }, { role: 'quit' },
      ],
    });
  }
  return template;
}

// ---- The app's installer (J31; SHELL.md item 12) ----

// The folder in app data that holds the installer tc4 downloaded. tc4 empties it before each
// new download; its start removes only a cut-short download's part files, never an installer
// (crates/tc-api/src/app_update.rs `UPDATES_FOLDER`).
const UPDATES_FOLDER = 'updates';

// What this platform installs from, as tc4's `installer` names it, and the kind of the
// installer the machine starts. Linux has no in-place install: the zip goes to Downloads.
const INSTALLERS = Object.freeze({
  win32: { installer: 'windowsExe', kind: 'exe' },
  darwin: { installer: 'macosPkg', kind: 'pkg' },
  linux: { installer: 'linuxZip', kind: 'zip' },
});

function installerOf(platform) {
  return Object.prototype.hasOwnProperty.call(INSTALLERS, platform) ? INSTALLERS[platform] : null;
}

// Strict SemVer text, build metadata allowed, as the release pipeline names files.
const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/;

const escapeRegex = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// Whether `name` is this platform's installer of `version`, by docs/RELEASE.md's file names.
// Windows never takes an `-unsigned` installer; today's macOS pkg is unsigned.
function installerName(platform, version, name) {
  if (typeof version !== 'string' || !VERSION.test(version) || typeof name !== 'string') return false;
  const v = escapeRegex(version);
  const scheme = {
    win32: `^translationCore4-${v}-windows-x64\\.exe$`,
    darwin: `^translationCore4-${v}-macos-arm64(-unsigned)?\\.pkg$`,
    linux: `^translationCore4-${v}-linux-x64\\.zip$`,
  }[installerOf(platform) ? platform : ''];
  return scheme !== undefined && new RegExp(scheme).test(name);
}

// Whether `file` is a direct child of `folder`: one path part below it, not the folder itself,
// not above it, not on another drive. Both are compared as given; the caller resolves links.
function directChild(folder, file, p = path) {
  const relative = p.relative(folder, file);
  if (relative === '' || p.isAbsolute(relative)) return false;
  const parts = relative.split(/[\\/]+/);
  return parts.length === 1 && parts[0] !== '..' && parts[0] !== '.';
}

// Whether a path names a `..` part anywhere, in either separator.
const climbs = (file) => file.split(/[\\/]+/).includes('..');

const SHA256 = /^[0-9a-f]{64}$/;

// The page's request, as typed values; null when any field is not of its type.
function installRequest(value) {
  if (typeof value !== 'object' || value === null) return null;
  const { path: file, sha256, size, version } = value;
  if (typeof file !== 'string' || file === '' || file.includes('\0')) return null;
  if (typeof sha256 !== 'string' || !SHA256.test(sha256)) return null;
  if (!Number.isSafeInteger(size) || size <= 0) return null;
  if (typeof version !== 'string' || !VERSION.test(version)) return null;
  return { path: file, sha256, size, version };
}

// Whether tc4's own answer to `app/updateStatus` is Ready with exactly the request's file, for
// this platform. The page's values are a claim; tc4's are the authority, since tc4 hashed the
// file while it streamed and compared it with GitHub's listing.
function readyMatches(status, request, platform) {
  if (!status || status.type !== 'ready' || typeof status.value !== 'object' || status.value === null) return false;
  const ready = status.value;
  const own = installerOf(platform);
  return (
    own !== null &&
    ready.installer === own.installer &&
    ready.path === request.path &&
    ready.sha256 === request.sha256 &&
    ready.size === request.size &&
    ready.version === request.version
  );
}

// How the machine's `launchInstaller` starts a checked installer. Windows runs Inno Setup's own
// wizard, per user, so it needs no elevation; `detached` keeps it out of the job object libuv
// puts children in (AD39), so it outlives the shell. macOS opens the pkg in the system
// Installer, where the person gives the password. null: nothing to launch.
function launchPlan(kind, file) {
  if (typeof file !== 'string' || file === '') return null;
  if (kind === 'exe') {
    return { how: 'spawn', command: file, args: [], options: { detached: true, stdio: 'ignore', windowsHide: false } };
  }
  if (kind === 'pkg') return { how: 'execFile', command: '/usr/bin/open', args: ['-b', 'com.apple.installer', file] };
  return null;
}

// The `n`th name tried for a copy in Downloads: "name", then "name (2).zip", "name (3).zip"...
function nextDownloadsName(name, n) {
  if (n <= 1) return name;
  const ext = path.extname(name);
  return `${name.slice(0, name.length - ext.length)} (${n})${ext}`;
}

// The right-click menu of a text field (tC4 #833.4).
function contextMenuTemplate(params) {
  if (!params.isEditable) return [];
  return [
    { role: 'cut', enabled: params.editFlags.canCut },
    { role: 'copy', enabled: params.editFlags.canCopy },
    { role: 'paste', enabled: params.editFlags.canPaste },
    { role: 'selectAll' },
  ];
}

// The title of a download's Save dialog: the page's words in the app language (#1098), else
// en.json's `export.saveDialogTitle` (lib.test.cjs holds the two equal). Never empty: Windows
// titles an untitled one with the download's internal address (#833.2).
function saveTitle(value) {
  const title = typeof value === 'string' ? value.trim() : '';
  return title || 'Save file';
}

// The start-error page: what tc4 said, in the words of prepare.html's failure.
function startErrorPage(reason) {
  const escape = (t) => String(t).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  const html =
    '<!doctype html><html lang="en"><head><meta charset="utf-8"><title>translationCore4</title>' +
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">" +
    '<style>body{margin:36px;font:16px system-ui,sans-serif;color:#293847;background:#f5f7fa}h1{font-size:22px}p{line-height:1.5}</style>' +
    '</head><body><h1>translationCore4 could not start</h1>' +
    '<p>Please quit and try again.</p>' +
    `<p id="reason" style="font-size:14px;overflow-wrap:anywhere">${escape(reason)}</p></body></html>`;
  return `data:text/html;charset=utf-8,${encodeURIComponent(html)}`;
}

// ---- Log lines (INV-THE-TOKEN-NEVER-LEAVES-THE-APP) ----

// Text with every token taken out: the `#t=` fragment of a URL, and each secret given.
// Electron's own error messages quote the URL they failed to load, fragment and all.
function redact(text, secrets) {
  let out = String(text).replace(/#t=[A-Za-z0-9_-]+/g, '#t=<token>');
  for (const secret of secrets || []) {
    if (secret) out = out.split(secret).join('<token>');
  }
  return out;
}

module.exports = {
  EVENTS,
  HEADER_HEIGHT,
  QUICK_EXITS_TO_STOP,
  QUICK_EXIT_MS,
  State,
  TRANSITIONS,
  UPDATES_FOLDER,
  USAGE,
  climbs,
  contextMenuTemplate,
  directChild,
  exitReason,
  filterPatterns,
  initial,
  installRequest,
  installerName,
  installerOf,
  isWebUrl,
  launchPlan,
  linkTarget,
  menuTemplate,
  nextDownloadsName,
  next,
  originOf,
  parseAddress,
  parseArgs,
  readyMatches,
  redact,
  sameOrigin,
  saveTitle,
  serveArgs,
  startErrorPage,
  titleBarOverlay,
  wantsToken,
  windowOptions,
};
