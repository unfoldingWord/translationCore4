// Open and Understand (B3): J15's overlay on a held open, the open from a tile and its refusal,
// the close at Home, the book rail's tooltip, a unit's focus and its lit words, the helps
// panel's divider, its tabs and the article pane, and a project in another numbering.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/understand.test.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { sideloadBundledHelps } from '../bundled-helps.mjs';
import { REPO, newRequestId } from '../env-rust.mjs';
import { browserTest, catalog, recordRequests, sleep, until, withApp } from './kit.mjs';

const BIBLE = 'sample_burrito';
const titus = (page) => page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ });
const jonah = (page) => page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Jonah/ });
const overlay = (page) => page.getByTestId('open-progress');

/** Opens Titus from its tile and waits for Understand with its passage. */
async function openTitus(page) {
  await titus(page).click();
  await page.getByTestId('understand').waitFor();
  await page.getByTestId('understand-unit-s1').waitFor();
}

// J15 (UI half): the overlay shows 300 ms after the click by its own timer. The open is held
// before the server has it (its request waits in the page), so no job exists and no event can
// be what shows it; released, the open goes on and the overlay goes once Titus shows.
browserTest('j15_the_overlay_shows_at_300_ms_of_a_held_open_with_no_event', async () => {
  await withApp(async ({ page }) => {
    let release;
    const held = new Promise((resolve) => { release = resolve; });
    await page.route('**/api/v1/session/open', async (route) => { await held; await route.continue(); });
    await page.evaluate(() => {
      window.__overlayAt = null;
      // The click is timed in the page, where the overlay's timer starts: the time Playwright
      // takes to deliver it on a busy runner is no part of the 300 ms.
      window.__clickedAt = null;
      document.addEventListener('click', () => { window.__clickedAt ??= performance.now(); }, { capture: true });
      new MutationObserver(() => {
        const shown = document.querySelector('[data-testid="open-progress"]');
        if (shown && !window.__overlayAt) window.__overlayAt = { at: performance.now(), stage: shown.dataset.stage };
      }).observe(document.body, { childList: true, subtree: true, attributes: true });
    });
    await titus(page).click();
    const clicked = await page.evaluate(() => window.__clickedAt);
    await sleep(150);
    assert.equal(await overlay(page).count(), 0, 'nothing for the first 300 ms');
    await overlay(page).waitFor({ timeout: 2_000 });
    const first = await page.evaluate(() => window.__overlayAt);
    const after = first.at - clicked;
    assert.ok(after >= 300 && after < 600, `shown ${Math.round(after)} ms after the click`);
    assert.equal(first.stage, 'journal', 'tC4\'s first stage, with no report');
    assert.equal(await page.getByTestId('open-progress-stage').textContent(), 'Reading the journal');
    assert.equal(await overlay(page).getByRole('progressbar').getAttribute('aria-busy'), 'true', 'indeterminate until a count');
    assert.equal(await page.getByTestId('understand').count(), 0, 'nothing is open while the open is held');
    release();
    await page.getByTestId('understand-unit-s1').waitFor();
    await overlay(page).waitFor({ state: 'detached' });
  });
});

// The server half: an open held on the server (`test/hold` at `open`) keeps its overlay up and
// its project unopened until it is released.
browserTest('an_open_held_on_the_server_keeps_the_overlay_until_released', async () => {
  await withApp(async ({ page, env }) => {
    await env.call('test/hold', { request: newRequestId(), at: 'open' });
    await titus(page).click();
    await overlay(page).waitFor({ timeout: 2_000 });
    await sleep(1_200);
    assert.equal(await overlay(page).count(), 1, 'still up while held');
    assert.equal(await page.getByTestId('understand').count(), 0);
    await env.call('test/release', { request: newRequestId(), at: 'open' });
    await page.getByTestId('understand-unit-s1').waitFor();
    await overlay(page).waitFor({ state: 'detached' });
  });
});

// tC4 #507 and #603: a tile opens Understand at chapter 1; each rail row's share has its tooltip.
browserTest('a_tile_opens_understand_at_chapter_1_with_the_rails_tooltips', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    assert.equal(await page.locator('main h2').textContent(), 'Titus 1');
    assert.equal(await page.getByTestId('mode-switch').getByRole('tab', { selected: true }).textContent(), 'Understand');
    assert.equal(await page.getByTitle('11% of this book\'s verses are drafted').count(), 1);
    const units = await page.locator('[data-testid^="understand-unit-"]').evaluateAll((els) => els.map((e) => e.dataset.testid));
    assert.deepEqual(units, ['s1', 's4', 's6', 's8', 's10', 's12', 's15'].map((k) => `understand-unit-${k}`));
    // Verse view: one unit per verse, and the choice is this computer's for the project.
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await page.getByTestId('understand-unit-v16').waitFor();
    // Chapter 2 from the rail.
    await page.getByRole('button', { name: '2', exact: true }).click();
    await until('Titus 2', async () => (await page.locator('main h2').textContent()) === 'Titus 2');
  });
});

