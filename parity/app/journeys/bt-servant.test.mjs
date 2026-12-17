// J33 (#1116): Ask BT Servant about the verse or frame in front of you.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_UI_HOOKS=target/tc-ui-app-hooks \
//     node --test parity/app/journeys/bt-servant.test.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { startRustEnv, newRequestId } from '../env-rust.mjs';
import { CHROMIUM_ARGS } from '../observe.mjs';
import { browserTest, loadHome, settled, setup, until, withApp } from './kit.mjs';

const FAKE_KEY = 'fake-bts-key-0123456789';

function startFakeBts() {
  const requests = [];
  const queue = [];
  let heldClose = null;

  const server = http.createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8');
      let body = null;
      try { body = raw ? JSON.parse(raw) : null; } catch { /* non-json */ }
      requests.push({ method: req.method, url: req.url, headers: req.headers, body });

      if (req.method === 'GET' && req.url === '/health') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ status: 'ok', version: 'test' }));
        return;
      }
      if (req.method !== 'POST' || req.url !== '/api/v1/chat/stream') {
        res.writeHead(404);
        res.end();
        return;
      }
      if (req.headers.authorization !== `Bearer ${FAKE_KEY}`) {
        res.writeHead(403, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ code: 'invalid_api_key' }));
        return;
      }
      const next = queue.shift() ?? { type: 'answer', text: 'Default BT Servant answer.' };
      if (next.type === 'refuse') {
        res.writeHead(next.status, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify(next.body ?? {}));
        return;
      }
      res.writeHead(200, {
        'Content-Type': 'text/event-stream',
        'Cache-Control': 'no-cache',
        Connection: 'keep-alive',
      });
      const sendFrame = (obj) => res.write(`data: ${JSON.stringify(obj)}\n\n`);
      if (next.type === 'hold') {
        sendFrame({ type: 'status', key: 'status_processing', message: 'Processing...' });
        for (const piece of next.pieces ?? ['Partial text ']) {
          sendFrame({ type: 'progress', text: piece });
        }
        heldClose = () => {
          if (!res.writableEnded) res.end();
          heldClose = null;
        };
        req.on('close', () => { heldClose = null; });
        return;
      }
      const text = next.text;
      const mid = Math.floor(text.length / 2);
      sendFrame({ type: 'status', key: 'status_processing', message: 'Processing...' });
      sendFrame({ type: 'progress', text: text.slice(0, mid) });
      sendFrame({ type: 'progress', text: text.slice(mid) });
      sendFrame({
        type: 'complete',
        response: {
          responses: [text],
          response_language: 'en',
          input_language: 'en',
          voice_audio_url: null,
          voice_audio_base64: null,
        },
      });
      res.end();
    });
  });

  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({
        url: `http://127.0.0.1:${port}`,
        heard: () => requests.filter((r) => r.method === 'POST' && r.url === '/api/v1/chat/stream'),
        allRequests: () => [...requests],
        reply: (item) => queue.push(item),
        releaseHold: () => heldClose?.(),
        close: () => new Promise((done) => {
          heldClose?.();
          server.close(() => done());
        }),
      });
    });
  });
}

function hashDir(dir) {
  const hash = crypto.createHash('sha256');
  const walk = (d) => {
    for (const entry of fs.readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const full = path.join(d, entry.name);
      hash.update(path.relative(dir, full));
      if (entry.isDirectory()) walk(full);
      else hash.update(fs.readFileSync(full));
    }
  };
  walk(dir);
  return hash.digest('hex');
}

async function openTitusBtServant(page, { waitThread = true } = {}) {
  await page.getByTestId('project-sample_burrito').getByTestId('book-tile-TIT').click();
  await page.getByTestId('helps-panel').waitFor();
  const tab = page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true });
  await tab.click();
  await until('BT Servant tab is selected', async () => (await tab.getAttribute('aria-selected')) === 'true');
  if (waitThread) await page.getByTestId('bts-thread').waitFor();
}

