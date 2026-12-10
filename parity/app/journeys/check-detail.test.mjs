// The Check detail column with the keyboard and the mouse (tC4 #42 `e2e/check-keyboard.spec.ts`,
// #726 `e2e/item-navigation.spec.ts`, #737 the drag, #532 `e2e/check-returns-draft.spec.ts`),
// B5b's parts: the detail's Tab stops, the Academy drawer holding the focus, the target words as
// one stop with Shift+arrow selection, the marking row in the painted order, Previous and Next
// at the ends of the list and wrapping in a narrow window, a mark saved at once, and the check
// comment saved on Done and on leaving the check.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/check-detail.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, catalog, sleep, until, waitForCheck, withApp } from './kit.mjs';

const BIBLE = 'sample_burrito';

async function openTool(page, tool, locale = 'en') {
  await page.getByTestId(`project-${BIBLE}`).getByTestId('book-tile-TIT').click();
  await page.getByTestId('understand-unit-s1').waitFor();
  await page.getByRole('tab', { name: catalog(locale)['nav.check'], exact: true }).click();
  await page.getByTestId(`open-${tool}`).click();
  await page.getByTestId('check-progress').waitFor();
  await page.getByTestId('check-quote').waitFor();
}

const activeIs = (page, selector) => page.evaluate((sel) => document.activeElement?.matches(sel) ?? false, selector);
const testidOfFocus = (page) => page.evaluate(() => document.activeElement?.getAttribute('data-testid') ?? null);

/** The check shown now: its index in the list, the rail's selected row. */
const shownIndex = (page) => page.locator('[data-testid="check-list"] [aria-current="true"]').getAttribute('data-rail-index');

/** The open's scope, for a call the page itself makes. */
async function scopeOf(env) {
  const hello = await env.call('app/hello', {});
  return hello.sessions[0].at;
}

const list = (tool) => ({ tool, unit: { type: 'book', value: 'TIT' } });
const item = async (env, tool, index) => env.call('check/item', { at: await scopeOf(env), list: list(tool), index });

function switchingChecks(tool) {
  return async () => {
    await withApp(async ({ page, env }) => {
      await openTool(page, tool);
      await page.getByTestId('sort-byVerse').click();
      await page.locator('[data-testid="check-list"] [data-rail-index="0"]').click();
      await waitForCheck(page, 0);
      const ids = ['check-quote', 'compare-card', 'bookmark', 'comment-toggle', 'check-prev', 'check-next'];
      await page.evaluate((ids) => {
        const nodes = ids.map((id) => document.querySelector(`[data-testid="${id}"]`));
        if (nodes.some((node) => !node)) throw new Error('INV-CHECK-SWITCH-NO-FLICKER: the initial detail is incomplete');
        const removed = [];
        const observer = new MutationObserver((records) => {
          for (const record of records) for (const node of record.removedNodes) {
            nodes.forEach((original, i) => {
              if (node === original || node.contains(original)) removed.push(ids[i]);
            });
          }
        });
        observer.observe(document.body, { childList: true, subtree: true });
        window.checkSwitch = { nodes, removed, observer };
      }, ids);
      const stable = async () => assert.deepEqual(await page.evaluate((ids) => ({
        removed: window.checkSwitch.removed,
        same: ids.map((id, i) => window.checkSwitch.nodes[i] === document.querySelector(`[data-testid="${id}"]`)),
      }), ids), { removed: [], same: ids.map(() => true) }, 'INV-CHECK-SWITCH-NO-FLICKER: detail nodes must stay mounted');

      for (const [index, activate, focus] of [
        [1, () => page.getByTestId('check-next').press('Enter'), 'check-next'],
        [2, () => page.getByTestId('check-next').press('Space'), 'check-next'],
        [1, () => page.getByTestId('check-prev').press('Enter'), 'check-prev'],
        [3, () => page.locator('[data-testid="check-list"] [data-rail-index="3"]').click()],
        [null, async () => {
          // tW's grouped rail need not have list-index order.
          await page.locator('[data-testid="check-list"] [aria-current="true"]').press('ArrowDown');
        }],
        [null, () => page.locator('[data-testid="check-list"] [aria-current="true"]').press('ArrowUp')],
      ]) {
        let release;
        let requested;
        const pending = new Promise((resolve) => { requested = resolve; });
        const held = new Promise((resolve) => { release = resolve; });
        let continued;
        const done = new Promise((resolve) => { continued = resolve; });
        await page.route('**/api/v1/check/item', async (route) => {
          requested(route.request().postDataJSON().index);
          await held;
          await route.continue();
          continued();
        });
        const before = await page.getByTestId('check-quote').textContent();
        const compareBefore = await page.getByTestId('compare-card').textContent();
        const selectedBefore = await pressedWords(page);
        try {
          await activate();
          const requestedIndex = await pending;
          if (index !== null) assert.equal(requestedIndex, index);
          await stable();
          assert.equal(await page.getByTestId('check-quote').textContent(), before,
            'INV-CHECK-SWITCH-NO-FLICKER: keep the previous check until the read lands');
          assert.equal(await page.getByTestId('compare-card').textContent(), compareBefore,
            'INV-CHECK-SWITCH-NO-FLICKER: keep the previous comparison while reading');
          assert.deepEqual(await pressedWords(page), selectedBefore,
            'INV-CHECK-SWITCH-NO-FLICKER: keep the previous selected words while reading');
          assert.equal(await page.getByTestId('comment-toggle').isDisabled(), true);
          assert.equal(await page.getByTestId('bookmark').isDisabled(), true);
          const expected = await item(env, tool, requestedIndex);
          release();
          await waitForCheck(page, requestedIndex);
          assert.equal(await page.getByTestId('check-quote').textContent(), `“${expected.title}”`);
          assert.equal(await page.getByTestId('check-quote').evaluate((quote) =>
            quote.previousElementSibling.querySelector('span').textContent), expected.place.replace(/^TIT /, 'Titus '));
          assert.deepEqual(await page.locator('[data-words="target"] [data-testid^="tw-"]').allTextContents(), expected.target.words);
          assert.deepEqual(await page.locator('[data-words="target"] [data-selected="1"]').evaluateAll((words) =>
            words.map((word) => Number(word.dataset.testid.slice(3)))), expected.target.selected);
          if (expected.note.length) {
            const beginning = expected.note[0].spans.map((span) => span.text).join('').replace(/\s+/g, ' ').slice(0, 80);
            assert.ok((await page.getByTestId('check-note-text').textContent()).replace(/\s+/g, ' ').startsWith(beginning),
              'INV-CHECK-SWITCH-NO-FLICKER: the note must belong to the new check');
          } else {
            assert.equal(await page.getByTestId('check-note').count(), 0);
          }
          if (expected.article.title) assert.ok((await page.getByTestId('open-academy').textContent()).includes(expected.article.title));
          await stable();
          if (focus) assert.equal(await testidOfFocus(page), focus,
            'INV-CHECK-SWITCH-NO-FLICKER: keyboard navigation must keep button focus');
        } finally {
          release();
          await done;
          await page.unroute('**/api/v1/check/item');
        }
      }
      await page.evaluate(() => window.checkSwitch.observer.disconnect());
      if (process.env.TC4_EVIDENCE) await page.screenshot({ path: path.join(process.env.TC4_EVIDENCE, `switch-${tool}.png`) });
    }, { scenario: 'en-pins' });
  };
}

browserTest('switching_checks_updates_the_detail_in_place_without_unmounting', switchingChecks('translationNotes'));
browserTest('switching_checks_updates_the_detail_in_place_without_unmounting_translation_words', switchingChecks('translationWords'));

browserTest('a_newer_check_read_wins_while_the_previous_detail_stays_visible', async () => {
  await withApp(async ({ page, env, allow }) => {
    await openTool(page, 'translationNotes');
    await page.locator('[data-testid="check-list"] [data-rail-index="0"]').click();
    await waitForCheck(page, 0);
    const expected = await item(env, 'translationNotes', 2);
    const reads = new Map();
    await page.route('**/api/v1/check/item', async (route) => {
      const response = await route.fetch();
      let release;
      const held = new Promise((resolve) => { release = resolve; });
      let answered;
      const done = new Promise((resolve) => { answered = resolve; });
      reads.set(route.request().postDataJSON().index, { release, done });
      await held;
      await route.fulfill({ response });
      answered();
    });
    try {
      await page.getByTestId('check-next').press('Enter');
      await until('the first read is held', () => reads.has(1));
      await page.getByTestId('check-next').press('Enter');
      await until('Next steps past the pending check', () => reads.has(2));
      reads.get(2).release();
      await waitForCheck(page, 2);
      const oldResponse = page.waitForResponse((response) => response.url().endsWith('/check/item')
        && response.request().postDataJSON().index === 1);
      reads.get(1).release();
      await (await oldResponse).finished();
      // A browser round trip lets the old response's microtasks finish.
      await page.evaluate(() => new Promise(requestAnimationFrame));
      assert.equal(await page.getByTestId('check-quote').textContent(), `“${expected.title}”`,
        'INV-CHECK-SWITCH-NO-FLICKER: an older reply must not replace the newest check');
      assert.equal(await testidOfFocus(page), 'check-next');
    } finally {
      for (const read of reads.values()) read.release();
      await Promise.all([...reads.values()].map((read) => read.done));
      await page.unroute('**/api/v1/check/item');
    }
    allow(/Failed to load resource: the server responded with a status of 503/);
    await page.route('**/api/v1/check/item', (route) => route.fulfill({ status: 503, body: 'unavailable' }));
    await page.getByTestId('check-next').press('Enter');
    await page.getByTestId('check-error').waitFor();
    await page.unroute('**/api/v1/check/item');
    await page.locator('[data-testid="check-list"] [data-rail-index="0"]').click();
    await page.getByTestId('check-quote').waitFor();
    assert.equal(await page.getByTestId('check-error').count(), 0);
  }, { scenario: 'en-pins' });
});

/** Tab until `test` holds, at most `limit` presses; the stops passed, in order. */
async function tabTo(page, test, limit = 60, shift = false) {
  const stops = [];
  for (let n = 0; n < limit; n++) {
    await page.keyboard.press(shift ? 'Shift+Tab' : 'Tab');
    const id = await testidOfFocus(page);
    stops.push(id);
    if (test(id)) return stops;
  }
  throw new Error(`no stop matched in ${limit} Tab presses: ${stops}`);
}

async function boxesOf(row) {
  return row.locator('button').evaluateAll((buttons) => buttons.map((b) => {
    const r = b.getBoundingClientRect();
    return { x: r.x, y: r.y, right: r.right, bottom: r.bottom };
  }));
}