browserTest('a_refused_open_says_why_on_home_and_opens_nothing', async () => {
  await withApp(async ({ page, env }) => {
    const refused = { type: 'err', value: { type: 'refused', value: { type: 'open', value: { type: 'unreadable', value: { reason: 'ingredients/tc/project.json is not valid JSON' } } } } };
    await page.route('**/api/v1/session/open', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(refused) }), { times: 1 });
    await titus(page).click();
    const banner = page.getByTestId('home-open-error');
    await banner.waitFor();
    assert.match(await banner.textContent(), /The project could not be opened\. ingredients\/tc\/project\.json is not valid JSON/);
    assert.equal(await banner.getByTestId('ask-for-help').count(), 1, 'Ask for help (tC4 #378)');
    assert.equal(await overlay(page).count(), 0, 'the overlay never stays up');
    assert.deepEqual((await env.call('app/hello', {})).sessions, []);
  });
});

browserTest('going_home_closes_the_screen_session', async () => {
  await withApp(async ({ page, env }) => {
    await openTitus(page);
    assert.equal((await env.call('app/hello', {})).sessions.length, 1);
    await page.getByTitle(/Switch project/).click();
    await page.getByTestId(`project-${BIBLE}`).waitFor();
    await until('the session closed', async () => (await env.call('app/hello', {})).sessions.length === 0);
  });
});

// F3: a unit's focus selects its first help, whose quote lights the source words; hovering a
// card lights its own.
browserTest('a_focused_help_lights_its_words_in_the_passage', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    const requests = recordRequests(page);
    const mark = requests.mark();
    await page.getByTestId('understand-unit-s4').click();
    await until('words lit in Titus 1:4-5', async () => (await page.getByTestId('understand-unit-s4').getByTestId('source-hl').count()) > 0);
    assert.equal(await page.getByTestId('understand-unit-s4').getAttribute('data-focused'), 'true');
    assert.deepEqual(requests.api(mark), [], 'focus and highlight read nothing');
    await page.getByTestId('helps-note').first().hover();
    await sleep(100);
    assert.ok(await page.getByTestId('source-hl').count() > 0);
  }, { scenario: 'en-pins' });
});

// A unit clicked before the chapter's helps have arrived lights its first help once they do: on a
// slow computer a person can click a passage while the helps are still loading.
browserTest('a_unit_focused_before_its_helps_arrive_lights_them_when_they_do', async () => {
  await withApp(async ({ page }) => {
    let release;
    const held = new Promise((resolve) => { release = resolve; });
    await page.route('**/api/v1/helps/passage', async (route) => { await held; await route.continue(); });
    await openTitus(page);
    await page.getByTestId('understand-unit-s4').click();
    assert.equal(await page.getByTestId('understand-unit-s4').getAttribute('data-focused'), 'true');
    assert.equal(await page.getByTestId('source-hl').count(), 0, 'no help to light yet');
    release();
    await until('words lit in Titus 1:4-5', async () => (await page.getByTestId('understand-unit-s4').getByTestId('source-hl').count()) > 0);
    assert.equal(await page.getByTestId('understand-unit-s1').getByTestId('source-hl').count(), 0, 'only the focused unit');
  }, { scenario: 'en-pins' });
});

// A click on a card lights it and leaves the other cards as they were: a note the person
// expanded stays expanded, as tC4 keeps each keyed card.
browserTest('a_card_click_keeps_an_expanded_note_expanded', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    const notes = page.getByTestId('helps-note');
    await notes.first().waitFor();
    const expand = notes.filter({ has: page.getByTestId('note-expand') }).first().getByTestId('note-expand');
    await expand.click();
    assert.equal(await expand.getAttribute('aria-expanded'), 'true');
    const other = await notes.evaluateAll((els) => els.findIndex((el) => !el.querySelector('[data-testid="note-expand"]') && el.dataset.focused !== 'true'));
    assert.ok(other >= 0, 'a short note that is not lit');
    await notes.nth(other).click({ position: { x: 8, y: 8 } });
    await until('the clicked card is lit', async () => (await notes.nth(other).getAttribute('data-focused')) === 'true');
    assert.equal(await expand.getAttribute('aria-expanded'), 'true', 'the expanded note is still expanded');
  }, { scenario: 'en-pins' });
});

// tC4 #602: the divider resizes the panel within 280 to 720 px, toward the passage.
browserTest('helps_panel_width_follows_the_divider_drag', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    const panel = page.getByTestId('helps-panel');
    const before = (await panel.boundingBox()).width;
    const divider = (await page.getByTestId('helps-divider').boundingBox());
    const x = divider.x + divider.width / 2;
    const y = divider.y + 200;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x - 60, y, { steps: 4 });
    await page.mouse.up();
    await until('wider by 60 px', async () => Math.round((await panel.boundingBox()).width) === Math.round(before + 60));
    await page.mouse.move(x - 60, y);
    await page.mouse.down();
    await page.mouse.move(x - 2000, y, { steps: 4 });
    await page.mouse.up();
    await until('at most 720 px', async () => Math.round((await panel.boundingBox()).width) === 720);
    await page.getByTestId('toggle-helps').click();
    await panel.waitFor({ state: 'detached' });
  });
});