browserTest('J33: ask BT Servant in Understand and Translate, consent once, stream answer, survive restart, leave project unchanged', async () => {
  const fake = await startFakeBts();
  const browser = await setup.chromium.launch({ args: CHROMIUM_ARGS });
  const runDir = path.join(process.cwd(), 'target', 'parity-rust', `bts-restart-${process.pid}-${Date.now()}`);
  let env = await startRustEnv({ scenario: 'en-pins', tc4: setup.tc4, ui: setup.ui, bts: fake.url, runDir });
  let envDir = env.dir;
  try {
    const projectDir = path.join(env.projectsDir, 'sample_burrito');

    let context = await browser.newContext(env.contextOptions);
    await env.prepare(context);
    let page = await context.newPage();
    await loadHome(page, env);
    await openTitusBtServant(page);
    await context.close();
    await env.close({ keepDir: true });
    const beforeHash = hashDir(projectDir);

    env = await startRustEnv({ scenario: 'store', tc4: setup.tc4, ui: setup.ui, bts: fake.url, existingDir: envDir });
    context = await browser.newContext(env.contextOptions);
    await env.prepare(context);
    page = await context.newPage();
    await page.goto(`${env.origin}/#t=${env.token}`);
    await page.getByTestId('account-menu').waitFor();
    await openTitusBtServant(page);

    // Internet off: Not now sends nothing and keeps the question in the box.
    const input = page.getByTestId('bts-input');
    assert.equal(await input.getAttribute('placeholder'), 'Ask about verse 1:1');
    await input.fill('What does Titus 1:1 mean?');
    await page.getByTestId('bts-send').click();
    await page.getByTestId('net-ask-reason').waitFor();
    await page.getByTestId('net-cancel').click();
    await until('internet dialog closed', async () => (await page.getByTestId('net-ask-reason').count()) === 0);
    assert.equal(fake.heard().length, 0);
    assert.equal(await input.inputValue(), 'What does Titus 1:1 mean?');

    // Turn on internet: sends question, no second dialog, streams answer under 1:1.
    fake.reply({ type: 'answer', text: 'Paul speaks of **eternal life** promised long ago.' });
    await page.getByTestId('bts-send').click();
    await page.getByTestId('net-confirm').click();
    await until('answer arrived', async () => (await page.getByTestId('bts-answer-body').count()) === 1);
    assert.equal(await page.getByTestId('bts-notice-dialog').count(), 0);
    assert.equal(await page.getByTestId('bts-place-heading').first().innerText(), '1:1');
    assert.equal(await page.getByTestId('bts-answer-from').first().innerText(), 'BT Servant');
    assert.equal(await page.getByTestId('bts-question').first().getAttribute('dir'), 'auto');
    assert.equal(await page.getByTestId('bts-answer-body').first().getAttribute('dir'), 'auto');
    assert.ok((await page.getByTestId('bts-answer-body').first().innerText()).includes('eternal life'));

    // Exact 6 fields in request body and no project text.
    assert.equal(fake.heard().length, 1);
    const body = fake.heard()[0].body;
    assert.deepEqual(Object.keys(body).sort(), ['history', 'message', 'message_type', 'suppress_memory', 'suppress_welcome', 'user_id']);
    assert.ok(body.message.includes('Titus 1:1'));
    assert.ok(body.message.includes('What does Titus 1:1 mean?'));
    assert.ok(!body.message.includes('Pablo, siervo de Dios'));

    // Switch to Translate: same thread stays.
    await page.getByTestId('mode-switch').getByRole('tab').nth(1).click();
    await settled(page);
    assert.ok((await page.getByTestId('bts-answer-body').first().innerText()).includes('eternal life'));

    // Restart tc4 keeping app-data and projects: thread survives and notice is not shown again.
    await context.close();
    await env.close({ keepDir: true });
    env = await startRustEnv({ scenario: 'store', tc4: setup.tc4, ui: setup.ui, bts: fake.url, existingDir: envDir });
    await env.call('net/set', { request: newRequestId(), on: true });
    context = await browser.newContext(env.contextOptions);
    await env.prepare(context);
    page = await context.newPage();
    await page.goto(`${env.origin}/#t=${env.token}`);
    await page.getByTestId('account-menu').waitFor();
    await openTitusBtServant(page);
    await until('persisted answer rendered after restart', async () => (await page.getByTestId('bts-answer-body').count()) === 1);

    fake.reply({ type: 'answer', text: 'Second answer without dialog.' });
    await page.getByTestId('bts-input').fill('Follow up?');
    await page.getByTestId('bts-send').click();
    await until('second answer arrived', async () => (await page.getByTestId('bts-answer-body').count()) === 2);
    assert.equal(await page.getByTestId('bts-notice-dialog').count(), 0);
    assert.equal(await page.getByTestId('net-ask-reason').count(), 0);

    // Clear conversation asks first, does not claim to delete BTS's copy, and clears local thread.
    await page.getByTestId('bts-clear').click();
    await page.getByTestId('bts-clear-dialog').waitFor();
    const clearText = await page.getByTestId('bts-clear-dialog').innerText();
    assert.ok(clearText.includes('this computer only'));
    await page.getByTestId('bts-clear-confirm').click();
    await page.getByTestId('bts-empty').waitFor();

    await context.close();
    await env.close({ keepDir: true });
    assert.equal(hashDir(projectDir), beforeHash, 'INV-BTS-LEAVES-THE-PROJECT-ALONE: project folder unchanged');
  } finally {
    await env.close();
    fs.rmSync(runDir, { recursive: true, force: true });
    await browser.close();
    await fake.close();
  }
});

