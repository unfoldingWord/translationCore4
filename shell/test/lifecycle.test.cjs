'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const lib = require('../lib.cjs');

const { State, EVENTS, TRANSITIONS, next, initial } = lib;

const ACTIONS = new Set([
  'spawnServer', 'showWindow', 'loadPrepare', 'loadHome', 'reloadHome', 'focusWindow', 'askPage',
  'askUser', 'sendQuit', 'killServer', 'exitApp', 'showStartError', 'launchInstaller',
  'answerInstallQuitting', 'refuseInstallUnsaved', 'refuseInstallFailed', 'refuseInstallBusy',
]);

// The actions that answer the page's installUpdate; each install gets exactly one.
const ANSWERS = new Set(['answerInstallQuitting', 'refuseInstallUnsaved', 'refuseInstallFailed', 'refuseInstallBusy']);

const sample = {
  ready: {},
  address: { startup: 'ready', at: 0 },
  homeShown: {},
  startError: { reason: 'x', at: 0 },
  serverExit: { at: 0 },
  closeRequested: {},
  pageAnswered: { clean: false },
  pageTimeout: {},
  userAnswered: { close: false },
  secondInstance: {},
  quitTimeout: {},
  installRequested: { path: '/data/updates/translationCore4-4.2.0-windows-x64.exe', kind: 'exe' },
  installerStarted: {},
  installerFailed: {},
};

// Every machine a state can hold: with and without an install under way, tc4 gone or not.
const INSTALL = { path: '/data/updates/translationCore4-4.2.0-windows-x64.exe', kind: 'exe' };
const machines = (state) =>
  [null, INSTALL].flatMap((install) => [false, true].map((serverGone) => ({ ...initial(), state, install, serverGone })));

test('every_state_answers_every_event', () => {
  assert.deepEqual(Object.keys(TRANSITIONS).sort(), Object.values(State).sort());
  for (const state of Object.values(State)) {
    assert.deepEqual(Object.keys(TRANSITIONS[state]).sort(), [...EVENTS].sort(), `the events ${state} answers`);
    for (const type of EVENTS) {
      for (const from of machines(state)) {
        for (const extra of [{}, { clean: true }, { close: true }]) {
          const { machine, actions } = next(from, { type, ...sample[type], ...extra });
          assert.ok(Object.values(State).includes(machine.state), `${state} + ${type} gives a state`);
          for (const action of actions) assert.ok(ACTIONS.has(action), `${state} + ${type}: ${action}`);
        }
      }
    }
  }
  assert.throws(() => next(initial(), { type: 'nonsense' }), /no answer/);
});

// Runs `events` from the start and gives the state and every action.
function run(events) {
  let machine = initial();
  const actions = [];
  for (const event of events) {
    const step = next(machine, event);
    machine = step.machine;
    actions.push(...step.actions);
  }
  return { state: machine.state, actions, machine };
}

test('the_window_shows_at_ready_before_tc4_answers', () => {
  const r = run([{ type: 'ready' }]);
  assert.deepEqual({ state: r.state, actions: r.actions }, { state: State.Starting, actions: ['showWindow', 'spawnServer'] });
});

test('the_address_line_leads_to_prepare_or_home', () => {
  assert.equal(run([{ type: 'ready' }, { type: 'address', startup: 'preparing', at: 1 }]).state, State.Preparing);
  assert.deepEqual(run([{ type: 'ready' }, { type: 'address', startup: 'ready', at: 1 }]).actions.slice(-1), ['loadHome']);
  const handedOff = run([{ type: 'ready' }, { type: 'address', startup: 'preparing', at: 1 }, { type: 'homeShown' }]);
  assert.equal(handedOff.state, State.Running);
});

test('tc4_ending_restarts_it_and_reloads_home', () => {
  const r = run([
    { type: 'ready' },
    { type: 'address', startup: 'ready', at: 0 },
    { type: 'serverExit', at: 60000 },
    { type: 'address', startup: 'ready', at: 60100 },
  ]);
  assert.equal(r.state, State.Running);
  assert.deepEqual(r.actions.slice(-2), ['spawnServer', 'reloadHome']);
});