// #726: the marking row in the painted order, its geometry and look, and Tab following it.
for (const locale of ['en', 'ar']) {
  for (const tool of ['translationNotes', 'translationWords']) {
    browserTest(`item_navigation_${tool}_${locale}_marking_row_boundaries_tab_and_wrapping`, async () => {
      await withApp(async ({ page }) => {
        const c = catalog(locale);
        await openTool(page, tool, locale);
        const rtl = locale === 'ar';
        // The tW rail groups by word, so the DOM order is not the list's order.
        await page.locator('[data-testid="check-list"] [data-rail-index="0"]').click();
        await waitForCheck(page, 0);
        await until('Previous is off on the first check', () => page.getByTestId('check-prev').isDisabled());
        await page.getByTestId('check-next').click();
        await until('Next moves to the second check', async () => (await shownIndex(page)) === '1');
        await waitForCheck(page, 1);
        await until('Previous is on on the second check', () => page.getByTestId('check-prev').isEnabled());
        const ids = ['mark-valid', 'mark-invalid', 'mark-todo', 'history-toggle', 'check-prev', 'check-next'];
        const row = page.getByTestId('check-action-bar');
        assert.equal(await row.locator('button').count(), ids.length);
        assert.deepEqual(await row.locator('button').evaluateAll((b) => b.map((x) => x.getAttribute('data-testid'))), ids);
        const boxes = await boxesOf(row);
        for (let i = 1; i < boxes.length; i++) {
          assert.ok(Math.abs((boxes[i].y + boxes[i].bottom) / 2 - (boxes[0].y + boxes[0].bottom) / 2) < 1, 'one line');
          const gap = rtl ? boxes[i - 1].x - boxes[i].right : boxes[i].x - boxes[i - 1].right;
          assert.ok(gap >= 7.5, `a gap of ${gap}`);
        }
        const prevIdx = ids.indexOf('check-prev');
        const nextIdx = ids.indexOf('check-next');
        const navGap = rtl ? boxes[prevIdx].x - boxes[nextIdx].right : boxes[nextIdx].x - boxes[prevIdx].right;
        const splitGap = rtl ? boxes[prevIdx - 1].x - boxes[prevIdx].right : boxes[prevIdx].x - boxes[prevIdx - 1].right;
        assert.ok(Math.abs(navGap - 8) < 1, `Previous and Next are grouped with an 8 px gap (${navGap})`);
        assert.ok(splitGap > navGap, `decisions+History sit on inline-start and Previous+Next on inline-end (${splitGap})`);
        for (const [index, which] of [[prevIdx, 'prev'], [nextIdx, 'next']]) {
          const button = page.getByTestId(ids[index]);
          assert.equal(await button.getAttribute('title'), c[`check.${which}Item`]);
          const arrow = (which === 'prev') === rtl ? '→' : '←';
          assert.equal((await button.textContent()).trim(),
            which === 'prev' ? `${arrow} ${c['check.prevLabel']}` : `${c['check.nextLabel']} ${arrow}`);
          const look = await button.evaluate((el) => ({ height: getComputedStyle(el).height, radius: parseFloat(getComputedStyle(el).borderRadius) }));
          assert.equal(look.height, '30px');
          assert.ok(look.radius > 100, 'a pill');
        }
        // Tab follows the painted action bar from the first triage button through Next.
        await page.getByTestId(ids[0]).focus();
        for (const id of ids.slice(1)) {
          await page.keyboard.press('Tab');
          assert.equal(await testidOfFocus(page), id);
        }
        // The header holds Edit in Translate, never Previous or Next.
        assert.deepEqual(
          await page.getByTestId('check-item-counter').locator('..').locator('button').evaluateAll((b) => b.map((x) => x.getAttribute('data-testid'))),
          ['check-edit-draft'],
        );
        // C1: Bookmark and Comment sit at inline-end of the Your translation header as SVG icons.
        const headerPlacement = await page.getByTestId('compare-translation').evaluate((card) => {
          const marks = card.querySelector('[data-testid="check-marks"]');
          const header = marks?.parentElement;
          const overline = header?.firstElementChild;
          if (!marks || !overline) return null;
          const mr = marks.getBoundingClientRect();
          const or = overline.getBoundingClientRect();
          const ids = [...marks.querySelectorAll('button')].map((b) => b.getAttribute('data-testid'));
          const svgs = [...marks.querySelectorAll('button svg')].length;
          return { ids, svgs, text: marks.textContent, m: { x: mr.x, y: mr.y, right: mr.right, bottom: mr.bottom }, o: { x: or.x, y: or.y, right: or.right, bottom: or.bottom } };
        });
        assert.ok(headerPlacement, 'check-marks sits in the Your translation header');
        assert.deepEqual(headerPlacement.ids, ['bookmark', 'comment-toggle']);
        assert.equal(headerPlacement.svgs, 2, 'both header controls render inline SVG icons');
        assert.equal(headerPlacement.text.includes('✎'), false, 'Comment never uses a pencil glyph');
        const mMid = (headerPlacement.m.y + headerPlacement.m.bottom) / 2;
        const oMid = (headerPlacement.o.y + headerPlacement.o.bottom) / 2;
        assert.ok(Math.abs(mMid - oMid) < 4, 'header overline and icon marks share one row');
        if (rtl) assert.ok(headerPlacement.m.right <= headerPlacement.o.x + 1, 'RTL places marks at inline-end (left)');
        else assert.ok(headerPlacement.m.x >= headerPlacement.o.right - 1, 'LTR places marks at inline-end (right)');
        await page.getByTestId('check-prev').click();
        await until('Previous returns to the first check', async () => (await shownIndex(page)) === '0');
        await waitForCheck(page, 0);
        await until('Previous is off on the first check again', () => page.getByTestId('check-prev').isDisabled());
        const indices = await page.locator('[data-testid="check-list"] button[data-rail-index]').evaluateAll((b) => b.map((x) => Number(x.getAttribute('data-rail-index'))));
        const last = Math.max(...indices);
        await page.locator(`[data-testid="check-list"] [data-rail-index="${last}"]`).click();
        await waitForCheck(page, last);
        await until('Next is off on the last check', () => page.getByTestId('check-next').isDisabled());
        // In a narrow window the row wraps and nothing overlaps.
        await page.setViewportSize({ width: 620, height: 1100 });
        const wrapped = await boxesOf(row);
        assert.ok(new Set(wrapped.map((b) => Math.round((b.y + b.bottom) / 2))).size > 1, 'the row wraps');
        for (let i = 0; i < wrapped.length; i++) {
          for (let j = i + 1; j < wrapped.length; j++) {
            const a = wrapped[i]; const b = wrapped[j];
            assert.ok(a.right <= b.x || b.right <= a.x || a.bottom <= b.y || b.bottom <= a.y, `buttons ${i} and ${j} overlap`);
          }
        }
      }, { locale, scenario: 'en-pins' });
    });
  }
}