// tC4 #601, #619: the article's header stays in view while it scrolls; its marks are drawn.
browserTest('article_close_button_visible_after_scroll', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await page.getByTestId('helps-word').filter({ hasText: 'of God' }).first().getByText('Read the article').click();
    const article = page.getByTestId('understand-article');
    await article.waitFor();
    assert.equal(await page.getByTestId('helps-article-title').textContent(), 'God');
    const text = await article.textContent();
    assert.ok(!text.includes('__') && !text.includes('**'), 'no raw bold marks');
    await article.evaluate((el) => { el.parentElement.scrollTop = el.parentElement.scrollHeight; });
    await sleep(100);
    assert.ok(await page.getByTestId('helps-article-close').isVisible());
    await page.getByTestId('helps-article-close').click();
    await page.getByTestId('helps-article-pane').waitFor({ state: 'detached' });
  }, { scenario: 'en-pins' });
});

function patchBurritoEntry(dir, rel, content) {
  const metaPath = path.join(dir, 'metadata.json');
  const meta = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
  const entry = meta.ingredients[rel];
  entry.size = content.length;
  entry.checksum = { md5: crypto.createHash('md5').update(content).digest('hex') };
  fs.writeFileSync(metaPath, JSON.stringify(meta, null, 2));
  fs.writeFileSync(path.join(dir, rel), content);
}

function rscJonahState(state) {
  const projDir = path.join(state, 'repos', '_local_', '_local_', BIBLE);
  const vrs = fs.readFileSync(path.join(REPO, 'crates', 'tc-versification', 'schemes', 'rsc.json'));
  patchBurritoEntry(projDir, 'ingredients/vrs.json', vrs);
  const projJon = Buffer.from(
    '\\id JON ejemplo_tj\n\\usfm 3.0\n\\h Jonás\n\\toc1 El Libro de Jonás\n\\toc2 Jonás\n\\toc3 Jon\n\\mt Jonás\n'
    + '\\c 1\n\\p\n\\v 16 ___\n'
    + '\\c 2\n\\p\n' + Array.from({ length: 11 }, (_, i) => `\\v ${i + 1} ___`).join('\n') + '\n',
  );
  patchBurritoEntry(projDir, 'ingredients/JON.usfm', projJon);
  const ultDir = path.join(state, 'repos', '_local_', '_sideloaded_', 'en_ult');
  const ultJon = Buffer.from(
    '\\id JON EN_ULT\n\\usfm 3.0\n'
    + '\\c 1\n\\p\n\\ts\\*\n\\v 15 They threw Jonah.\n\\v 16 The men feared.\n\\v 17 A great fish swallowed Jonah.\n'
    + '\\c 2\n\\p\n\\ts\\*\n\\v 1 Jonah prayed.\n\\v 2 He cried out.\n\\v 3 Deep water.\n'
    + '\\ts\\*\n\\v 4 Driven out.\n\\v 5 Waters surrounded me.\n\\v 6 You brought up my life.\n'
    + '\\ts\\*\n\\v 7 My soul fainted.\n\\v 8 Worthless idols.\n\\v 9 Voice of thanksgiving.\n'
    + '\\ts\\*\n\\v 10 The fish vomited Jonah.\n',
  );
  patchBurritoEntry(ultDir, 'ingredients/JON.usfm', ultJon);
}