browserTest('J33: internet already on shows one-time notice once and Not now keeps the question', async () => {
  const fake = await startFakeBts();
  try {
    await withApp(async ({ env, page }) => {
      await env.call('net/set', { request: newRequestId(), on: true });
      await openTitusBtServant(page);

      const input = page.getByTestId('bts-input');
      await input.fill('ما معنى هذا؟');
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-dialog').waitFor();
      await page.getByTestId('bts-notice-cancel').click();
      await until('notice closed', async () => (await page.getByTestId('bts-notice-dialog').count()) === 0);
      assert.equal(fake.heard().length, 0);
      assert.equal(await input.inputValue(), 'ما معنى هذا؟');

      fake.reply({ type: 'answer', text: 'First Arabic answer.' });
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-dialog').waitFor();
      await page.getByTestId('bts-notice-confirm').click();
      await until('first answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 1);
      assert.equal(await page.getByTestId('bts-question').first().getAttribute('dir'), 'auto');

      fake.reply({ type: 'answer', text: 'Second answer without notice.' });
      await input.fill('Second question');
      await page.getByTestId('bts-send').click();
      await until('second answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 2);
      assert.equal(await page.getByTestId('bts-notice-dialog').count(), 0);
    }, { scenario: 'en-pins', bts: fake.url });
  } finally {
    await fake.close();
  }
});

browserTest('J33: stop keeps partial answer with Ask again, focus change keeps answer under asked verse, tab switch keeps streaming, and errors show their message', async () => {
  const fake = await startFakeBts();
  try {
    await withApp(async ({ env, page }) => {
      await env.call('net/set', { request: newRequestId(), on: true });
      await openTitusBtServant(page);

      // Accept first-time notice on an initial quick question.
      fake.reply({ type: 'answer', text: 'Initial answer.' });
      await page.getByTestId('bts-input').fill('Initial?');
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-confirm').click();
      await until('initial answer', async () => (await page.getByTestId('bts-answer-body').count()) === 1);

      // Hold a streaming response on verse 1:1.
      fake.reply({ type: 'hold', pieces: ['Partial streaming chunk '] });
      await page.getByTestId('bts-input').fill('Why verse 1?');
      await page.getByTestId('bts-send').click();
      await until('streaming chunk visible', async () => (await page.getByTestId('bts-answer-body').nth(1).innerText()).includes('Partial streaming chunk'));
      assert.equal(await page.getByTestId('bts-send').count(), 0, 'no Send button while streaming');
      await page.getByTestId('bts-stop').waitFor();

      // Changing focused verse/section updates the placeholder while streaming stays under 1:1.
      await page.locator('[data-testid^="understand-unit-"]').nth(1).click();
      await until('placeholder follows new focused verse', async () => (await page.getByTestId('bts-input').getAttribute('placeholder')) !== 'Ask about verse 1:1');
      assert.equal(await page.getByTestId('bts-place-heading').first().innerText(), '1:1');
      assert.ok((await page.getByTestId('bts-answer-body').nth(1).innerText()).includes('Partial streaming chunk'));

      // Switch helps tab to Notes and back: streaming stays.
      await page.getByTestId('helps-panel').getByRole('tab', { name: 'Notes', exact: true }).click();
      await page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true }).click();
      await until('streaming still visible after tab switch', async () => (await page.getByTestId('bts-answer-body').nth(1).innerText()).includes('Partial streaming chunk'));

      // Stop keeps partial text, marks Stopped, and offers Ask again.
      await page.getByTestId('bts-stop').click();
      await page.getByTestId('bts-turn-status').waitFor();
      assert.equal(await page.getByTestId('bts-turn-status').innerText(), 'Stopped.');
      await page.getByTestId('bts-ask-again').waitFor();

      // 429 busy and 403 key refused show exact messages.
      fake.reply({ type: 'refuse', status: 429, body: {} });
      await page.getByTestId('bts-ask-again').click();
      await until('429 status visible', async () => (await page.getByTestId('bts-turn-status').allInnerTexts()).includes('BT Servant is busy. Ask again in a moment.'));

      fake.reply({ type: 'refuse', status: 403, body: { code: 'invalid_api_key' } });
      await page.getByTestId('bts-ask-again').last().click();
      await until('403 status visible', async () => (await page.getByTestId('bts-turn-status').allInnerTexts()).includes('BT Servant is not available in this version. Update translationCore.'));
    }, { scenario: 'en-pins', bts: fake.url });
  } finally {
    await fake.close();
  }
});