// #42: the detail column's Tab stops, the drawer, the words and the marks, with the keyboard alone.
browserTest('check_keyboard_detail_drawer_words_marks_and_comment', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationWords');
    // Move on until the check's verse is drafted with three words or more.
    await page.locator('[data-testid="check-list"] [aria-current="true"]').focus();
    for (let n = 0; n < 40; n++) {
      if (await page.locator('[data-testid="check-target"][data-drafted="1"] [data-testid="tw-2"]').count()) break;
      await page.keyboard.press('ArrowDown');
    }
    await page.getByTestId('tw-2').waitFor();
    // Tab leaves the list at once, straight into the detail pane.
    await page.keyboard.press('Tab');
    assert.ok(await page.evaluate(() => !!document.activeElement?.closest('main')), 'the focus is in the detail');

    // The Academy drawer holds the focus and returns it.
    if (!(await activeIs(page, '[data-testid="open-academy"]'))) await tabTo(page, (id) => id === 'open-academy');
    await page.keyboard.press('Enter');
    const drawer = page.getByTestId('academy-drawer');
    await drawer.waitFor();
    const inside = () => page.evaluate(() => !!document.activeElement?.closest('[data-testid="academy-drawer"]'));
    await until('the drawer takes the focus', inside);
    for (let n = 0; n < 4; n++) {
      await page.keyboard.press('Tab');
      assert.ok(await inside(), `Tab stop ${n + 1} stays in the drawer`);
    }
    await page.keyboard.press('Escape');
    await drawer.waitFor({ state: 'detached' });
    await until('the focus is back on Learn more', () => activeIs(page, '[data-testid="open-academy"]'));

    // The target words are one Tab stop; Shift+arrow selects by word.
    const stops = await tabTo(page, (id) => /^tw-\d+$/.test(id ?? ''));
    assert.equal(stops.at(-1), 'tw-0');
    const pressed = (i) => page.getByTestId(`tw-${i}`).getAttribute('aria-pressed');
    const w0 = (await page.getByTestId('tw-0').textContent()).trim();
    const w1 = (await page.getByTestId('tw-1').textContent()).trim();
    await page.keyboard.press('Shift+ArrowRight');
    assert.equal(await pressed(0), 'true');
    assert.equal(await pressed(1), 'false');
    await page.keyboard.press('Shift+ArrowRight');
    assert.equal(await pressed(1), 'true');
    assert.ok(await activeIs(page, '[data-testid="tw-2"]'), 'the caret moves on past the selection');
    await page.keyboard.press('Shift+ArrowLeft');
    assert.equal(await pressed(1), 'false');
    assert.equal(await pressed(0), 'true');
    await page.keyboard.press('Shift+ArrowRight');
    assert.equal(await pressed(1), 'true');
    // Space selects the focused word alone and clears it again: gaps stay possible.
    await page.keyboard.press(' ');
    assert.equal(await pressed(2), 'true');
    await page.keyboard.press(' ');
    assert.equal(await pressed(2), 'false');
    assert.equal(await pressed(1), 'true');

    // The line is one roving stop: Tab leaves it and Shift+Tab comes back to the word the caret is on.
    await page.keyboard.press('Tab');
    assert.equal(await activeIs(page, '[data-testid^="tw-"]'), false, 'Tab leaves the words');
    await page.keyboard.press('Shift+Tab');
    assert.ok(await activeIs(page, '[data-testid="tw-2"]'), 'Shift+Tab returns to the caret word');

    await page.keyboard.press('Tab');
    assert.equal(await testidOfFocus(page), 'check-clear-selection');

    // Next is off, and no Tab stop, while the selected words wait for a mark (#853).
    assert.equal(await page.getByTestId('check-next').isDisabled(), true);
    for (const id of ['mark-valid', 'mark-invalid', 'mark-todo']) {
      await page.keyboard.press('Tab');
      assert.equal(await testidOfFocus(page), id);
    }
    for (let n = 0; n < 2; n++) await page.keyboard.press('Shift+Tab');
    assert.ok(await activeIs(page, '[data-testid="mark-valid"]'));
    const index = Number(await shownIndex(page));
    await page.keyboard.press('Enter');
    await until('the mark puts Next back on', () => page.getByTestId('check-next').isEnabled());
    // The mark is saved at once: the server shows the two words, as the checker tapped them.
    const saved = await until('the mark is stored', async () => {
      const view = await item(env, 'translationWords', index);
      return view.decision.value.status === 'valid' ? view : null;
    });
    assert.deepEqual(saved.target.selected.map((i) => saved.target.words[i]), [w0, w1]);
    // The reads the mark brought changed the detail in place: the button keeps the focus, and
    // the words keep the selection.
    await until('the reads have landed', () => page.getByTestId('mark-valid').evaluate((b) => getComputedStyle(b).backgroundColor !== 'rgb(255, 255, 255)'));
    assert.ok(await activeIs(page, '[data-testid="mark-valid"]'), 'Mark valid keeps the focus after its reads');
    assert.equal(await pressed(1), 'true');

    // A comment in the Your translation header; opening it does not shift target words vertically,
    // Done returns focus to the button, and a 1-line clickable preview appears at the card's foot.
    const bookmark = page.getByTestId('bookmark');
    assert.equal(await bookmark.getAttribute('data-i'), 'quiet');
    assert.equal((await bookmark.textContent()).trim(), '', 'idle bookmark is icon-only');
    await bookmark.click();
    await until('active bookmark shows outline interaction and label', async () => (await bookmark.getAttribute('data-active')) === '1');
    assert.equal(await bookmark.getAttribute('data-i'), 'outline');
    assert.notEqual((await bookmark.textContent()).trim(), '', 'active bookmark shows a compact label');
    await bookmark.click();
    await until('bookmark returns to idle icon-only', async () => (await bookmark.getAttribute('data-active')) === '0');
    assert.equal(await bookmark.getAttribute('data-i'), 'quiet');

    const commentBtn = page.getByTestId('comment-toggle');
    assert.equal(await commentBtn.getAttribute('data-i'), 'quiet');
    assert.equal((await commentBtn.textContent()).trim(), '', 'idle comment button is icon-only');
    const wordOffset = async () => (await page.getByTestId('tw-0').boundingBox()).y - (await page.getByTestId('compare-translation').boundingBox()).y;
    const wordYBefore = await wordOffset();

    await tabTo(page, (id) => id === 'comment-toggle', 60, true);
    await page.keyboard.press('Enter');
    await page.getByTestId('comment-editor').waitFor();
    assert.equal(await commentBtn.getAttribute('data-i'), 'fill');
    assert.notEqual((await commentBtn.textContent()).trim(), '', 'open comment button shows label');
    const wordYOpen = await wordOffset();
    assert.ok(Math.abs(wordYOpen - wordYBefore) <= 1, `opening comment editor keeps target words still (${wordYBefore} -> ${wordYOpen})`);

    await tabTo(page, (id) => id === 'comment-text', 20);
    assert.equal(await testidOfFocus(page), 'comment-text');
    await page.keyboard.type('Checked with the keyboard.');
    await page.keyboard.press('Tab');
    assert.equal(await testidOfFocus(page), 'comment-done');
    await page.keyboard.press('Enter');
    await page.getByTestId('comment-editor').waitFor({ state: 'detached' });
    await until('the focus is back on the comment button', () => activeIs(page, '[data-testid="comment-toggle"]'));
    const preview = page.getByTestId('compare-translation').getByTestId('comment-preview');
    await preview.waitFor();
    assert.equal(await commentBtn.getAttribute('data-i'), 'outline');
    assert.notEqual((await commentBtn.textContent()).trim(), '', 'written comment button keeps label');
    assert.equal(await preview.getAttribute('data-i'), 'outline');
    const targetBox = await page.getByTestId('check-target').boundingBox();
    const previewBox = await preview.boundingBox();
    assert.ok(previewBox.y >= targetBox.y + targetBox.height - 1, 'comment preview sits below target words');
    const wordYAfter = await wordOffset();
    assert.ok(Math.abs(wordYAfter - wordYBefore) <= 1, `comment preview keeps target words still (${wordYBefore} -> ${wordYAfter})`);
    const previewLook = await preview.evaluate((btn) => {
      const snippet = btn.querySelector('[dir="auto"]');
      const s = snippet ? getComputedStyle(snippet) : null;
      return s ? { whiteSpace: s.whiteSpace, overflow: s.overflow, textOverflow: s.textOverflow } : null;
    });
    assert.deepEqual(previewLook, { whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' });
    assert.ok((await preview.textContent()).includes('Checked with the keyboard.'));

    await tabTo(page, (id) => id === 'comment-preview', 20);
    await page.keyboard.press('Enter');
    await page.getByTestId('comment-editor').waitFor();
    await until('opening from the preview moves focus to the comment box', () => activeIs(page, '[data-testid="comment-text"]'));
    await page.getByTestId('comment-done').click();
    await page.getByTestId('comment-editor').waitFor({ state: 'detached' });
    await until('Done returns focus to the comment button', () => activeIs(page, '[data-testid="comment-toggle"]'));

    // Check History keeps the 8 px gap under check-action-bar when opened.
    await page.getByTestId('history-toggle').click();
    await page.getByTestId('conflict-history-list').waitFor();
    const barBox = await page.getByTestId('check-action-bar').boundingBox();
    const barBottom = barBox.y + barBox.height;
    const histTop = (await page.getByTestId('conflict-history-list').boundingBox()).y;
    assert.ok(Math.abs((histTop - barBottom) - 8) <= 1, `History sits 8 px below the action bar (${histTop - barBottom})`);
    await page.getByTestId('history-toggle').click();
    await page.getByTestId('conflict-history-list').waitFor({ state: 'detached' });
    const commented = await until('the comment is stored', async () => {
      const view = await item(env, 'translationWords', index);
      return view.decision.value.comment ? view : null;
    });
    assert.equal(commented.decision.value.comment, 'Checked with the keyboard.');
    assert.equal(commented.decision.value.status, 'valid', 'the comment left the mark alone');
  }, { scenario: 'en-pins' });
});

// tC4 #737: a press on a word and a drag across others selects them whole; Mark valid saves them.
browserTest('a_drag_selects_whole_words_and_mark_valid_saves_them', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const box = async (i) => (await page.getByTestId(`tw-${i}`).boundingBox());
    const from = await box(1);
    const to = await box(3);
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 6 });
    await page.mouse.up();
    const pressedWords = () => page.locator('[data-testid^="tw-"][aria-pressed="true"]').evaluateAll((spans) => spans.map((s) => s.getAttribute('data-testid')));
    assert.deepEqual(await pressedWords(), ['tw-1', 'tw-2', 'tw-3']);
    // The click that ends a drag toggles nothing; the next click on a selected word clears it.
    await page.getByTestId('tw-2').click();
    assert.deepEqual(await pressedWords(), ['tw-1', 'tw-3']);
    await page.getByTestId('tw-2').click();
    const words = await Promise.all([1, 2, 3].map(async (i) => (await page.getByTestId(`tw-${i}`).textContent()).trim()));
    const index = Number(await shownIndex(page));
    await page.getByTestId('mark-valid').click();
    const saved = await until('the mark is stored', async () => {
      const view = await item(env, 'translationNotes', index);
      return view.decision.value.status === 'valid' ? view : null;
    });
    assert.deepEqual(saved.target.selected.map((i) => saved.target.words[i]), words);
    // Next before marking drops the selection (tC4's Q2).
    await page.getByTestId('check-next').click();
    await until('the next check shows', async () => Number(await shownIndex(page)) !== index);
    const next = Number(await shownIndex(page));
    await waitForCheck(page, next);
    assert.deepEqual(await pressedWords(), []);
  }, { scenario: 'en-pins' });
});

const pressedWords = (page) => page.locator('[data-testid^="tw-"][aria-pressed="true"]').evaluateAll((spans) => spans.map((s) => s.getAttribute('data-testid')));
const stored = (env, index) => item(env, 'translationNotes', index);
const storedAs = (env, index, status, selected) => until(`check ${index} is stored ${status} with words ${selected}`, async () => {
  const view = await stored(env, index);
  return view.decision.value.status === status && String(view.target.selected) === String(selected) ? view : null;
});
/** Next, then Previous: the check is read again from what is stored. */
async function awayAndBack(page, index) {
  await page.getByTestId('check-next').click();
  await until('the next check shows', async () => Number(await shownIndex(page)) !== index);
  await waitForCheck(page, index + 1);
  await page.getByTestId('check-prev').click();
  await until('the check shows again', async () => Number(await shownIndex(page)) === index);
  await waitForCheck(page, index);
}
/** The `check/decide` requests the page sends from now on. */
function decides(page) {
  const sent = [];
  page.on('request', (r) => { if (r.url().endsWith('/api/v1/check/decide')) sent.push(r.postDataJSON()); });
  return sent;
}

// #853: a mark stores the words on screen, as a save does. Changing the words afterwards makes
// the mark untrue, so the check goes back to no decision at once and the words stay on screen
// for the next mark. tC4 4.0 kept the mark with its old words and dropped the new ones on Next.
browserTest('a_changed_selection_takes_the_mark_away_until_the_check_is_marked_again', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    const row = page.locator(`[data-testid="check-list"] [data-rail-index="${index}"]`);
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await until('the rail counts it', async () => (await row.getAttribute('data-decided')) === '1');
    await page.getByTestId('tw-2').click();
    const unmarked = await storedAs(env, index, null, []);
    assert.equal(unmarked.decision.value.nothingToSelect, false);
    assert.equal(unmarked.decision.marker, null, 'the person\'s own writes are no conflict');
    await until('the rail no longer counts it', async () => (await row.getAttribute('data-decided')) === '0');
    assert.deepEqual(await pressedWords(page), ['tw-1', 'tw-2'], 'the words stay on screen');
    // Marking again stores the words now on screen, and they come back after going away.
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1, 2]);
    await awayAndBack(page, index);
    assert.deepEqual(await pressedWords(page), ['tw-1', 'tw-2']);
    // The same after Invalid, To do and "nothing to select". Mark invalid says the translation
    // fails the check, so it takes the selected words off the screen.
    for (const [button, status] of [['mark-invalid', 'invalid'], ['mark-todo', 'todo']]) {
      await page.getByTestId(button).click();
      await until(`stored ${status}`, async () => (await stored(env, index)).decision.value.status === status);
      assert.deepEqual(await pressedWords(page), []);
      await page.getByTestId('tw-3').click();
      await storedAs(env, index, null, []);
      await page.getByTestId('tw-3').click();
    }
    await page.getByTestId('mark-valid').click();
    await until('stored with nothing to select', async () => (await stored(env, index)).decision.value.nothingToSelect);
    await page.getByTestId('tw-3').click();
    await storedAs(env, index, null, []);
  }, { scenario: 'en-pins' });
});