// #118: a real non-eng (`rsc`) Jonah 2 project supports Section and Verse views in Understand.
// Section groups consecutive mapped rows by the source's `\ts\*` markers across source-chapter
// boundaries; Verse keeps every project verse separate; comments follow M2 over verbatim
// project references (I1).
browserTest('cross_frame_project_supports_section_and_verse_views_with_project_keyed_notes', async () => {
  await withApp(async ({ page, env }) => {
    await jonah(page).click();
    await page.getByTestId('understand').waitFor();
    await page.getByRole('button', { name: '2', exact: true }).click();
    await page.getByTestId('understand-unit-ms2:1').waitFor();
    assert.equal(await page.getByTestId('understand-verse-only').count(), 0, 'no verse-only statement on Understand');
    assert.equal(await page.getByRole('tab', { name: 'Section', exact: true }).getAttribute('aria-selected'), 'true');
    const sectionIds = await page.locator('[data-testid^="understand-unit-"]').evaluateAll((els) => els.map((e) => e.dataset.testid));
    assert.deepEqual(sectionIds, [
      'understand-unit-ms2:1',
      'understand-unit-ms2:2',
      'understand-unit-ms2:5',
      'understand-unit-ms2:8',
      'understand-unit-ms2:11',
    ]);
    assert.deepEqual(await page.getByTestId('understand-unit-ms2:1').locator('sup').allTextContents(), ['17']);
    assert.deepEqual(await page.getByTestId('understand-unit-ms2:2').locator('sup').allTextContents(), ['1', '2', '3']);
    assert.deepEqual(await page.getByTestId('understand-unit-ms2:5').locator('sup').allTextContents(), ['4', '5', '6']);
    assert.match(await page.getByTestId('understand-unit-ms2:1').textContent(), /Jonah 1:17/);
    assert.match(await page.getByTestId('understand-unit-ms2:2').textContent(), /Jonah 2:1–3/);

    const saveStatus = page.getByTestId('save-indicator');
    const secBox = page.getByTestId('understand-unit-ms2:2').locator('textarea');
    await secBox.fill('note on 2:2');
    await secBox.blur();
    await until('section note saved', async () => (await saveStatus.getAttribute('data-state')) === 'saved');

    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await page.getByTestId('understand-unit-m2:11').waitFor();
    const verseIds = await page.locator('[data-testid^="understand-unit-"]').evaluateAll((els) => els.map((e) => e.dataset.testid));
    assert.deepEqual(verseIds, Array.from({ length: 11 }, (_, i) => `understand-unit-m2:${i + 1}`));
    assert.equal(await page.getByTestId('understand-unit-m2:2').locator('textarea').inputValue(), 'note on 2:2');
    assert.equal(await page.getByTestId('understand-unit-m2:1').locator('textarea').inputValue(), '', 'verbatim project ref I1');

    const v3Box = page.getByTestId('understand-unit-m2:3').locator('textarea');
    await v3Box.fill('note on 2:3');
    await v3Box.blur();
    await until('verse 3 note saved', async () => (await env.call('editor/book', { at: (await env.call('app/hello', {})).sessions[0].at, book: 'JON' })).comments.some((c) => c.chapter === 2 && c.verse === 3 && c.text === 'note on 2:3'));

    await page.getByRole('tab', { name: 'Section', exact: true }).click();
    await page.getByTestId('understand-unit-ms2:2').waitFor();
    assert.equal(await page.getByTestId('understand-unit-ms2:2').locator('textarea').inputValue(), 'note on 2:2');
    assert.match(await page.getByTestId('understand-unit-ms2:2').getByTestId('understand-notes-in-section').textContent(), /1 more saved user comment\(s\)/);
  }, { scenario: 'en-pins', editState: rscJonahState });
});

// #118, #121: an interleaved OtherBook verse splits a mapped section, an all-OtherBook chapter
// (like vul Daniel 13 / DAG 13) hides the Section/Verse switch (D30), and an Unknown versification
// hides the switch and shows understand-frame-unavailable.
browserTest('cross_frame_unknown_hides_switch_and_other_book_splits_section', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      const rows = reply.value.panes[0].text.value.verses.map((v) => (v.key === '2'
        ? { verse: v.key, source: { type: 'otherBook', value: { to: 'DAG 13:1' } } }
        : { verse: v.key, source: { type: 'verse', value: { book: 'TIT', chapter: 1, verse: v.key } } }));
      for (const pane of reply.value.panes) {
        if (pane.text.type === 'ready') {
          pane.text.value.sections = [1, 3];
          pane.text.value.verses = pane.text.value.verses.filter((v) => v.key !== '2');
        }
      }
      reply.value.frame = { type: 'mapped', value: { rows } };
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await titus(page).click();
    await page.getByTestId('understand-unit-ms1:1').waitFor();
    const ids = await page.locator('[data-testid^="understand-unit-"]').evaluateAll((els) => els.map((e) => e.dataset.testid));
    assert.deepEqual(ids, ['understand-unit-ms1:1', 'understand-unit-x1:2', 'understand-unit-ms1:3']);
    assert.match(await page.getByTestId('understand-unit-x1:2').textContent(), /Project verse 1:2 corresponds to DAG 13:1/);
    assert.deepEqual(await page.getByTestId('understand-unit-ms1:3').locator('sup').first().textContent(), '3');
  });

  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      const rows = reply.value.panes[0].text.value.verses.map((v, i) => (
        { verse: v.key, source: { type: 'otherBook', value: { to: `DAG 13:${i + 1}` } } }
      ));
      for (const pane of reply.value.panes) {
        if (pane.text.type === 'ready') {
          pane.text.value.sections = [];
          pane.text.value.verses = [];
        }
      }
      reply.value.frame = { type: 'mapped', value: { rows } };
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await titus(page).click();
    await page.getByTestId('understand-unit-x1:1').waitFor();
    assert.equal(await page.getByRole('tab', { name: 'Section', exact: true }).count(), 0, 'D30: no switch with zero mapped verse rows');
    assert.equal(await page.getByRole('tab', { name: 'Verse', exact: true }).count(), 0, 'D30: no switch with zero mapped verse rows');
  });

  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      reply.value.frame = { type: 'unknown' };
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await titus(page).click();
    await page.getByTestId('understand-frame-unavailable').waitFor();
    assert.equal(await page.getByRole('tab', { name: 'Section', exact: true }).count(), 0);
    assert.equal(await page.getByRole('tab', { name: 'Verse', exact: true }).count(), 0);
  });
});