browserTest('inv_bts_answer_is_inert: script, image, onclick and javascript link are inert, and an https link opens in the system browser on click', async () => {
  const fake = await startFakeBts();
  try {
    await withApp(async ({ env, page }) => {
      await env.call('net/set', { request: newRequestId(), on: true });
      await openTitusBtServant(page);

      fake.reply({
        type: 'answer',
        text: `<script>window.__xss=1</script>\n\n![TrapPic](${fake.url}/trap.png)\n\n<a onclick="window.__xss=2">bad</a>\n\n[BadJs](javascript:alert(1)) and [Help](https://example.org/help)`,
      });
      await page.getByTestId('bts-input').fill('Test inert markdown');
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-confirm').click();
      await until('inert answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 1);

      const body = page.getByTestId('bts-answer-body').first();
      assert.equal(await body.locator('script, img, [onclick]').count(), 0);
      assert.equal(await page.evaluate(() => window.__xss), undefined);
      assert.ok(!fake.allRequests().some((r) => r.url.includes('trap.png')), 'no image request made');
      assert.equal(await body.locator('a', { hasText: 'BadJs' }).count(), 0);

      const link = body.locator('a', { hasText: 'Help' });
      await link.click();
      assert.equal(await page.evaluate(() => window.__openedExternal), 'https://example.org/help');
    }, {
      scenario: 'en-pins',
      bts: fake.url,
      init: (context) => context.addInitScript(() => {
        window.tc4Shell = { openExternal: (url) => { window.__openedExternal = url; } };
      }),
    });
  } finally {
    await fake.close();
  }
});

browserTest('J33: build without key shows not-set-up without ask box; story tab waits for the gate', async () => {
  // Without --test-bts: NotSetUp message and no composer.
  await withApp(async ({ page }) => {
    await openTitusBtServant(page, { waitThread: false });
    await page.getByTestId('bts-not-set-up').waitFor();
    assert.equal(await page.getByTestId('bts-composer').count(), 0);
  }, { scenario: 'en-pins' });

  // With --test-bts but without --test-bts-stories: story project has no BT Servant tab.
  const fake = await startFakeBts();
  try {
    await withApp(async ({ env, page }) => {
      await page.getByTestId(`project-${env.projectId('_local_/_local_/sample_burrito_obs')}`).getByTestId('story-tile-1').click();
      await page.getByTestId('story-understand').waitFor();
      await page.getByTestId('helps-panel').waitFor();
      assert.equal(await page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true }).count(), 0);
    }, { scenario: 'en-pins', bts: fake.url });

    // With --test-bts-stories: story project shows BT Servant tab and uses frame placeholder.
    await withApp(async ({ env, page }) => {
      await env.call('net/set', { request: newRequestId(), on: true });
      await page.getByTestId(`project-${env.projectId('_local_/_local_/sample_burrito_obs')}`).getByTestId('story-tile-1').click();
      await page.getByTestId('story-understand').waitFor();
      const tab = page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true });
      await tab.click();
      await page.getByTestId('bts-input').waitFor();
      assert.equal(await page.getByTestId('bts-input').getAttribute('placeholder'), 'Ask about story 1, frame 1');

      fake.reply({ type: 'answer', text: 'Story frame answer.' });
      await page.getByTestId('bts-input').fill('About frame 1?');
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-confirm').click();
      await until('story answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 1);
      assert.equal((await page.getByTestId('bts-place-heading').first().textContent())?.trim(), 'Story 1, frame 1');
    }, { scenario: 'en-pins', bts: fake.url, btsStories: true });
  } finally {
    await fake.close();
  }
});