test('three_quick_exits_stop_restarting_and_show_the_start_error', () => {
  const events = [{ type: 'ready' }, { type: 'address', startup: 'ready', at: 0 }];
  let at = 0;
  for (let i = 0; i < 2; i++) {
    at += 1000;
    events.push({ type: 'serverExit', at }, { type: 'address', startup: 'ready', at: at + 100 });
  }
  const twice = run(events);
  assert.equal(twice.state, State.Running, 'two quick exits restart');
  events.push({ type: 'serverExit', at: at + 2000 });
  const thrice = run(events);
  assert.equal(thrice.state, State.Stopped);
  assert.deepEqual(thrice.actions.slice(-1), ['showStartError']);
  // A tc4 that ran longer than 10 s starts the count again.
  const slow = run([
    { type: 'ready' },
    { type: 'address', startup: 'ready', at: 0 },
    { type: 'serverExit', at: 1000 },
    { type: 'address', startup: 'ready', at: 1100 },
    { type: 'serverExit', at: 20000 },
    { type: 'address', startup: 'ready', at: 20100 },
    { type: 'serverExit', at: 21000 },
  ]);
  assert.equal(slow.state, State.Restarting);
  // An hour's run, then three quick exits: the third stops.
  const afterLong = [{ type: 'ready' }, { type: 'address', startup: 'ready', at: 0 }, { type: 'serverExit', at: 3600000 }];
  for (let i = 1; i <= 2; i++) afterLong.push({ type: 'address', startup: 'ready', at: 3600000 + i * 1000 }, { type: 'serverExit', at: 3600500 + i * 1000 });
  assert.equal(run(afterLong).state, State.Restarting, 'two quick exits after a long run restart');
  afterLong.push({ type: 'address', startup: 'ready', at: 3610000 }, { type: 'serverExit', at: 3610500 });
  assert.equal(run(afterLong).state, State.Stopped);
  // A held app lock on a restart shows the start error at once.
  const held = run([{ type: 'ready' }, { type: 'address', startup: 'ready', at: 0 }, { type: 'serverExit', at: 60000 }, { type: 'startError', held: true, at: 70000 }]);
  assert.equal(held.state, State.Stopped);
});

test('a_close_while_running_asks_the_page_then_the_person', () => {
  const base = [{ type: 'ready' }, { type: 'address', startup: 'ready', at: 0 }, { type: 'closeRequested' }];
  assert.deepEqual(run(base).actions.slice(-1), ['askPage']);
  assert.deepEqual(run([...base, { type: 'pageAnswered', clean: true }]).actions.slice(-1), ['sendQuit']);
  assert.deepEqual(run([...base, { type: 'pageAnswered', clean: false }]).actions.slice(-1), ['askUser']);
  assert.deepEqual(run([...base, { type: 'pageTimeout' }]).actions.slice(-1), ['askUser']);
  const kept = run([...base, { type: 'pageTimeout' }, { type: 'userAnswered', close: false }]);
  assert.equal(kept.state, State.Running);
  const closed = run([...base, { type: 'pageTimeout' }, { type: 'userAnswered', close: true }]);
  assert.equal(closed.state, State.Quitting);
  assert.deepEqual(closed.actions.slice(-1), ['sendQuit']);
});

test('a_close_while_preparing_quits_without_asking', () => {
  const r = run([{ type: 'ready' }, { type: 'address', startup: 'preparing', at: 0 }, { type: 'closeRequested' }]);
  assert.deepEqual([r.state, r.actions.slice(-1)], [State.Quitting, ['sendQuit']]);
});

test('quitting_kills_tc4_after_5_s', () => {
  const r = run([
    { type: 'ready' },
    { type: 'address', startup: 'preparing', at: 0 },
    { type: 'closeRequested' },
    { type: 'quitTimeout' },
  ]);
  assert.deepEqual(r.actions.slice(-2), ['killServer', 'exitApp']);
});

test('a_second_launch_focuses_the_window_in_every_state', () => {
  for (const state of Object.values(State)) {
    assert.deepEqual(next({ ...initial(), state }, { type: 'secondInstance' }).actions, ['focusWindow'], state);
  }
});

// ---- The app's own install (J31; INV-LIFECYCLE-HAS-ONE-STATE) ----

const RUNNING = [{ type: 'ready' }, { type: 'address', startup: 'ready', at: 0 }];
const INSTALL_EVENT = { type: 'installRequested', ...INSTALL };