// Sideloads the real bundled en_ult release with NEH.usfm only, so adding blank Ezra in an
// `lxx` project seeds all 23 chapters from lxx.json while cross-book source reads load NEH.
function sideloadBundledUltNehemiah(state) {
  const modules = process.env.PLAYWRIGHT_MODULE
    ? path.dirname(process.env.PLAYWRIGHT_MODULE)
    : path.join(REPO, 'parity', 'tc4-baseline', 'node_modules');
  const { unzipSync, strFromU8 } = createRequire(import.meta.url)(path.join(modules, 'fflate'));
  const dir = path.join(REPO, 'bundle', 'en');
  const [name] = fs.readdirSync(dir).filter((file) => file.startsWith('en_ult_') && file.endsWith('.sb.zip'));
  const version = name.slice('en_ult_'.length, -'.sb.zip'.length);
  const entries = unzipSync(fs.readFileSync(path.join(dir, name)));
  const metaBytes = entries['en_ult/metadata.json'];
  const nehBytes = entries['en_ult/ingredients/NEH.usfm'];
  const to = path.join(state, 'repos', '_local_', '_sideloaded_', 'bundled-en_ult');
  fs.mkdirSync(path.join(to, 'ingredients'), { recursive: true });
  fs.writeFileSync(path.join(to, 'metadata.json'), metaBytes);
  fs.writeFileSync(path.join(to, 'ingredients', 'NEH.usfm'), nehBytes);
  const metadata = JSON.parse(strFromU8(metaBytes).replace(/^\uFEFF/, ''));
  const [[ownerRepo, dcs]] = Object.entries(metadata.identification.primary.dcs);
  const flavor = metadata.type.flavorType;
  const recordsFile = path.join(state, 'client_settings', 'uw-tc4.json');
  const records = JSON.parse(fs.readFileSync(recordsFile, 'utf8'));
  records.installedResources['_local_/_sideloaded_/bundled-en_ult'] = {
    repoPath: `git.door43.org/${ownerRepo}`,
    version,
    sha: dcs.revision,
    flavor: `${flavor.name}/${flavor.flavor.name}`,
  };
  fs.writeFileSync(recordsFile, `${JSON.stringify(records, null, 2)}\n`);
}

// tC4 #121 review finding 1: when a mapped book is missing from an installed pane, Understand
// still shows each unit's mapped book label and keeps its comment box (matching Translate).
browserTest('cross_frame_missing_mapped_book_still_shows_mapped_labels_and_comments', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      const rows = [
        { verse: '1', source: { type: 'verse', value: { book: 'NEH', chapter: 1, verse: '1' } } },
        { verse: '2', source: { type: 'unmapped' } },
      ];
      for (const pane of reply.value.panes) {
        pane.text = { type: 'missing' };
      }
      reply.value.frame = { type: 'mapped', value: { rows } };
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await titus(page).click();
    await page.getByTestId('understand-unit-ms1:1').waitFor();
    assert.match(await page.getByTestId('understand-unit-ms1:1').textContent(), /Nehemiah 1:1/);
    assert.equal(await page.getByTestId('understand-unit-ms1:1').locator('textarea').count(), 1);
    assert.match(await page.getByTestId('understand-unit-u1:2').textContent(), /no place in the source/);
    assert.match(await page.locator('main').textContent(), /This source is not available for this book/);
  });
});