browserTest('a_changed_selection_is_told_once_per_gesture', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', []);
    // A drag is one gesture: nothing is sent while the button is down, one unmark when it goes up.
    const sent = decides(page);
    const box = async (i) => page.getByTestId(`tw-${i}`).boundingBox();
    const from = await box(5);
    const to = await box(8);
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
    await sleep(200);
    assert.equal(sent.length, 0, 'nothing is sent while the button is down');
    await page.mouse.up();
    await storedAs(env, index, null, []);
    await sleep(200);
    assert.deepEqual(sent.map((d) => d.edit.type), ['unmark'], 'the drag is one unmark');
    assert.deepEqual(await pressedWords(page), ['tw-5', 'tw-6', 'tw-7', 'tw-8']);
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [5, 6, 7, 8]);
    // A drag over the same words, and a key that selects nothing new, change nothing: the
    // mark stays.
    const again = sent.length;
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
    await page.mouse.up();
    await page.keyboard.press('Shift+ArrowRight');
    assert.deepEqual(await pressedWords(page), ['tw-5', 'tw-6', 'tw-7', 'tw-8']);
    await sleep(300);
    assert.equal(sent.length, again, 'nothing is sent for the same words');
    assert.equal((await stored(env, index)).decision.value.status, 'valid');
    // The keyboard acts from the word the drag began on.
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Shift+ArrowLeft');
    await storedAs(env, index, null, []);
    await sleep(300);
    assert.equal(sent.length, again + 1, 'the key that selected a word is one unmark');
    assert.deepEqual(await pressedWords(page), ['tw-4', 'tw-5', 'tw-6', 'tw-7', 'tw-8']);
  }, { scenario: 'en-pins' });
});

// While a mark is being saved, nothing of the person's can cross it: the words, the three
// marks, Previous and Next are off until the answer is on screen. The reviews of #989 found an
// order of taps, marks and replies that showed the wrong words in every round; none can happen.
const lineSaving = (page) => page.getByTestId('check-target').getAttribute('data-saving');
const marksOff = (page) => Promise.all(['mark-valid', 'mark-invalid', 'mark-todo'].map((id) => page.getByTestId(id).isDisabled()));

browserTest('the_words_and_marks_are_off_while_a_mark_is_being_saved', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    const first = Number(await shownIndex(page));
    await page.getByTestId('check-next').click();
    await until('the next check is selected', async () => Number(await shownIndex(page)) !== first);
    const index = Number(await shownIndex(page));
    await waitForCheck(page, index);
    await page.getByTestId('tw-4').waitFor();
    const sent = decides(page);
    await page.getByTestId('tw-1').click();
    await storedAs(env, index, null, []);
    await until('the tap was answered', async () => sent.length === 1);
    await sleep(300);
    await slowDecides(page, 1500);
    await page.getByTestId('mark-valid').click();
    await until('the line is off', async () => (await lineSaving(page)) === '1');
    assert.deepEqual(await marksOff(page), [true, true, true]);
    assert.deepEqual(await navOff(page), [true, true]);
    // The bookmark is off too: the check's words refuse it while a mark is being saved, so a
    // press must not look taken.
    assert.equal(await page.getByTestId('bookmark').isDisabled(), true);
    // A tap on the line does nothing while the mark is on its way. (Forced: the line says it
    // is disabled, and an unforced click would wait for the save to end.)
    await page.getByTestId('tw-2').click({ force: true });
    assert.equal(await lineSaving(page), '1');
    assert.deepEqual(await pressedWords(page), ['tw-1']);
    await storedAs(env, index, 'valid', [1]);
    await until('the line is on again', async () => (await lineSaving(page)) === '0');
    assert.deepEqual(await marksOff(page), [false, false, false]);
    assert.deepEqual(await navOff(page), [false, false]);
    assert.equal(await page.getByTestId('bookmark').isDisabled(), false);
    assert.equal(sent.length, 2, 'the tap during the save sent nothing');
    // Taps follow each other freely: an unmark on its way holds nothing off.
    await page.getByTestId('tw-2').click();
    assert.equal(await lineSaving(page), '0');
    await page.getByTestId('tw-3').click();
    assert.deepEqual(await pressedWords(page), ['tw-1', 'tw-2', 'tw-3']);
    await storedAs(env, index, null, []);
  }, { scenario: 'en-pins' });
});

// #995: a mark that is not saved finds the person still on the check, with the notice and
// their words. Before, Next could be pressed while the save was on its way, and a failure
// after it showed nothing.
browserTest('a_mark_that_is_not_saved_keeps_the_person_on_the_check', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    const sent = decides(page);
    await page.getByTestId('tw-1').click();
    await storedAs(env, index, null, []);
    await until('the tap was answered', async () => sent.length === 1);
    await sleep(300);
    // The disk is full: the server refuses the save, and the page hears it a second later.
    const DISK_FULL = '{"type":"err","value":{"type":"notSaved","value":{"type":"disk","value":"full"}}}';
    await page.route('**/api/v1/check/decide', async (route) => {
      await sleep(1000);
      await route.fulfill({ status: 200, contentType: 'application/json', body: DISK_FULL });
    });
    await page.getByTestId('mark-valid').click();
    await until('Next is off while the mark is being saved', () => page.getByTestId('check-next').isDisabled());
    assert.equal(await lineSaving(page), '1');
    await page.getByText(/not saved/i).first().waitFor();
    assert.equal(Number(await shownIndex(page)), index, 'the person is still on the check');
    assert.equal(await lineSaving(page), '0');
    assert.deepEqual(await pressedWords(page), ['tw-1'], 'with the words they selected');
    assert.equal(await page.getByTestId('check-next').isDisabled(), true, 'and they hold the check again');
    assert.equal((await stored(env, index)).decision.value.status, null);
    // Marking again saves them.
    await page.unroute('**/api/v1/check/decide');
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await until('Next is on', async () => !(await page.getByTestId('check-next').isDisabled()));
    // A way out pressed while a mark is being saved waits for it, and stays when it fails,
    // also with no words of the person's on screen.
    await page.route('**/api/v1/check/decide', async (route) => {
      await sleep(1000);
      await route.fulfill({ status: 200, contentType: 'application/json', body: DISK_FULL });
    });
    await page.getByTestId('mark-invalid').click();
    await railRow(page, index + 1).click();
    await page.getByText(/not saved/i).first().waitFor();
    await sleep(500);
    assert.equal(Number(await shownIndex(page)), index, 'the row pressed during the save did not take the person away');
    assert.equal((await stored(env, index)).decision.value.status, 'valid');
    await page.unroute('**/api/v1/check/decide');
  }, { scenario: 'en-pins' });
});

// Words tapped on a check nobody decided are not a change of the project: nothing is recorded
// until a mark, and going on drops them (tC4's Q2).
browserTest('words_tapped_on_a_check_with_no_decision_record_nothing', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    const before = await stored(env, index);
    const sent = decides(page);
    await page.getByTestId('tw-1').click();
    await page.getByTestId('tw-2').click();
    await until('both taps were told', async () => sent.length === 2);
    await sleep(300);
    const after = await stored(env, index);
    assert.equal(after.decision.token, before.decision.token, 'no new version of the decision');
    assert.equal(after.decision.value.status, null);
    assert.deepEqual(await pressedWords(page), ['tw-1', 'tw-2']);
  }, { scenario: 'en-pins' });
});

// #853, the way out: words no mark saved hold Previous and Next off, and every other way out of
// the check asks first, so Next never drops them without a sign (tC4 4.0 dropped them).
const rebuilt = JSON.parse(fs.readFileSync(new URL('../../../crates/tc-ui/assets/i18n-rebuild/en.json', import.meta.url), 'utf8'));
const navOff = async (page) => [await page.getByTestId('check-prev').isDisabled(), await page.getByTestId('check-next').isDisabled()];
const question = (page) => page.getByRole('alertdialog');
const answer = (page, key) => question(page).getByRole('button', { name: rebuilt[key], exact: true }).click();
const railRow = (page, index) => page.locator(`[data-testid="check-list"] [data-rail-index="${index}"]`);

browserTest('previous_and_next_are_off_while_selected_words_are_not_saved', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    // The second check, so that Previous and Next both lead somewhere.
    const first = Number(await shownIndex(page));
    await page.getByTestId('check-next').click();
    await until('the next check is selected', async () => Number(await shownIndex(page)) !== first);
    const index = Number(await shownIndex(page));
    await waitForCheck(page, index);
    await page.getByTestId('tw-4').waitFor();
    assert.deepEqual(await navOff(page), [false, false]);
    await page.getByTestId('tw-1').click();
    await until('both are off', async () => String(await navOff(page)) === 'true,true');
    assert.equal(await page.getByTestId('check-next').getAttribute('title'), rebuilt['check.leave.markFirst'], 'the button says what frees it');
    // Unselecting the words frees them.
    await page.getByTestId('tw-1').click();
    await until('both are on', async () => String(await navOff(page)) === 'false,false');
    // A mark frees them once it is saved, and a tapped word holds them at the tap, with no
    // wait for the unmark's answer.
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await until('both are on', async () => String(await navOff(page)) === 'false,false');
    await slowDecides(page, 600);
    await page.getByTestId('tw-2').click();
    assert.deepEqual(await navOff(page), [true, true], 'off before the unmark is answered');
    await storedAs(env, index, null, []);
    await sleep(700);
    assert.deepEqual(await navOff(page), [true, true], 'still off once the check has no decision');
    // Mark invalid says the translation fails this check: no words translate it, so the
    // selected words leave the screen at the click, as the record stores none.
    await page.getByTestId('mark-invalid').click();
    await until('the words are off the screen', async () => String(await pressedWords(page)) === '');
    const invalid = await storedAs(env, index, 'invalid', []);
    await until('nothing holds the check once the mark is saved', async () => String(await navOff(page)) === 'false,false');
    assert.equal(invalid.decision.value.nothingToSelect, false);
    // A word tapped on the Invalid check takes that mark away and holds the check again.
    await page.getByTestId('tw-2').click();
    await storedAs(env, index, null, []);
    await until('both are off', async () => String(await navOff(page)) === 'true,true');
    // Mark To do changes only the status. The check has no words stored, so the screen shows
    // none after the click.
    await page.getByTestId('mark-todo').click();
    await until('the words are off the screen', async () => String(await pressedWords(page)) === '');
    await until('both are on', async () => String(await navOff(page)) === 'false,false');
    await storedAs(env, index, 'todo', []);
    await sleep(700);
    assert.deepEqual(await navOff(page), [false, false]);
    assert.deepEqual(await pressedWords(page), []);
  }, { scenario: 'en-pins' });
});

// A mark is the save: after it the screen shows the words the check has stored. Mark To do
// keeps the words a Mark valid stored, and shows no word that was never stored. tC4 4.0 left
// such words highlighted and dropped them on Next.
browserTest('mark_to_do_shows_the_words_the_check_has_stored', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    // To do on a valid check keeps its stored word, on disk and on screen.
    // The store answers before the screen redraws, so each screen read after a stored state
    // waits for it (the one-time reads failed in the merge queue on 2026-12-10).
    await page.getByTestId('mark-todo').click();
    await storedAs(env, index, 'todo', [1]);
    await until('the stored word is shown', async () => String(await pressedWords(page)) === 'tw-1');
    await until('Next is on', async () => (await navOff(page))[1] === false);
    // A second word takes the mark away, and the words with it: nothing is stored now.
    await page.getByTestId('tw-2').click();
    await storedAs(env, index, null, []);
    await until('both words are shown', async () => String(await pressedWords(page)) === 'tw-1,tw-2');
    await until('Next is off', async () => (await navOff(page))[1] === true);
    // To do now has no stored words to show.
    await page.getByTestId('mark-todo').click();
    await until('the words are off the screen', async () => String(await pressedWords(page)) === '');
    await storedAs(env, index, 'todo', []);
    await until('Next is on again', async () => (await navOff(page))[1] === false);
    await awayAndBack(page, index);
    assert.deepEqual(await pressedWords(page), []);
  }, { scenario: 'en-pins' });
});