browserTest('inv_bts_unkept_answer_survives_tab_switch_and_next_ask', async () => {
  const fake = await startFakeBts();
  try {
    await withApp(async ({ env, page }) => {
      await env.call('net/set', { request: newRequestId(), on: true });
      await openTitusBtServant(page);

      const hello = await env.call('app/hello', {});
      const projectId = hello.sessions[0].id;
      const btsProjectDir = path.join(env.dir, 'appdata', 'bts', projectId);
      const blockingTitPath = path.join(btsProjectDir, 'TIT.json');
      fs.mkdirSync(blockingTitPath, { recursive: true });
      fs.writeFileSync(path.join(blockingTitPath, 'keep'), 'x');

      fake.reply({ type: 'answer', text: 'Unkept answer text.' });
      await page.getByTestId('bts-input').fill('First unkept question?');
      await page.getByTestId('bts-send').click();
      await page.getByTestId('bts-notice-confirm').click();
      await until('unkept answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 1);
      await page.getByTestId('bts-not-kept').waitFor();

      await page.getByTestId('helps-panel').getByRole('tab', { name: 'Notes', exact: true }).click();
      await page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true }).click();
      await page.getByTestId('bts-thread').waitFor();
      await until('unkept answer still visible after tab switch', async () => {
        const answers = await page.getByTestId('bts-answer-body').allInnerTexts();
        const questions = await page.getByTestId('bts-question').allInnerTexts();
        return questions.some((q) => q.includes('First unkept question?'))
          && answers.some((a) => a.includes('Unkept answer text.'));
      });

      fs.rmSync(blockingTitPath, { recursive: true, force: true });
      fake.reply({ type: 'answer', text: 'Second saved answer.' });
      await page.getByTestId('bts-input').fill('Second saved question?');
      await page.getByTestId('bts-send').click();
      await until('second answer rendered', async () => (await page.getByTestId('bts-answer-body').count()) === 2);

      await page.getByTestId('helps-panel').getByRole('tab', { name: 'Notes', exact: true }).click();
      await page.getByTestId('helps-panel').getByRole('tab', { name: 'BT Servant', exact: true }).click();
      await page.getByTestId('bts-thread').waitFor();
      await until('both unkept and saved turns remain in order after tab switch', async () => {
        const questions = await page.getByTestId('bts-question').allInnerTexts();
        const answers = await page.getByTestId('bts-answer-body').allInnerTexts();
        return questions.length === 2
          && questions[0].includes('First unkept question?')
          && questions[1].includes('Second saved question?')
          && answers.length === 2
          && answers[0].includes('Unkept answer text.')
          && answers[1].includes('Second saved answer.');
      });
    }, { scenario: 'en-pins', bts: fake.url });
  } finally {
    await fake.close();
  }
});