test('an_install_launches_before_the_app_quits', () => {
  const asked = run([...RUNNING, INSTALL_EVENT]);
  assert.equal(asked.state, State.Closing);
  assert.deepEqual(asked.actions.slice(-1), ['askPage'], 'the page saves everything first, as for a close');
  assert.deepEqual(asked.machine.install, INSTALL);
  const launching = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }]);
  assert.equal(launching.state, State.Launching);
  assert.deepEqual(launching.actions.slice(-1), ['launchInstaller'], 'tc4 still runs while the installer starts');
  const started = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }, { type: 'installerStarted' }]);
  assert.equal(started.state, State.Quitting);
  assert.deepEqual(started.actions.slice(-2), ['answerInstallQuitting', 'sendQuit']);
  assert.equal(started.machine.install, null);
});

test('unsaved_work_refuses_an_install_and_the_app_keeps_running', () => {
  const r = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: false }]);
  assert.equal(r.state, State.Running);
  assert.deepEqual(r.actions.slice(-1), ['refuseInstallUnsaved']);
  assert.ok(!r.actions.includes('askUser'), 'an install never asks "close anyway?"');
  assert.ok(!r.actions.includes('launchInstaller'));
  assert.equal(r.machine.install, null);
});

test('a_page_that_does_not_answer_refuses_an_install', () => {
  const r = run([...RUNNING, INSTALL_EVENT, { type: 'pageTimeout' }]);
  assert.equal(r.state, State.Running);
  assert.deepEqual(r.actions.slice(-1), ['refuseInstallUnsaved']);
  assert.ok(!r.actions.includes('launchInstaller'));
});

test('a_failed_installer_start_keeps_the_app_running', () => {
  const r = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }, { type: 'installerFailed' }]);
  assert.equal(r.state, State.Running);
  assert.deepEqual(r.actions.slice(-1), ['refuseInstallFailed']);
  assert.ok(!r.actions.includes('sendQuit') && !r.actions.includes('exitApp'), 'nothing was closed');
  assert.equal(r.machine.install, null);
});

test('tc4_exiting_while_the_installer_starts_still_quits_once_it_has_started', () => {
  const base = [...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }, { type: 'serverExit', at: 60000 }];
  const gone = run(base);
  assert.equal(gone.state, State.Launching);
  assert.equal(gone.machine.serverGone, true);
  const started = run([...base, { type: 'installerStarted' }]);
  assert.equal(started.state, State.Quitting);
  assert.deepEqual(started.actions.slice(-2), ['answerInstallQuitting', 'exitApp'], 'no tc4 is left to quit');
  // A failed start then starts tc4 again, as any exit of a running tc4 does.
  const failed = run([...base, { type: 'installerFailed', at: 60001 }]);
  assert.equal(failed.state, State.Restarting);
  assert.deepEqual(failed.actions.slice(-2), ['refuseInstallFailed', 'spawnServer']);
  assert.equal(failed.machine.serverGone, false);
});

test('tc4_exiting_while_the_page_is_asked_refuses_the_install_and_starts_tc4_again', () => {
  const r = run([...RUNNING, INSTALL_EVENT, { type: 'serverExit', at: 60000 }]);
  assert.equal(r.state, State.Restarting);
  assert.deepEqual(r.actions.slice(-2), ['refuseInstallFailed', 'spawnServer']);
  assert.equal(r.machine.install, null);
});

test('an_install_while_closing_or_restarting_is_busy', () => {
  for (const state of [State.Starting, State.Preparing, State.Restarting, State.Closing, State.Launching, State.Quitting, State.Stopped]) {
    for (const from of machines(state)) {
      const step = next(from, INSTALL_EVENT);
      assert.deepEqual(step.actions, ['refuseInstallBusy'], state);
      assert.deepEqual(step.machine, from, `${state}: nothing changes`);
    }
  }
  // A close the person asked for and an install: the close stays a close.
  const closing = run([...RUNNING, { type: 'closeRequested' }, INSTALL_EVENT, { type: 'pageAnswered', clean: true }]);
  assert.equal(closing.state, State.Quitting);
  assert.ok(!closing.actions.includes('launchInstaller'));
});

test('a_close_during_an_install_is_dropped', () => {
  const asked = run([...RUNNING, INSTALL_EVENT, { type: 'closeRequested' }]);
  assert.equal(asked.state, State.Closing);
  assert.deepEqual(asked.actions.slice(-1), ['askPage'], 'no second question');
  assert.deepEqual(asked.machine.install, INSTALL);
  const launching = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }, { type: 'closeRequested' }]);
  assert.equal(launching.state, State.Launching);
  assert.deepEqual(launching.actions.slice(-1), ['launchInstaller']);
});