browserTest('leaving_a_check_with_selected_words_not_saved_asks_first', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();
    const stays = async (how) => {
      await question(page).waitFor();
      assert.equal(Number(await shownIndex(page)), index, `${how}: the check stays while the person is asked`);
      await answer(page, 'check.leave.stay');
      await question(page).waitFor({ state: 'detached' });
      assert.equal(Number(await shownIndex(page)), index, `${how}: Stay keeps the check`);
      assert.deepEqual(await pressedWords(page), ['tw-1'], `${how}: Stay keeps the words`);
    };
    // A row of the rail, by the mouse and by the keys.
    await railRow(page, index + 1).click();
    await stays('a rail row');
    await railRow(page, index).focus();
    await page.keyboard.press('ArrowDown');
    await question(page).waitFor();
    await page.keyboard.press('Escape');
    await question(page).waitFor({ state: 'detached' });
    assert.equal(Number(await shownIndex(page)), index, 'Escape stays');
    assert.deepEqual(await pressedWords(page), ['tw-1']);
    // All checking tools, a mode tab, and the project switch.
    await page.getByTestId('check-back').click();
    await stays('All checking tools');
    await page.getByRole('tab', { name: catalog('en')['nav.draft'], exact: true }).click();
    await stays('a mode tab');
    await page.getByTitle(/Switch project/).click();
    await stays('the project switch');
    assert.equal((await stored(env, index)).decision.value.status, null);
    // Leave without them goes on, and the words are gone when the check shows again.
    await railRow(page, index + 1).click();
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await until('the next check shows', async () => Number(await shownIndex(page)) === index + 1);
    await waitForCheck(page, index + 1);
    await railRow(page, index).click();
    await until('the check shows again', async () => Number(await shownIndex(page)) === index);
    await waitForCheck(page, index);
    assert.deepEqual(await pressedWords(page), []);
    assert.equal(await question(page).count(), 0, 'no words, no question');
    // Discard on the way to All checking tools closes the tool.
    await page.getByTestId('tw-2').click();
    await page.getByTestId('check-back').click();
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await page.getByTestId('open-translationNotes').waitFor();
    // Discard on the way to a mode tab goes to that mode.
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('tw-4').waitFor();
    await page.getByTestId('tw-2').click();
    const translate = page.getByRole('tab', { name: catalog('en')['nav.draft'], exact: true });
    await translate.click();
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await until('Translate shows', async () => (await translate.getAttribute('aria-selected')) === 'true');
    assert.equal(await page.getByTestId('check-quote').count(), 0);
  }, { scenario: 'en-pins' });
});

// The finding of the #853 review: after *Restore this version* the screen showed the words
// tapped before it, not the restored ones.
browserTest('a_check_restored_from_history_shows_its_restored_words', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await page.getByTestId('tw-2').click();
    await storedAs(env, index, null, []);
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1, 2]);
    await page.getByTestId('check-history').getByTestId('history-toggle').click();
    const versions = page.getByTestId('check-history').getByTestId('history-version');
    await until('History lists the three versions', async () => (await versions.count()) >= 3);
    // Newest first: valid with two words, no decision, valid with one word.
    await versions.nth(2).getByTestId('history-restore').click();
    await page.getByTestId('history-restore-accept').click();
    await storedAs(env, index, 'valid', [1]);
    await until('the restored word shows alone', async () => String(await pressedWords(page)) === 'tw-1');
    assert.deepEqual(await navOff(page).then((off) => off[1]), false, 'Next is on: the words are the stored ones');
  }, { scenario: 'en-pins' });
});

// After *Restore this version* the words and the marks are off until the restored check is on
// screen: its answer, then its read. Reviews of #989 found four orders of a tap or a mark
// inside that wait that showed the wrong words; none can happen.
const offUntilARestoreShows = (slow) => async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await page.getByTestId('tw-2').click();
    await storedAs(env, index, null, []);
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1, 2]);
    await until('the line is on', async () => (await lineSaving(page)) === '0');
    await page.getByTestId('check-history').getByTestId('history-toggle').click();
    const versions = page.getByTestId('check-history').getByTestId('history-version');
    await until('History lists the three versions', async () => (await versions.count()) >= 3);
    // The server answers at once; the page hears it 2 s later.
    await page.route(slow, async (route) => {
      const response = await route.fetch();
      await sleep(2000);
      await route.fulfill({ response });
    });
    const sent = decides(page);
    await versions.nth(2).getByTestId('history-restore').click();
    await page.getByTestId('history-restore-accept').click();
    await until('the line is off', async () => (await lineSaving(page)) === '1');
    await storedAs(env, index, 'valid', [1]);
    assert.deepEqual(await marksOff(page), [true, true, true]);
    assert.equal(await page.getByTestId('check-next').isDisabled(), true);
    // A tap and a mark inside the wait do nothing.
    await page.getByTestId('tw-3').click({ force: true });
    await page.getByTestId('mark-todo').click({ force: true });
    assert.equal(await lineSaving(page), '1');
    // The bookmark and every Restore are off too: the check's words refuse them inside the
    // wait, so a press must not look taken.
    assert.equal(await page.getByTestId('bookmark').isDisabled(), true);
    const restores = page.getByTestId('check-history').getByTestId('history-restore');
    for (let i = 0; i < await restores.count(); i++) {
      assert.equal(await restores.nth(i).isDisabled(), true, `Restore ${i} is off inside the wait`);
    }
    await until('the restored word shows alone, and the line is on', async () => (await lineSaving(page)) === '0' && String(await pressedWords(page)) === 'tw-1');
    assert.deepEqual(await marksOff(page), [false, false, false]);
    assert.equal(await page.getByTestId('check-next').isDisabled(), false);
    assert.deepEqual(sent, [], 'nothing was sent inside the wait');
    await storedAs(env, index, 'valid', [1]);
  }, { scenario: 'en-pins' });
};
browserTest('the_words_and_marks_are_off_until_a_restore_is_answered', offUntilARestoreShows('**/api/v1/conflicts/restore'));
browserTest('the_words_and_marks_are_off_until_a_restores_read_lands', offUntilARestoreShows('**/api/v1/check/item'));

// Found by review of #989: a read that went out ahead of the page's own unmark showed the
// words the person had just unselected, and no later read took them off. A read waits for the
// writes already on their way.
browserTest('coming_back_before_a_queued_unmark_is_sent_shows_the_words_unselected', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [1]);
    await until('the line is on', async () => (await lineSaving(page)) === '0');
    // The unmark of the tap is answered 1.5 s late, and the person moves on before it.
    await slowDecides(page, 1500);
    await page.getByTestId('tw-1').click();
    await page.getByTestId('check-next').click();
    await until('the next check shows', async () => Number(await shownIndex(page)) !== index);
    await page.getByTestId('check-prev').click();
    await until('the check shows again', async () => Number(await shownIndex(page)) === index);
    await storedAs(env, index, null, []);
    await page.getByTestId('tw-4').waitFor();
    await sleep(2500);
    assert.deepEqual(await pressedWords(page), [], 'the word stays unselected');
    assert.equal((await navOff(page))[1], false, 'and Next is on: nothing waits for a mark');
  }, { scenario: 'en-pins' });
});

// A-10, Q-25: a comment being typed when the checker moves on is saved with the check it was
// typed on, never dropped (tC4 drops it) and never put on the next check.
browserTest('check_comment_saved_on_leaving_the_item', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    const first = Number(await shownIndex(page));
    await page.getByTestId('comment-toggle').click();
    await page.getByTestId('comment-text').fill('Ask the team about this one.');
    // No Done: the checker goes to the next check.
    await page.getByTestId('check-next').click();
    await until('the next check shows', async () => Number(await shownIndex(page)) !== first);
    await waitForCheck(page, first + 1);
    const left = await until('the comment is stored on the check it was typed on', async () => {
      const view = await item(env, 'translationNotes', first);
      return view.decision.value.comment ? view : null;
    });
    assert.equal(left.decision.value.comment, 'Ask the team about this one.');
    assert.equal((await item(env, 'translationNotes', first + 1)).decision.value.comment, null, 'not the next check');
    // The editor is closed on the next check; back on the first, the comment is written.
    assert.equal(await page.getByTestId('comment-editor').count(), 0);
    await page.getByTestId('check-prev').click();
    await until('the first check shows again', async () => Number(await shownIndex(page)) === first);
    await waitForCheck(page, first);
    await until('its comment button says written', async () => (await page.getByTestId('comment-toggle').getAttribute('data-written')) === '1');
    // A comment typed and saved with Done, then deleted, leaves none.
    await page.getByTestId('comment-toggle').click();
    assert.equal(await page.getByTestId('comment-text').inputValue(), 'Ask the team about this one.');
    await page.getByTestId('comment-delete').click();
    await page.getByTestId('comment-editor').waitFor({ state: 'detached' });
    await until('the comment is removed', async () => (await item(env, 'translationNotes', first)).decision.value.comment === null);
  }, { scenario: 'en-pins' });
});

// C4, A-10: while a check comment is typed, its text is on the server too (`editor/draft` into
// the project's `.tc/drafts.json`), so a crash or a power cut before Done cannot lose it; the
// next open offers it (tc-app `a_check_comment_typed_before_the_app_ended_is_offered_and_kept_
// beside_the_mark`). The save on Done clears the draft, so a saved comment is never offered.
browserTest('a_check_comment_being_typed_is_drafted_on_the_server_until_it_is_saved', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    const index = Number(await shownIndex(page));
    await page.getByTestId('mark-invalid').click();
    await until('the mark is stored', async () => (await item(env, 'translationNotes', index)).decision.value.status === 'invalid');
    const typed = 'Ask the team about the faith of the chosen people.';
    await page.getByTestId('comment-toggle').click();
    await page.getByTestId('comment-text').fill(typed);
    const draftFile = path.join(env.projectsDir, 'sample_burrito', '.tc', 'drafts.json');
    const drafted = () => fs.existsSync(draftFile) && JSON.parse(fs.readFileSync(draftFile, 'utf8')).some((d) => d.text === typed);
    await until('the comment being typed is drafted on the server', drafted, 5_000);
    assert.equal((await item(env, 'translationNotes', index)).decision.value.comment, null, 'a draft is not a save');
    await page.getByTestId('comment-done').click();
    const saved = await until('Done saves it', async () => {
      const view = await item(env, 'translationNotes', index);
      return view.decision.value.comment ? view : null;
    });
    assert.equal(saved.decision.value.comment, typed);
    assert.equal(saved.decision.value.status, 'invalid', 'the mark stays');
    assert.equal(saved.decision.marker, null, 'no conflict with the person themselves');
    await until('the saved comment leaves no draft', async () => !drafted());
  }, { scenario: 'en-pins' });
});