function startRestartProxy(initialEnv) {
  let target = initialEnv;
  const sockets = new Set();
  let eventStream = null;
  const server = http.createServer((req, res) => {
    const base = new URL(target.origin);
    const headers = { ...req.headers, host: base.host };
    if (headers.origin) headers.origin = base.origin;
    if (headers.referer) headers.referer = `${base.origin}/`;
    if (headers['x-tc-token']) headers['x-tc-token'] = target.token;
    const isEvents = req.url?.startsWith('/api/v1/events');
    const upstream = http.request({
      host: base.hostname,
      port: base.port,
      method: req.method,
      path: req.url,
      headers,
    }, (upRes) => {
      if (isEvents) eventStream = { res, upstream };
      res.writeHead(upRes.statusCode ?? 502, upRes.headers);
      upRes.pipe(res);
    });
    upstream.on('error', () => {
      if (!res.headersSent) res.writeHead(502);
      res.end();
    });
    res.on('close', () => {
      if (eventStream?.res === res) eventStream = null;
      if (!res.writableEnded) upstream.destroy();
    });
    req.pipe(upstream);
  });
  server.on('connection', (socket) => {
    sockets.add(socket);
    socket.on('close', () => sockets.delete(socket));
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({
        origin: `http://127.0.0.1:${port}`,
        dropEvents() {
          eventStream?.upstream.destroy();
          eventStream?.res.destroy();
          eventStream = null;
        },
        retarget(nextEnv) {
          target = nextEnv;
        },
        close: () => new Promise((done) => {
          for (const s of sockets) s.destroy();
          server.close(() => done());
        }),
      });
    });
  });
}

browserTest('inv_bts_server_restart_mid_stream_recovers_without_reload', async () => {
  const fake = await startFakeBts();
  const proxy = await startRestartProxy({ origin: 'http://127.0.0.1:9', token: '' });
  const browser = await setup.chromium.launch({ args: CHROMIUM_ARGS });
  const runDir = path.join(process.cwd(), 'target', 'parity-rust', `bts-crash-${process.pid}-${Date.now()}`);
  let env = await startRustEnv({ scenario: 'en-pins', tc4: setup.tc4, ui: setup.ui, bts: fake.url, runDir });
  const envDir = env.dir;
  proxy.retarget(env);
  try {
    await env.call('net/set', { request: newRequestId(), on: true });
    const context = await browser.newContext(env.contextOptions);
    await context.route('**/*', (route) => {
      const u = route.request().url();
      if (u.startsWith(proxy.origin) || u.startsWith('data:') || u.startsWith('blob:')) return route.continue();
      return route.abort();
    });
    const page = await context.newPage();
    await page.goto(`${proxy.origin}/#t=${env.token}`);
    await env.homeReady(page);
    await openTitusBtServant(page);

    fake.reply({ type: 'hold', pieces: ['Partial before restart '] });
    await page.getByTestId('bts-input').fill('Interrupted question?');
    await page.getByTestId('bts-send').click();
    await page.getByTestId('bts-notice-confirm').click();
    await until('partial chunk visible before restart', async () => (await page.getByTestId('bts-answer-body').first().innerText()).includes('Partial before restart'));
    await page.getByTestId('bts-stop').waitFor();

    // Simulate a crash (drop /api/v1/events before shutdown so no Stopped event reaches the UI)
    // and restart tc4 behind the same origin without reloading the page.
    proxy.dropEvents();
    await env.close({ keepDir: true });
    env = await startRustEnv({ scenario: 'store', tc4: setup.tc4, ui: setup.ui, bts: fake.url, existingDir: envDir });
    await env.call('net/set', { request: newRequestId(), on: true });
    proxy.retarget(env);

    await page.getByTestId('project-sample_burrito').waitFor({ timeout: 30_000 });
    await openTitusBtServant(page);

    assert.equal(await page.getByTestId('bts-stop').count(), 0, 'Stop button must not stay stuck after restart');
    await page.getByTestId('bts-send').waitFor();
    const questions = await page.getByTestId('bts-question').allInnerTexts();
    assert.equal(questions.filter((q) => q.includes('Interrupted question?')).length, 1, 'interrupted question shown once');
    assert.ok((await page.getByTestId('bts-answer-body').first().innerText()).includes('Partial before restart'));
    await page.getByTestId('bts-ask-again').waitFor();

    fake.reply({ type: 'answer', text: 'Answer after restart.' });
    await page.getByTestId('bts-input').fill('After restart?');
    await page.getByTestId('bts-send').click();
    await until('new answer arrives after restart', async () => (await page.getByTestId('bts-answer-body').allInnerTexts()).some((a) => a.includes('Answer after restart.')));
  } finally {
    await env.close();
    fs.rmSync(runDir, { recursive: true, force: true });
    await browser.close();
    await proxy.close();
    await fake.close();
  }
});