// tC4 #121: end-to-end with zero mocked replies. In an `lxx` project, Ezra 11 maps to eng
// Nehemiah 1 and Ezra 13:33 maps to eng Nehemiah 4:1. Understand and Translate display
// Nehemiah's text under Nehemiah's labels while comprehension notes save against Ezra 11:1.
browserTest('lxx_ezra_11_shows_nehemiah_source_text_and_saves_comment_on_ezra_11', async () => {
  const en = catalog('en');
  await withApp(async ({ page, env }) => {
    await page.getByTestId('add-project').click();
    await page.getByTestId('add-project-bible').click();
    await page.getByTestId('nb-start-blank').click();
    await page.getByLabel('Language name').waitFor();
    await page.getByLabel('Bible name').fill('Esdras LXX');
    await page.getByLabel('Language name').fill('Español');
    await page.getByLabel('Code', { exact: true }).click();
    await page.getByLabel('Code', { exact: true }).fill('es-419');
    await page.getByRole('button', { name: 'Left to right' }).click();
    await page.getByRole('button', { name: /Versification/ }).click();
    await page.getByRole('combobox', { name: 'Versification' }).click();
    await page.getByRole('option', { name: 'lxx', exact: true }).click();
    await page.getByRole('button', { name: en['newBible.create'] }).click();
    await page.getByRole('button', { name: en['addBook.blankTitle'] }).click();
    await page.getByRole('combobox', { name: en['addBook.book'], exact: true }).click();
    await page.getByRole('option', { name: 'Ezra' }).click();
    await page.getByRole('button', { name: en['addBook.create'] }).click();
    await page.getByTestId('understand').waitFor();

    await page.getByRole('button', { name: '11', exact: true }).click();
    await page.getByRole('heading', { name: 'Ezra 11', exact: true }).waitFor();
    const unit11 = page.getByTestId('understand-unit-ms11:1');
    await unit11.waitFor();
    const text11 = await unit11.textContent();
    assert.match(text11, /Nehemiah 1:1/, 'unit label names mapped book');
    assert.equal(await unit11.locator('sup').first().textContent(), '1');
    assert.match(text11, /The words of Nehemiah the son of Hacaliah/);
    assert.match(await page.getByTestId('helps-cross-book').textContent(), /NEH 1:1/);

    const note = 'Note on Ezra 11:1';
    const box = unit11.locator('textarea');
    await box.fill(note);
    await box.blur();
    await until('comment saved on Ezra 11:1', async () => (await page.getByTestId('save-indicator').getAttribute('data-state')) === 'saved');

    const hello = await env.call('app/hello', {});
    const bookView = await env.call('editor/book', { at: hello.sessions[0].at, book: 'EZR' });
    assert.ok(
      bookView.comments.some((c) => c.chapter === 11 && c.verse === 1 && c.text === note),
      `expected comment on EZR 11:1, got ${JSON.stringify(bookView.comments)}`,
    );

    await page.getByRole('button', { name: '13', exact: true }).click();
    await page.getByRole('heading', { name: 'Ezra 13', exact: true }).waitFor();
    const unit13 = page.getByTestId('understand-unit-ms13:33');
    await unit13.waitFor();
    const text13 = await unit13.textContent();
    assert.match(text13, /Nehemiah 4:1/, 'Ezra 13:33 maps to Nehemiah 4:1');
    assert.equal(await unit13.locator('sup').first().textContent(), '1');
    assert.match(text13, /Sanballat heard/);

    await page.getByRole('button', { name: '11', exact: true }).click();
    await page.getByRole('heading', { name: 'Ezra 11', exact: true }).waitFor();
    await page.reload();
    await page.getByTestId('understand-unit-ms11:1').waitFor();
    assert.equal(await page.getByTestId('understand-unit-ms11:1').locator('textarea').inputValue(), note);

    await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
    const draftSource = page.getByTestId('draft-source-text').first();
    await draftSource.waitFor();
    assert.match(await draftSource.textContent(), /The words of Nehemiah the son of Hacaliah/);
    const labels = await page.locator('main span').filter({ hasText: /^Nehemiah 1:/ }).allTextContents();
    assert.equal(labels[0], 'Nehemiah 1:1');
  }, { editState: sideloadBundledUltNehemiah });
});

// tC4 #628: an article's table is a table, its numbered items keep their numbers, and a
// nested item sits further in. The sample's articles hold none, so the reply is the server's
// for an article that does (tc-helps' `ta_article_with_a_table_renders_a_table`).
browserTest('an_article_draws_its_table_numbers_and_nesting', async () => {
  await withApp(async ({ page }) => {
    const span = (text, bold = false) => ({ text, bold, italic: false });
    const block = (kind, text, more = {}) => ({ kind, quote: 0, spans: [span(text)], depth: 0, number: null, cells: [], header: false, ...more });
    const row = (cells, header) => block('tr', cells.join(' '), { cells: cells.map((c) => [span(c, header)]), header });
    const blocks = [
      block('h', 'Numbers'),
      row(['Word', 'Meaning'], true),
      row(['hesed', 'loyal love'], false),
      block('ol', 'one', { number: '1' }),
      block('li', 'top'),
      block('li', 'under', { depth: 1 }),
    ];
    await page.route('**/api/v1/helps/article', (route) => route.fulfill({ status: 200, contentType: 'application/json',
      body: JSON.stringify({ type: 'ok', value: { type: 'found', value: { title: 'God', blocks, dir: 'ltr' } } }) }));
    await openTitus(page);
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await page.getByTestId('helps-word').first().getByText('Read the article').click();
    const article = page.getByTestId('understand-article');
    await article.waitFor();
    assert.deepEqual(await article.locator('th').allTextContents(), ['Word', 'Meaning']);
    assert.deepEqual(await article.locator('td').allTextContents(), ['hesed', 'loyal love']);
    assert.ok((await article.textContent()).includes('1. one'));
    const indent = async (text) => article.getByText(text, { exact: true }).evaluate((el) => getComputedStyle(el).paddingInlineStart);
    assert.deepEqual([await indent('top'), await indent('under')], ['14px', '28px']);
  }, { scenario: 'en-pins' });
});