// C4, A-10, the other order: a comment typed first, then a mark or a bookmark. The mark saves no
// comment, so the comment's server draft stays, and it is drafted again over the mark's version,
// so a Keep after a crash continues from the mark instead of standing beside it as a conflict.
for (const button of ['mark-invalid', 'bookmark']) {
  browserTest(`a_check_comment_typed_before_${button.replace('-', '_')}_stays_drafted_on_the_server`, async () => {
    await withApp(async ({ page, env }) => {
      await openTool(page, 'translationNotes');
      const index = Number(await shownIndex(page));
      const typed = 'Ask the team about the faith of the chosen people.';
      await page.getByTestId('comment-toggle').click();
      await page.getByTestId('comment-text').fill(typed);
      const draftFile = path.join(env.projectsDir, BIBLE, '.tc', 'drafts.json');
      const drafted = () => (fs.existsSync(draftFile) ? JSON.parse(fs.readFileSync(draftFile, 'utf8')) : [])
        .find((d) => d.text === typed);
      const before = await until('the comment being typed is drafted on the server', drafted, 5_000);
      await page.getByTestId(button).click();
      await until('the mark is stored', async () => {
        const d = (await item(env, 'translationNotes', index)).decision.value;
        return button === 'bookmark' ? d.bookmarked : d.status === 'invalid';
      });
      const after = await until('the draft names the mark\'s version', () => {
        const d = drafted();
        return d && d.shown[0] !== before.shown[0] ? d : null;
      }, 5_000);
      // Past the draft file's next write: the mark did not take the unsaved comment's draft.
      await sleep(1_500);
      assert.deepEqual(drafted()?.shown, after.shown, 'the draft stays');
      assert.equal((await item(env, 'translationNotes', index)).decision.value.comment, null, 'a draft is not a save');
      await page.getByTestId('comment-done').click();
      const saved = await until('Done saves it', async () => {
        const view = await item(env, 'translationNotes', index);
        return view.decision.value.comment ? view : null;
      });
      assert.equal(saved.decision.value.comment, typed);
      assert.equal(saved.decision.marker, null, 'no conflict with the person themselves');
      await until('the saved comment leaves no draft', async () => !drafted());
    }, { scenario: 'en-pins' });
  });
}

/** Holds every `check/decide` reply back for `ms`, as a slow fsync does: the write is stored, the page hears late. */
const slowDecides = (page, ms) => page.route('**/api/v1/check/decide', async (route) => {
  const response = await route.fetch();
  await sleep(ms);
  await route.fulfill({ response });
});

// A comment and a mark are two writes of one decision: whichever order they come in and however
// slowly the disk answers, both are on the shown version and neither is a conflict with the
// person's own earlier write.
for (const [name, delay, order, leave] of [
  ['comment_typed_then_mark_then_done_keeps_both', 0, 'mark first', 'comment-done'],
  ['comment_typed_then_mark_then_next_keeps_both', 0, 'mark first', 'check-next'],
  ['comment_typed_then_mark_while_the_disk_is_slow_then_done_keeps_both', 200, 'mark first', 'comment-done'],
  ['comment_typed_then_mark_while_the_disk_is_slow_then_next_keeps_both', 200, 'mark first', 'check-next'],
  ['comment_done_then_mark_while_the_disk_is_slow_keeps_both', 200, 'comment first', 'comment-done'],
]) {
  browserTest(name, async () => {
    await withApp(async ({ page, env }) => {
      await openTool(page, 'translationNotes');
      const index = Number(await shownIndex(page));
      if (delay) await slowDecides(page, delay);
      await page.getByTestId('comment-toggle').click();
      await page.getByTestId('comment-text').fill('Ask the team.');
      if (order === 'mark first') {
        await page.getByTestId('mark-invalid').click();
        await page.getByTestId(leave).click();
      } else {
        await page.getByTestId(leave).click();
        await page.getByTestId('mark-invalid').click();
      }
      const both = await until('the mark and the comment are stored', async () => {
        const view = await item(env, 'translationNotes', index);
        return view.decision.value.status === 'invalid' && view.decision.value.comment ? view : null;
      });
      assert.equal(both.decision.value.comment, 'Ask the team.');
      // Let a late write land, then look again: the person's own two writes are no conflict.
      await sleep(delay * 3 + 300);
      const last = await item(env, 'translationNotes', index);
      assert.equal(last.decision.value.status, 'invalid');
      assert.equal(last.decision.value.comment, 'Ask the team.');
      assert.equal(last.decision.marker, null, 'no conflict with the person themselves');
    }, { scenario: 'en-pins' });
  });
}

// A reply that comes after the checker moved on is for the check it was sent for: the next check
// shows its own decision, and a mark on it is written over its own token.
browserTest('a_slow_comment_save_does_not_touch_the_check_moved_to', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    const first = Number(await shownIndex(page));
    await slowDecides(page, 200);
    await page.getByTestId('comment-toggle').click();
    await page.getByTestId('comment-text').fill('Ask the team.');
    await page.getByTestId('check-next').click();
    await until('the next check shows', async () => Number(await shownIndex(page)) !== first);
    await waitForCheck(page, first + 1);
    await until('the comment is stored on the first check', async () => (await item(env, 'translationNotes', first)).decision.value.comment);
    // The reply reaches the page; the check shown has not taken anything from it.
    await sleep(300);
    assert.equal(await page.getByTestId('comment-toggle').getAttribute('data-written'), '0', 'the next check has no comment');
    await page.getByTestId('mark-invalid').click();
    const second = await until('the mark is stored on the second check', async () => {
      const view = await item(env, 'translationNotes', first + 1);
      return view.decision.value.status === 'invalid' ? view : null;
    });
    assert.equal(second.decision.value.comment, null);
    const left = await item(env, 'translationNotes', first);
    assert.equal(left.decision.value.status, null, 'the first check holds only its comment');
    assert.equal(left.decision.value.comment, 'Ask the team.');
  }, { scenario: 'en-pins' });
});

// tC4 #532: a verse drafted or edited while the checker was away shows when they come back.
browserTest('check_shows_new_draft_after_switching_back', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-0').waitFor();
    const index = Number(await shownIndex(page));
    const before = await item(env, 'translationNotes', index);
    assert.equal((await page.getByTestId('tw-0').textContent()).trim(), before.target.words[0]);
    // To Understand, where the draft is not shown, and the verse changes as Translate's save does.
    await page.getByRole('tab', { name: catalog('en')['nav.understand'], exact: true }).click();
    await page.getByTestId('understand-unit-s1').waitFor();
    await env.call('editor/saveVerse', {
      at: await scopeOf(env),
      request: (await import('../env-rust.mjs')).newRequestId(),
      shown: before.target.verse,
      words: 'Nuevo borrador de este versículo.',
    });
    await page.getByRole('tab', { name: catalog('en')['nav.check'], exact: true }).click();
    await until('the new draft shows', async () => (await page.getByTestId('tw-0').textContent().catch(() => '')).trim() === 'Nuevo');
    assert.equal((await page.locator('[data-testid^="tw-"]').count()), 5);
  }, { scenario: 'en-pins' });
});

// tC4 #762 (`e2e/compare-card.spec.ts`, which renders 1 to 6 sources in a harness; the product
// shows two, or three with a simplified Bible, #996): as many source texts in a row as fit at 40ch each, all as wide as one another, a
// card alone in the last row as wide as the row, and "Your translation" a card of its own below.
// OLH-1 (owner ruling Q39, tC4 #840): the Greek row of the check card marks the check's quote,
// the words the server names, as the gateway row marks its rendering.
browserTest('the_greek_row_marks_the_quote_of_the_check', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    const index = Number(await shownIndex(page));
    const view = await item(env, 'translationNotes', index);
    const verse = view.sources.value.original.value.verse;
    const named = verse.lit.map((i) => verse.tokens[i]);
    assert.ok(named.length > 0, `the first note's quote is in its verse: ${JSON.stringify(view.sources)}`);
    const marks = page.getByTestId('orig-pane').getByTestId('orig-hl');
    await until('the Greek row marks the quote', async () => (await marks.count()) > 0);
    assert.deepEqual(await marks.allTextContents(), named);
    assert.ok((await page.getByTestId('ult-pane').getByTestId('ult-hl').count()) > 0, 'the gateway row is marked too');
  });
});

/** The compare card's boxes: the row of sources, the 40ch minimum in the row's own font (a
 * probe of that width, as tC4's harness has), each source card in order, and "Your translation". */
const compareBoxes = (page) => page.evaluate(() => {
  const box = (el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, bottom: r.bottom }; };
  const sources = document.querySelector('[data-testid="compare-sources"]');
  const probe = document.createElement('div');
  probe.style.cssText = 'flex: none; width: calc(40ch + 40px); height: 1px';
  sources.appendChild(probe);
  const min = probe.getBoundingClientRect().width;
  probe.remove();
  return {
    row: box(sources),
    min,
    cards: [...sources.children].map((el) => ({ id: el.getAttribute('data-testid'), ...box(el) })),
    yours: box(document.querySelector('[data-testid="compare-translation"]')),
  };
});

/** #762's width rules on the compare card as it is now, for however many sources it shows: as
 * many in a row as fit at 40ch, the cards of a row as wide as one another, a card alone in its
 * row as wide as the row. Answers the sources' test ids in order. */
async function assertCompareFits(page, label) {
  await page.evaluate(() => document.fonts.ready);
  const { row, min, cards, yours } = await compareBoxes(page);
  const GAP = 6;
  const fit = Math.max(1, Math.floor((row.width + GAP) / (min + GAP)));
  const columns = Math.min(cards.length, fit);
  const rows = [];
  for (const card of cards) {
    const last = rows.at(-1);
    if (last && Math.abs(last[0].y - card.y) < 1) last.push(card);
    else rows.push([card]);
  }
  assert.deepEqual(
    rows.map((r) => r.length),
    Array.from({ length: Math.ceil(cards.length / columns) }, (_, i) => Math.min(columns, cards.length - i * columns)),
    `${label}: ${columns} column(s) of ${cards.length} sources`,
  );
  for (const cardsOfRow of rows) {
    const width = (row.width - GAP * (cardsOfRow.length - 1)) / cardsOfRow.length;
    for (const c of cardsOfRow) {
      assert.ok(Math.abs(c.width - width) < 1, `${label}: ${c.id} is ${c.width}px wide in a row of ${cardsOfRow.length}`);
      assert.ok(c.width >= min - 1, `${label}: ${c.id} is not under 40ch`);
    }
  }
  // "Your translation" is a card of its own, 24 px below the sources, as wide as the row.
  assert.ok(Math.abs(yours.y - Math.max(...cards.map((c) => c.bottom)) - 24) < 1.5, `${label}: 24 px below the sources`);
  assert.ok(Math.abs(yours.width - row.width) < 1, `${label}: as wide as the row`);
  return cards.map((c) => c.id);
}