test('only_launching_hears_from_the_installer', () => {
  for (const state of Object.values(State)) {
    if (state === State.Launching) continue;
    for (const from of machines(state)) {
      for (const type of ['installerStarted', 'installerFailed']) {
        assert.deepEqual(next(from, { type, at: 0 }), { machine: from, actions: [] }, `${state} + ${type}`);
      }
    }
  }
});

// The installer starts only in the step that follows the page's "everything is saved" during an
// install, whatever came before.
test('the_installer_launches_only_after_a_clean_answer_to_an_install', () => {
  for (const state of Object.values(State)) {
    for (const from of machines(state)) {
      for (const type of EVENTS) {
        for (const extra of [{}, { clean: true }, { clean: false }, { close: true }]) {
          const event = { type, ...sample[type], ...extra, at: 0 };
          const { actions } = next(from, event);
          if (!actions.includes('launchInstaller')) continue;
          assert.equal(state, State.Closing, `${state} + ${type}`);
          assert.ok(from.install !== null, `${state} + ${type}: an install is under way`);
          assert.equal(type, 'pageAnswered');
          assert.equal(event.clean, true);
        }
      }
    }
  }
});

// ---- The model: random lifecycles against a world with real processes ----

// A small seeded generator (mulberry32), so a failure can be run again from its seed.
function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// The world the executor acts on: tc4 processes, the window's questions and the timers. It
// answers the machine's actions the way main.cjs and the operating system do, and offers the
// events that can happen next.
function simulate(seed, steps) {
  const random = rng(seed);
  const pick = (list) => list[Math.floor(random() * list.length)];
  let machine = initial();
  let now = 0;
  const servers = []; // { id, phase: 'starting'|'up'|'gone', asked }
  let ended = false;
  let window = false;
  let pageAsked = false;
  let userAsked = false;
  let quitTimer = false;
  let maxAlive = 0;
  let serverless = null;
  let stuck = null;
  // The app install: the page's open installUpdate (main.cjs answers a second one busy without
  // the machine), the installer being started, and what went wrong.
  let installOpen = false;
  let launching = false;
  let installer = false;
  let installFault = null;
  const trace = [];
  const alive = () => servers.filter((s) => s.phase !== 'gone');
  const current = () => alive()[alive().length - 1];

  const act = (action) => {
    if (action === 'spawnServer') servers.push({ id: servers.length, phase: 'starting', asked: false });
    else if (action === 'showWindow') window = true;
    else if (action === 'askPage') pageAsked = true;
    else if (action === 'askUser') userAsked = true;
    else if (action === 'sendQuit') {
      const s = current();
      if (s) s.asked = true;
      quitTimer = true;
    } else if (action === 'killServer') alive().forEach((s) => (s.phase = 'gone'));
    else if (action === 'exitApp') ended = true;
    else if (action === 'launchInstaller') {
      if (!lastClean && installFault === null) installFault = `launched without a clean answer at ${trace.length}`;
      launching = true;
    } else if (ANSWERS.has(action)) {
      if (!installOpen && installFault === null) installFault = `${action} with no install open at ${trace.length}`;
      installOpen = false;
      if (action === 'answerInstallQuitting') installer = true;
    }
    maxAlive = Math.max(maxAlive, alive().length);
  };
  let lastClean = false;
  const dispatch = (event) => {
    trace.push(`${machine.state} + ${event.type}`);
    lastClean = machine.install !== null && event.type === 'pageAnswered' && event.clean === true;
    const step = next(machine, { at: now, ...event });
    machine = step.machine;
    for (const action of step.actions) {
      act(action);
      if (ended) return;
    }
    // A page that shows as Home or Prepare has a tc4 behind it.
    const live = [State.Preparing, State.Running].includes(machine.state);
    if (live && !alive().some((x) => x.phase === 'up') && serverless === null) serverless = trace.length;
    // A tc4 that never answers must not keep the app open: quitting always has its kill timer.
    if (machine.state === State.Quitting && alive().length > 0 && !quitTimer && stuck === null) stuck = trace.length;
    // Launching always waits on an installer that will report; an open install is always
    // under way in the machine.
    if (machine.state === State.Launching && !launching && installFault === null) installFault = `Launching with no installer at ${trace.length}`;
    if (installOpen && machine.install === null && !ended && installFault === null) installFault = `an install left unanswered at ${trace.length}`;
  };

  dispatch({ type: 'ready' });
  for (let i = 0; i < steps && !ended; i++) {
    now += Math.floor(random() * 8000);
    const options = [];
    const s = current();
    if (s && s.phase === 'starting') {
      options.push(() => {
        s.phase = 'up';
        dispatch({ type: 'address', startup: pick(['ready', 'preparing']) });
      });
      options.push(() => {
        s.phase = 'gone';
        dispatch({ type: 'startError', reason: 'exit 4' });
      });
    }
    // A tc4 still starting, whose stdin closed, ends.
    if (s && s.phase === 'starting' && s.asked) options.push(() => {
      s.phase = 'gone';
      dispatch({ type: 'startError', reason: 'stdin closed' });
    });
    if (s && s.phase === 'up') {
      options.push(() => {
        s.phase = 'gone';
        dispatch({ type: 'serverExit' });
      });
      // tc4 answers the quit message by ending.
      if (s.asked) options.push(() => {
        s.phase = 'gone';
        dispatch({ type: 'serverExit' });
      });
    }
    if (window) options.push(() => dispatch({ type: 'closeRequested' }));
    options.push(() => dispatch({ type: 'secondInstance' }));
    if (pageAsked) options.push(() => {
      pageAsked = false;
      dispatch(random() < 0.5 ? { type: 'pageAnswered', clean: random() < 0.5 } : { type: 'pageTimeout' });
    });
    if (userAsked) options.push(() => {
      userAsked = false;
      dispatch({ type: 'userAnswered', close: random() < 0.5 });
    });
    if (quitTimer) options.push(() => {
      quitTimer = false;
      dispatch({ type: 'quitTimeout' });
    });
    // The translator presses "Close and install" (main.cjs checked the file first).
    if (window && !installOpen) options.push(() => {
      installOpen = true;
      dispatch({ type: 'installRequested', path: INSTALL.path, kind: INSTALL.kind });
    });
    if (launching) options.push(() => {
      launching = false;
      dispatch({ type: random() < 0.7 ? 'installerStarted' : 'installerFailed' });
    });
    // The shell itself crashes: tc4 sees its stdin close and ends (SHELL.md item 3).
    options.push(() => {
      alive().forEach((x) => (x.phase = 'gone'));
      ended = true;
      trace.push('shell crashed');
    });
    pick(options)();
  }
  return { ended, alive: alive().length, maxAlive, serverless, stuck, installFault, installer, state: machine.state, trace };
}