// tC4 #910: an article's and a note's `<br>`, `<sup>` and `<u>` are a line break, superscript
// and underlined. The sample's helps hold none, so the replies are the server's for text that
// does (tc-helps' `html_marks_are_a_break_a_superscript_and_an_underline`); the article pane
// and the note cards draw spans with one function, which the Check panel draws with too.
browserTest('helps_draw_a_break_a_superscript_and_an_underline', async () => {
  await withApp(async ({ page }) => {
    const blocks = [
      { kind: 'p', quote: 0, spans: [{ text: 'Use the verb.\nOr a noun.' }], depth: 0, number: null, cells: [], header: false },
      { kind: 'p', quote: 1, spans: [{ text: ' 1', sup: true }, { text: ' It came about for the ' }, { text: 'church', underline: true }], depth: 0, number: null, cells: [], header: false },
    ];
    await page.route('**/api/v1/helps/article', (route) => route.fulfill({ status: 200, contentType: 'application/json',
      body: JSON.stringify({ type: 'ok', value: { type: 'found', value: { title: 'God', blocks, dir: 'ltr' } } }) }));
    await page.route('**/api/v1/helps/passage', async (route) => {
      const reply = await (await route.fetch()).json();
      reply.value.notes.value.items[0].note = blocks;
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await openTitus(page);
    const drawn = async (root) => ({
      text: (await root.textContent()).includes('<'),
      br: await root.locator('br').count(),
      sup: await root.locator('sup').allTextContents(),
      u: await root.locator('u').allTextContents(),
    });
    const want = { text: false, br: 1, sup: [' 1'], u: ['church'] };
    const note = page.getByTestId('helps-note').first();
    await note.waitFor();
    assert.deepEqual(await drawn(note), want, 'the note card');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await page.getByTestId('helps-word').first().getByText('Read the article').click();
    const article = page.getByTestId('understand-article');
    await article.waitFor();
    assert.deepEqual(await drawn(article), want, 'the article pane');
    assert.equal(await article.locator('sup').evaluate((el) => getComputedStyle(el).verticalAlign), 'super');
    assert.equal(await article.locator('u').evaluate((el) => getComputedStyle(el).textDecorationLine), 'underline');
  }, { scenario: 'en-pins' });
});

// tC4 #621: the simplified text's verse numbers are superscript, as in the passage.
browserTest('simplified_tab_verse_numbers_are_superscript', async () => {
  await withApp(async ({ page }) => {
    await openTitus(page);
    await page.getByRole('tab', { name: 'UST', exact: true }).click();
    const simplified = page.getByTestId('understand-simplified');
    await simplified.waitFor();
    const numbers = await simplified.locator('sup').allTextContents();
    assert.equal(numbers[0], '1', 'the focused unit Titus 1:1-3 starts at verse 1');
    assert.equal(await simplified.locator('sup').first().evaluate((el) => getComputedStyle(el).verticalAlign), 'super');
  }, { scenario: 'en-pins' });
});

// tC4 #650's right-to-left helps under an English interface are proved on BSOJ's real package
// (#1145): `arabic-gateway-package.test.mjs`, `arabic_helps_from_package_to_screen`.

// #1137: a gateway Bible that reads right to left reads so in Understand's passage and in
// Translate's source column, under its own language and in the Arabic face, in an English
// interface. The sample's Bible is English, so the reply is the server's for a pane whose text
// is Arabic: its direction and language, and its first verse's words.
browserTest('an_arabic_bible_pane_reads_right_to_left_in_understand_and_translate', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      for (const pane of reply.value.panes) {
        Object.assign(pane, { dir: 'rtl', lang: 'ar' });
        const first = pane.text?.value?.verses?.[0];
        if (first) Object.assign(first, { text: 'بولس عبد الله', tokens: ['بولس', ' ', 'عبد', ' ', 'الله'] });
      }
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await openTitus(page);
    const direction = (locator) => locator.evaluate((el) => getComputedStyle(el).direction);
    const font = (locator) => locator.evaluate((el) => getComputedStyle(el).fontFamily);
    const passage = page.getByTestId('understand-unit-s1').locator('p').first();
    assert.equal(await direction(passage), 'rtl', 'Understand');
    assert.equal(await passage.getAttribute('lang'), 'ar', 'Understand: the language of its Bible');
    assert.match(await font(passage), /Amiri/, 'Understand: the Arabic face');
    await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
    const source = page.getByTestId('draft-source-text').first();
    await source.waitFor();
    assert.equal(await direction(source), 'rtl', 'Translate');
    assert.equal(await source.getAttribute('lang'), 'ar', 'Translate: the language of its Bible');
    assert.match(await font(source), /Amiri/, 'Translate: the Arabic face');
    // The translation keeps its face only because this project's own text is Latin: a text in
    // Arabic letters takes the Arabic face (#1166, `scripture-look.test.mjs`).
    assert.doesNotMatch(await font(page.getByTestId('draft-target-text').first()), /Amiri/, 'the translation keeps its face');
    assert.equal(await direction(page.getByTestId('draft-target-text').first()), 'ltr', 'the translation keeps its own');
    assert.equal(await page.evaluate(() => document.documentElement.dir || 'ltr'), 'ltr', 'the interface stays English');
  }, { scenario: 'en-pins' });
});