/** With TC4_EVIDENCE set to a folder, a screenshot of the compare card there (#996). */
async function evidence(page, name) {
  if (process.env.TC4_EVIDENCE) await page.getByTestId('compare-card').screenshot({ path: path.join(process.env.TC4_EVIDENCE, `${name}.png`) });
}

const SOURCES_WITH_SIMPLIFIED = ['orig-pane', 'ult-pane', 'simplified-pane'];
/** The name over a source card. */
const cardLabel = (page, id) => page.getByTestId(id).locator(':scope > :first-child').textContent();

// #996 (J4), the English suite: the simplified Bible of the language sets (the UST) is a source
// text of its own beside the Greek and the literal text, by #762's width rules, and the sources
// hold no control to add another text (#719).
browserTest('compare_card_columns_fit_the_width', async () => {
  await withApp(async ({ page }) => {
    await openTool(page, 'translationNotes');
    for (const [width, height] of [[900, 900], [1280, 800], [1600, 900], [1920, 900]]) {
      await page.setViewportSize({ width, height });
      assert.deepEqual(await assertCompareFits(page, `at ${width}px`), SOURCES_WITH_SIMPLIFIED);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
    // #1045: each card is named after its Bible alone, by the abbreviation in its metadata.
    assert.equal(await cardLabel(page, 'ult-pane'), 'ULT');
    assert.equal(await cardLabel(page, 'simplified-pane'), 'UST');
    assert.doesNotMatch(await page.getByTestId('compare-sources').textContent(), /Gateway/);
    assert.match(await page.getByTestId('simplified-pane-text').textContent(), /^I, Paul, /);
    assert.ok((await page.getByTestId('simplified-hl').count()) > 0, 'the simplified row marks the quote');
    assert.equal(await page.getByTestId('compare-sources').locator('button, a, input, select').count(), 0, 'the sources hold no control');
    await evidence(page, 'compare-card-en-ust');
  }, { scenario: 'en-pins' });
});

const RESOURCE_SLICES = path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', 'resources');
const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => fs.writeFileSync(file, JSON.stringify(value, null, 2));

/** Puts the Bible project of a built `en-pins` state on the Indonesian package (bahtraku): its
 * only source pane is the literal Bible (`id_glt` v105), and its primary set pins the simplified
 * Bible (`id_gst` v16), which is on the computer with `gst`. No `ust` or `gst` pane is pinned. The
 * fallback set stays the English suite, whose simplified Bible (`en_ust`) is on the computer.
 * With `literal`, the literal Bible's metadata gives those `identification` fields (its
 * `abbreviation`, its `name`) in place of its own. */
const indonesianPackage = ({ gst, literal = {} }) => (state) => {
  const records = path.join(state, 'client_settings', 'uw-tc4.json');
  const installed = readJson(records);
  /** The pin of a release slice; with `install`, the slice as a sideloaded burrito of Titus. */
  const slice = (repo, tag, install, identification = {}) => {
    const from = path.join(RESOURCE_SLICES, `${repo}@${tag}`);
    const metadata = readJson(path.join(from, 'metadata.json'));
    const pin = {
      repoPath: `git.door43.org/bahtraku/${repo}`,
      version: tag,
      sha: metadata.identification.primary.dcs[`bahtraku/${repo}`].revision,
      flavor: 'scripture/textTranslation',
    };
    if (install) {
      const to = path.join(state, 'repos', '_local_', '_sideloaded_', repo);
      fs.mkdirSync(path.join(to, 'ingredients'), { recursive: true });
      metadata.ingredients = { 'ingredients/TIT.usfm': metadata.ingredients['ingredients/TIT.usfm'] };
      Object.assign(metadata.identification, identification);
      writeJson(path.join(to, 'metadata.json'), metadata);
      fs.copyFileSync(path.join(from, 'TIT.usfm'), path.join(to, 'ingredients', 'TIT.usfm'));
      installed.installedResources[`_local_/_sideloaded_/${repo}`] = pin;
    }
    return pin;
  };
  const file = path.join(state, 'repos', '_local_', '_local_', BIBLE, 'ingredients', 'checking', 'resources.json');
  const pins = readJson(file);
  pins.languageSets.primary.gatewayLanguage = { languageId: 'id', owner: 'bahtraku' };
  pins.languageSets.primary.simplifiedText = slice('id_gst', 'v16', gst);
  pins.extraScripture = [{ id: 'glt', ...slice('id_glt', 'v105', true, literal) }];
  writeJson(file, pins);
  writeJson(records, installed);
};

// #996 (J4), the report: on the Indonesian package, with its simplified Bible (GST) on the
// computer, a check shows the GST verse as a source of its own beside the Greek and the literal
// Bible (GLT), above "Your translation", though the project pins no `gst` pane.
browserTest('a_check_shows_the_packages_simplified_bible_beside_the_literal_one', async () => {
  await withApp(async ({ page }) => {
    await openTool(page, 'translationNotes');
    await page.setViewportSize({ width: 1280, height: 800 });
    assert.deepEqual(await assertCompareFits(page, 'at 1280px'), SOURCES_WITH_SIMPLIFIED);
    assert.equal(await cardLabel(page, 'ult-pane'), 'GLT');
    assert.equal(await cardLabel(page, 'simplified-pane'), 'GST');
    assert.match(await page.getByTestId('simplified-pane-text').textContent(), /^Aku, Paulus, menulis surat ini kepadamu, Titus\./);
    const lit = (await page.getByTestId('simplified-hl').allTextContents()).join('').replace(/\s/g, '');
    assert.match(lit, /^Allahtelahmengutusaku/, 'the simplified row marks the quote');
    await evidence(page, 'compare-card-id-gst');
  }, { scenario: 'en-pins', editState: indonesianPackage({ gst: true }) });
});

// #996: when the package's simplified Bible has no text for the book, the compare card is as
// it was, the Greek and the literal Bible: the English UST of the fallback set, which is on the
// computer, is another package's text and gets no card.
browserTest('a_check_shows_no_simplified_bible_of_another_package', async () => {
  await withApp(async ({ page }) => {
    await openTool(page, 'translationNotes');
    await page.setViewportSize({ width: 1280, height: 800 });
    assert.deepEqual(await assertCompareFits(page, 'at 1280px'), ['orig-pane', 'ult-pane']);
    await evidence(page, 'compare-card-no-simplified');
  }, { scenario: 'en-pins', editState: indonesianPackage({ gst: false }) });
});

// #1045 (J2, J4): a package's Bible is named by its own metadata, not by the pane it fills
// (`glt`): its abbreviation on the Check card and Translate's tab, its full name over
// Understand's passage and under Translate's tabs. GLT, the old name, would fail each check.
browserTest('a_package_bible_is_named_by_its_metadata', async () => {
  await withApp(async ({ page }) => {
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
    await page.getByTestId('understand-unit-s1').waitFor();
    const passageName = page.getByTestId('understand-source-name');
    await until('the passage is named', async () => (await passageName.textContent()) === 'Texto Puente Literal');
    await page.getByRole('tab', { name: catalog('en')['nav.check'], exact: true }).click();
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-quote').waitFor();
    assert.equal(await cardLabel(page, 'ult-pane'), 'TPL');
    await page.getByRole('tab', { name: catalog('en')['nav.draft'], exact: true }).click();
    await page.getByTestId('source-name').waitFor();
    assert.deepEqual(await page.locator('[data-testid^="source-tab-"]').allTextContents(), ['TPL', 'Greek']);
    assert.equal(await page.getByTestId('source-name').textContent(), 'Texto Puente Literal · v105 · pinned');
  }, {
    scenario: 'en-pins',
    editState: indonesianPackage({ gst: true, literal: { abbreviation: { en: 'TPL' }, name: { en: 'Texto Puente Literal' } } }),
  });
});

// tC4 #614 (`ds-labels`): the drawer's close button, eyebrow and title come from the shown
// language's catalog, not from English literals in the design system's props.
browserTest('academy_drawer_close_label_is_in_the_shown_language', async () => {
  await withApp(async ({ page }) => {
    const c = catalog('ar');
    await openTool(page, 'translationNotes', 'ar');
    await page.getByTestId('open-academy').click();
    const drawer = page.getByTestId('academy-drawer');
    await drawer.waitFor();
    const close = drawer.getByRole('button').first();
    assert.equal(await close.getAttribute('title'), c['common.close']);
    assert.equal(await close.getAttribute('aria-label'), c['common.close']);
    const eyebrow = (await drawer.locator('span').first().textContent()).trim();
    assert.ok(eyebrow.startsWith(c['check.academyEyebrow'].split('{')[0].trim()), `the eyebrow is Arabic: ${eyebrow}`);
  }, { locale: 'ar', scenario: 'en-pins' });
});

// #757: clearing uses the same selection change as unselecting words individually.
for (const tool of ['translationNotes', 'translationWords']) {
  browserTest(`j4_clear_selection_leaves_no_word_selected_${tool}`, async () => {
    await withApp(async ({ page, env }) => {
      await openTool(page, tool);
      await page.getByTestId('tw-2').waitFor();
      const clear = page.getByRole('button', { name: 'Clear selection', exact: true });
      assert.equal(await clear.count(), 1, 'INV-CLEAR-LEAVES-NO-WORD-SELECTED: clear control exists');
      assert.equal(await clear.isDisabled(), true);
      for (const i of [0, 1, 2]) await page.getByTestId(`tw-${i}`).click();
      assert.equal(await clear.isEnabled(), true);
      assert.deepEqual(await pressedWords(page), ['tw-0', 'tw-1', 'tw-2']);
      const index = Number(await shownIndex(page));
      await clear.click();
      assert.equal(await page.locator('[data-testid^="tw-"][data-selected="1"]').count(), 0);
      assert.deepEqual(await pressedWords(page), []);
      assert.equal(await clear.isDisabled(), true);
      await page.getByTestId('mark-valid').click();
      await until('Mark valid stores nothing to select after clearing', async () => {
        const view = await item(env, tool, index);
        return view.decision.value.status === 'valid' && view.decision.value.nothingToSelect;
      });
      await awayAndBack(page, index);
      assert.deepEqual(await pressedWords(page), []);
      const indices = await page.locator('[data-testid="check-list"] [data-rail-index]').evaluateAll((rows) => rows.map((row) => Number(row.getAttribute('data-rail-index'))));
      let blank;
      for (const candidate of indices) {
        if ((await item(env, tool, candidate)).target.words.length === 0) {
          blank = candidate;
          break;
        }
      }
      assert.notEqual(blank, undefined, 'the fixture has an undrafted check');
      await page.locator(`[data-testid="check-list"] [data-rail-index="${blank}"]`).click();
      await waitForCheck(page, blank);
      assert.equal(await clear.count(), 1, 'Clear selection is present on an undrafted check too');
      assert.equal(await clear.isDisabled(), true);
    }, { scenario: 'en-pins' });
  });
}

browserTest('j4_clear_selection_on_a_marked_check_takes_the_mark_away', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-2').waitFor();
    const index = Number(await shownIndex(page));
    for (const i of [0, 1, 2]) await page.getByTestId(`tw-${i}`).click();
    await page.getByTestId('mark-valid').click();
    await storedAs(env, index, 'valid', [0, 1, 2]);
    const clear = page.getByRole('button', { name: 'Clear selection', exact: true });
    assert.equal(await clear.count(), 1, 'INV-CLEAR-LEAVES-NO-WORD-SELECTED: clear control exists');
    await until('the mark has settled', () => clear.isEnabled());
    const sent = decides(page);
    const told = page.waitForRequest((request) => request.url().endsWith('/api/v1/check/decide') && request.postDataJSON().edit.type === 'unmark');
    await clear.click();
    await told;
    await storedAs(env, index, null, []);
    assert.equal(sent.length, 1, 'INV-CLEAR-LEAVES-NO-WORD-SELECTED: one unmark');
    assert.equal(sent[0].edit.type, 'unmark');
    assert.deepEqual(await pressedWords(page), []);
    const row = page.locator(`[data-testid="check-list"] [data-rail-index="${index}"]`);
    await until('the rail no longer counts the check', async () => (await row.getAttribute('data-decided')) === '0');
    await page.getByTestId('check-history').getByTestId('history-toggle').click();
    const versions = page.getByTestId('check-history').getByTestId('history-version');
    await until('History keeps the earlier mark', async () => (await versions.count()) >= 2);
    await versions.nth(1).getByTestId('history-restore').click();
    await page.getByTestId('history-restore-accept').click();
    await storedAs(env, index, 'valid', [0, 1, 2]);
    await until('restoring the old mark brings its words back', async () => (await pressedWords(page)).length === 3);
  }, { scenario: 'en-pins' });
});