test('random_lifecycles_end_with_no_tc4_running', () => {
  const base = Number(process.env.SHELL_MODEL_SEED || Date.now() % 1e9);
  let installed = 0;
  // A walk reaches a started installer only through several lucky steps (about one walk in a
  // thousand), so 2000 walks alone sometimes hold none: walk on until one does, so the check
  // below never depends on the seed.
  for (let i = 0; i < 2000 || (installed === 0 && i < 100000); i++) {
    const seed = base + i;
    const result = simulate(seed, 60);
    const where = `seed ${seed} (SHELL_MODEL_SEED=${seed}): ${result.trace.join(', ')}`;
    assert.ok(result.maxAlive <= 1, `two tc4 at once, ${where}`);
    assert.equal(result.stuck, null, `quitting with tc4 alive and no kill timer, ${where}`);
    assert.equal(result.serverless, null, `Preparing or Running with no tc4, ${where}`);
    if (result.ended) assert.equal(result.alive, 0, `tc4 left running after the end, ${where}`);
    assert.equal(result.installFault, null, `install: ${result.installFault}, ${where}`);
    if (result.installer) installed++;
  }
  assert.ok(installed > 0, 'some walks start an installer');
});

// ---- INV-INSTALL-ORDER-IS-STATED-ONCE: the words say the order the machine runs (#1165) ----