// tC4 #836: an English question under an Arabic set keeps its own direction; the pane's
// direction lays the cards out, each text reads as it is written. The reply stays faked
// (#1145): the fixtures hold no package with English questions under an Arabic set (BSOJ's
// own English Titus questions were left out by owner decision, 2026-12-08).
browserTest('an_english_question_under_an_arabic_set_reads_left_to_right', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/helps/passage', async (route) => {
      const reply = await (await route.fetch()).json();
      // An Arabic set's questions as the server answers them, one left in English (the
      // scenario installs no questions, so the slot is drawn as a ready one).
      reply.value.questions = {
        type: 'ready',
        value: { items: [{ id: 'q1', chapter: '1', verse: '1', question: 'Who wrote this letter?', response: 'Paul.' }], dir: 'rtl', fallback: false },
      };
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await openTitus(page);
    await page.getByRole('tab', { name: 'Questions', exact: true }).click();
    const question = page.getByTestId('understand-question').first();
    await question.waitFor();
    assert.equal(await question.getAttribute('dir'), 'rtl', 'the pane is laid out in the set\'s direction');
    assert.equal(await question.locator('p').first().evaluate((el) => getComputedStyle(el).direction), 'ltr', 'the English question reads left to right');
  }, { scenario: 'en-pins' });
});

// tC4 #836: a note or word title reads by its own first strong character under a
// right-to-left set, while the card keeps the set's direction.
// The reply stays faked (#1145): BSOJ's real package titles its cards with Arabic gateway words,
// so no real package here puts an English title and an Arabic one under a right-to-left set.
browserTest('note_and_word_titles_under_an_arabic_set_read_in_their_own_direction', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/helps/passage', async (route) => {
      const reply = await (await route.fetch()).json();
      for (const slot of ['notes', 'words']) if (reply.value[slot].type === 'ready') reply.value[slot].value.dir = 'rtl';
      // One note titled in Arabic: with no pane focus the card is titled by its quote.
      const arabic = reply.value.notes.value.items.find((n) => n.quote);
      Object.assign(arabic, { panes: [], quote: 'بولس' });
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await openTitus(page);
    // The title is the card's own paragraph; the book intro's note has none.
    const title = (card) => card.locator(':scope > p');
    const directionOf = (el) => el.evaluate((node) => getComputedStyle(node).direction);
    const note = page.getByTestId('helps-note').filter({ hasText: 'of the chosen people' });
    assert.equal(await note.getAttribute('dir'), 'rtl', 'the note card is laid out in the set\'s direction');
    assert.equal(await directionOf(title(note)), 'ltr', 'the English note title reads left to right');
    const arabic = page.getByTestId('helps-note').filter({ hasText: 'بولس' });
    assert.equal(await directionOf(title(arabic)), 'rtl', 'the Arabic note title reads right to left');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    const word = page.getByTestId('helps-word').first();
    assert.equal(await directionOf(title(word)), 'ltr', 'the English word title reads left to right');
    assert.equal(await word.getAttribute('dir'), 'rtl', 'the word card is laid out in the set\'s direction');
  }, { scenario: 'en-pins' });
});

// #1050: when the gateway Bible marks no \ts\* in the open chapter and the translation marks
// none either, Understand's Section view falls back to the pinned English ULT's section starts,
// and clicking a fallback unit focuses it and filters/lights Helps for that range.
// The fallback is the pinned (bundled) English ULT, which an installed app holds; the
// scenario's en_ult v91 pane is another commit and is not used (INV-FALLBACK-SECTIONS-LADDER).
browserTest('understand_falls_back_to_english_sections_when_gateway_marks_none', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/editor/sources', async (route) => {
      const reply = await (await route.fetch()).json();
      for (const pane of [...reply.value.panes, reply.value.original].filter(Boolean)) {
        if (pane.text.type === 'ready') pane.text.value.sections = [1];
      }
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await openTitus(page);
    const ids = await page.locator('[data-testid^="understand-unit-"]').evaluateAll((els) => els.map((el) => el.dataset.testid));
    assert.deepEqual(ids, [
      'understand-unit-s1',
      'understand-unit-s4',
      'understand-unit-s6',
      'understand-unit-s8',
      'understand-unit-s10',
      'understand-unit-s12',
      'understand-unit-s15',
    ]);
    await page.getByTestId('understand-unit-s4').click();
    await until('words lit in fallback Titus 1:4-5', async () => (await page.getByTestId('understand-unit-s4').getByTestId('source-hl').count()) > 0);
    assert.equal(await page.getByTestId('understand-unit-s4').getAttribute('data-focused'), 'true');
  }, { scenario: 'en-pins', editState: sideloadBundledHelps });
});