browserTest('j4_clear_selection_is_in_the_detail_tab_order_and_off_during_save', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-2').waitFor();
    await page.getByTestId('tw-0').click();
    const clear = page.getByRole('button', { name: 'Clear selection', exact: true });
    assert.equal(await clear.count(), 1, 'INV-CLEAR-LEAVES-NO-WORD-SELECTED: clear control exists');
    await page.getByTestId('tw-0').focus();
    await page.keyboard.press('Tab');
    assert.equal(await clear.evaluate((el) => el === document.activeElement), true);
    await page.keyboard.press('Enter');
    assert.deepEqual(await pressedWords(page), []);
    await page.getByTestId('tw-0').click();
    let release;
    const held = new Promise((resolve) => { release = resolve; });
    await page.route('**/api/v1/check/decide', async (route) => {
      await held;
      await route.continue();
    });
    const index = Number(await shownIndex(page));
    try {
      await page.getByTestId('mark-valid').click();
      await until('the words are off while saving', async () => (await lineSaving(page)) === '1');
      assert.equal(await clear.isDisabled(), true);
      await clear.click({ force: true });
      assert.deepEqual(await pressedWords(page), ['tw-0']);
    } finally {
      release();
    }
    await storedAs(env, index, 'valid', [0]);
    await until('Clear selection is on after saving', () => clear.isEnabled());
    await clear.click();
    await storedAs(env, index, null, []);
  }, { scenario: 'en-pins' });
});

// INV-CHECK-TAB-LEADS-TO-TOOLS (#854): the Check tab inside a tool asks Stay or Leave without
// them when words are unsaved (#853), and waits for a mark save in flight (#995).
browserTest('j4_the_check_tab_asks_about_unsaved_words_and_waits_for_a_mark_save', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const checkTab = page.getByTestId('mode-switch').getByRole('tab', { name: catalog('en')['nav.check'], exact: true });
    const index = Number(await shownIndex(page));
    await page.getByTestId('tw-1').click();

    await checkTab.click();
    await question(page).waitFor({ timeout: 5_000 }).catch(() => {
      throw new Error('INV-CHECK-TAB-LEADS-TO-TOOLS: Check tab with unsaved words asks Stay or Leave');
    });
    await answer(page, 'check.leave.stay');
    await question(page).waitFor({ state: 'detached' });
    assert.equal(Number(await shownIndex(page)), index, 'Stay keeps the check');
    assert.deepEqual(await pressedWords(page), ['tw-1'], 'Stay keeps the words');

    await checkTab.click();
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await page.getByTestId('open-translationNotes').waitFor({ timeout: 5_000 });

    // Reopen, start a mark save, press Check while saving: waits for the save, stays on failure.
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('tw-4').waitFor();
    let release;
    const held = new Promise((resolve) => { release = resolve; });
    const DISK_FULL = '{"type":"err","value":{"type":"notSaved","value":{"type":"disk","value":"full"}}}';
    await page.route('**/api/v1/check/decide', async (route) => {
      await held;
      await route.fulfill({ status: 200, contentType: 'application/json', body: DISK_FULL });
    });
    try {
      await page.getByTestId('mark-valid').click();
      await until('the mark save is in flight', async () => (await lineSaving(page)) === '1');
      await checkTab.click();
      assert.equal(await page.getByTestId('open-translationNotes').count(), 0, 'Check tab waits while a mark saves');
    } finally {
      release();
    }
    await page.getByText(/not saved/i).first().waitFor();
    assert.equal(await page.getByTestId('open-translationNotes').count(), 0, 'failed mark save keeps the person on the check');

    await page.unroute('**/api/v1/check/decide');
    const savedIndex = Number(await shownIndex(page));
    await page.getByTestId('mark-valid').click();
    await storedAs(env, savedIndex, 'valid', []);
    await checkTab.click();
    await page.getByTestId('open-translationNotes').waitFor({ timeout: 5_000 });
  }, { scenario: 'en-pins' });
});

browserTest('j4_edit_in_draft_opens_the_checks_chapter_and_keeps_the_tool_open', async () => {
  await withApp(async ({ page, env }) => {
    await openTool(page, 'translationNotes');
    await page.getByTestId('tw-4').waitFor();
    const index = Number(await shownIndex(page));
    const current = await item(env, 'translationNotes', index);
    const expectedChapter = current.place.split(' ').pop().split(':')[0];

    // Switch Translate away to another chapter so Edit in Translate must actually jump to the check's chapter.
    const draftTab = page.getByTestId('mode-switch').getByRole('tab', { name: catalog('en')['nav.draft'], exact: true });
    const checkTab = page.getByTestId('mode-switch').getByRole('tab', { name: catalog('en')['nav.check'], exact: true });
    const otherChapter = expectedChapter === '3' ? '2' : '3';
    await draftTab.click();
    await page.getByRole('button', { name: otherChapter, exact: true }).click();
    await page.getByRole('heading', { name: `Titus ${otherChapter}` }).waitFor({ timeout: 5_000 });
    await checkTab.click();
    await page.getByTestId('tw-4').waitFor({ timeout: 5_000 });

    // Unsaved words still ask Stay or Leave without them before jumping to Draft.
    await page.getByTestId('tw-1').click();
    await page.getByTestId('check-edit-draft').click();
    await question(page).waitFor();
    await answer(page, 'check.leave.stay');
    await question(page).waitFor({ state: 'detached' });
    assert.equal(Number(await shownIndex(page)), index);

    await page.getByTestId('check-edit-draft').click();
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await until('Draft tab is selected', async () => (await draftTab.getAttribute('aria-selected')) === 'true');
    await page.getByRole('heading', { name: `Titus ${expectedChapter}` }).waitFor({ timeout: 5_000 });

    // Returning to Check keeps the open checking tool session instead of showing the picker.
    await checkTab.click();
    await page.getByTestId('check-progress').waitFor({ timeout: 5_000 });
    assert.equal(await page.getByTestId('open-translationNotes').count(), 0);
  }, { scenario: 'en-pins' });
});

browserTest('j22_edit_in_draft_on_a_story_targets_title_and_scrolls_to_frame', async () => {
  await withApp(async ({ page, env }) => {
    const obsCard = page.getByTestId(`project-${env.projectId('_local_/_local_/sample_burrito_obs')}`);
    await obsCard.getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();

    const draftTab = page.getByTestId('mode-switch').getByRole('tab', { name: catalog('en')['nav.draft'], exact: true });
    const checkTab = page.getByTestId('mode-switch').getByRole('tab', { name: catalog('en')['nav.check'], exact: true });

    // Visit frame 5 in Draft so stale story_frame state would surface if frame 0 were dropped.
    await draftTab.click();
    await page.getByTestId('story-draft').waitFor();
    await page.getByTestId('frame-marker-5').click();
    await until('frame 5 is focused', async () => (await page.getByTestId('story-frame-5').getAttribute('data-focused')) === 'true');

    await checkTab.click();
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-session').waitFor();
    await page.getByTestId('check-quote').waitFor();

    // First note of Story 1 is on the story title (frame 0).
    await page.getByTestId('check-edit-draft').click();
    await page.getByTestId('story-draft').waitFor({ timeout: 5_000 });
    await until('title unit gets focus rather than stale frame 5', async () => (await page.getByTestId('story-title').getAttribute('data-focused')) === 'true');
    assert.equal(await page.getByTestId('story-frame-5').getAttribute('data-focused'), null);

    // Returning to Check keeps the session open; pick the last note (a later frame) and jump again.
    await checkTab.click();
    await page.getByTestId('check-progress').waitFor({ timeout: 5_000 });
    assert.equal(await page.getByTestId('open-translationNotes').count(), 0);

    const indices = await page.locator('[data-testid="check-list"] button[data-rail-index]').evaluateAll((b) => b.map((x) => Number(x.getAttribute('data-rail-index'))));
    const lastIndex = Math.max(...indices);
    await page.locator(`[data-testid="check-list"] [data-rail-index="${lastIndex}"]`).click();
    await waitForCheck(page, lastIndex);
    const placeText = (await page.getByTestId('check-item-counter').locator('..').locator('span').first().textContent()).trim();
    const frameNumber = Number(placeText.split(':').pop());
    assert.ok(frameNumber >= 10, `expected late frame in Story 1, got "${placeText}"`);

    await page.getByTestId('check-edit-draft').click();
    await page.getByTestId('story-draft').waitFor({ timeout: 5_000 });
    const targetRow = page.getByTestId(`story-frame-${frameNumber}`);
    await until(`frame ${frameNumber} gets focus`, async () => (await targetRow.getAttribute('data-focused')) === 'true');
    await until(`frame ${frameNumber} scrolls into view`, async () => targetRow.evaluate((el) => {
      const r = el.getBoundingClientRect();
      return r.top >= -1 && r.top < window.innerHeight;
    }));
  }, { scenario: 'en-pins' });
});