// The machine is where the install order is decided. Every text that tells the order is held to
// it, so a text cannot say "closes, then starts the installer" while the shell starts the
// installer first (#1136). Each passage runs from its anchor to its end mark; the first mark of
// each step must appear in the machine's order. The nine translated catalogs are not read here.
const STEP_OF_ACTION = { askPage: 'save', launchInstaller: 'start', sendQuit: 'close', exitApp: 'close' };
// Third-person forms only: "open translationCore again when it finishes" is the person's step
// after the install, not the shell's. The start mark holds what is started (the installer, Inno
// Setup, or "it" where the sentence is about the installer), so another "opens" or "runs" in the
// passage ("opens the download", "runs the close flow") is not the start. Widen it only with
// the thing started still in the match, and only for a passage that would otherwise fail.
const STEP_MARK = {
  save: /\b(saves|saved)\b/i,
  start: /\b(?:starts|opens)\s+(?:the installer|inno setup|it)\b|\binstaller starts\b/i,
  close: /\b(closes|quits)\b/i,
};
const REPO = require('node:path').join(__dirname, '..', '..');
const read = (file) => require('node:fs').readFileSync(require('node:path').join(REPO, file), 'utf8');
const enCatalog = () => JSON.parse(read('crates/tc-ui/assets/i18n-rebuild/en.json'));
const INSTALL_ORDER_TEXTS = [
  { where: 'en.json appUpdate.ready.windows', text: () => enCatalog()['appUpdate.ready.windows'], from: 'Close and install', to: null },
  { where: 'en.json appUpdate.ready.mac', text: () => enCatalog()['appUpdate.ready.mac'], from: 'Close and install', to: null },
  { where: 'docs/JOURNEYS.md J31 step 5', text: () => read('docs/JOURNEYS.md'), from: '5. Windows, macOS: "Close and install";', to: 'Linux:' },
  { where: 'docs/RELEASE.md "Install", Windows', text: () => read('docs/RELEASE.md'), from: '- **Windows:** "Close and install".', to: '- **macOS:**' },
  { where: 'docs/APP-DESIGN.md installUpdate', text: () => read('docs/APP-DESIGN.md'), from: 'against tc4\'s own `app/updateStatus` and the file itself, then', to: 'or on Linux' },
];

// The steps `passage` states, in the order of each step's first mark. Each step is found on its
// own, so a later verb cannot stand in for a step the passage states out of order.
function statedOrder(passage, steps) {
  return steps
    .map((step) => [step, passage.search(STEP_MARK[step])])
    .filter(([, at]) => at >= 0)
    .sort((a, b) => a[1] - b[1])
    .map(([step]) => step);
}

function machineInstallOrder() {
  const r = run([...RUNNING, INSTALL_EVENT, { type: 'pageAnswered', clean: true }, { type: 'installerStarted' }]);
  const steps = [];
  for (const action of r.actions) {
    const step = STEP_OF_ACTION[action];
    if (step && !steps.includes(step)) steps.push(step);
  }
  return steps;
}

test('the_install_order_every_text_states_is_the_order_the_machine_runs', () => {
  const steps = machineInstallOrder();
  assert.equal(steps.length, 3, `the install runs a save, a start and a close: ${steps}`);
  for (const { where, text, from, to } of INSTALL_ORDER_TEXTS) {
    const whole = text();
    assert.equal(typeof whole, 'string', `${where}: missing`);
    const at = whole.indexOf(from);
    assert.ok(at >= 0, `INV-INSTALL-ORDER-IS-STATED-ONCE: ${where} no longer holds ${JSON.stringify(from)}; point INSTALL_ORDER_TEXTS at the passage that states the install order`);
    const tail = whole.slice(at + from.length);
    const end = to === null ? tail.length : tail.indexOf(to);
    assert.ok(end >= 0, `${where}: no ${JSON.stringify(to)} after the passage`);
    const passage = tail.slice(0, end);
    assert.deepEqual(
      statedOrder(passage, steps),
      steps,
      `INV-INSTALL-ORDER-IS-STATED-ONCE: ${where} must state ${steps.join(', then ')}, the order the shell runs (lib.cjs TRANSITIONS); it says: ${passage.replace(/\s+/g, ' ').trim()}`,
    );
  }
});

test('the_install_order_check_refuses_the_order_1136_first_stated', () => {
  const steps = machineInstallOrder();
  for (const wrong of [
    'Close and install saves your work, closes translationCore and starts the installer; open translationCore again when it finishes.',
    'the work is saved, the app closes and the installer starts.',
    'closes through the close flow and starts it',
    // A later verb must not stand in for the step it skipped over (#1168 review).
    'saves your work, closes translationCore, starts the installer, and closes the splash',
    'saves your work. The check runs, the app closes and the installer starts.',
    // Another thing opened first must not stand in for starting the installer (#1168 review).
    'saves your work, opens the download, closes translationCore and starts the installer',
    'saves your work, starts the download, quits and opens the Installer',
  ]) {
    assert.notDeepEqual(statedOrder(wrong.replace('Close and install', ''), steps), steps, wrong);
  }
});
