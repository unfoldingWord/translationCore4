// #1052: when helps tab names do not fit one row, every tab shows its icon and only the
// selected tab shows its name, keeping all tabs in one row inside the panel from 280 px up.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/helps-tabs.test.mjs
import assert from 'node:assert/strict';
import { applyLanguage, browserTest, LOCALES, settled, until, withApp } from './kit.mjs';

const panel = (page) => page.getByTestId('helps-panel');

async function resize(page, width) {
  await panel(page).waitFor();
  const before = await panel(page).boundingBox();
  if (Math.round(before.width) === width) return;
  const divider = await page.getByTestId('helps-divider').boundingBox();
  const x = divider.x + divider.width / 2;
  const y = divider.y + 100;
  const direction = await panel(page).evaluate((el) => getComputedStyle(el).direction);
  const delta = direction === 'rtl' ? width - before.width : before.width - width;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + delta, y, { steps: 2 });
  await page.mouse.up();
  await until(`helps width ${width}`, async () => Math.round((await panel(page).boundingBox()).width) === width);
}

/** Measures the tablist and every tab inside the helps panel. */
async function tabMetrics(page) {
  await settled(page);
  return panel(page).evaluate((aside) => {
    const pane = aside.getBoundingClientRect();
    const list = aside.querySelector('[role="tablist"]');
    const listRect = list.getBoundingClientRect();
    const tabs = [...list.querySelectorAll('[role="tab"]')].map((tab) => {
      const box = tab.getBoundingClientRect();
      const text = tab.textContent.trim();
      const svg = tab.querySelector('svg') !== null;
      return {
        selected: tab.getAttribute('aria-selected') === 'true',
        ariaLabel: tab.getAttribute('aria-label') || '',
        text,
        svg,
        left: box.left,
        right: box.right,
        top: box.top,
        bottom: box.bottom,
        width: box.width,
        height: box.height,
      };
    });
    return {
      pane: { left: pane.left, right: pane.right, width: pane.width },
      list: { clientWidth: list.clientWidth, scrollWidth: list.scrollWidth, width: listRect.width },
      tabs,
    };
  });
}

function assertSingleRowAndForm(m, context) {
  assert.ok(m.tabs.length >= 3, `${context}: expected at least 3 tabs, got ${m.tabs.length}`);
  assert.ok(
    m.list.scrollWidth <= m.list.clientWidth,
    `INV-HELPS-TABS-REACHABLE (${context}): tablist overflows horizontally (${m.list.scrollWidth} > ${m.list.clientWidth})`,
  );
  const tops = m.tabs.map((t) => t.top);
  const bottoms = m.tabs.map((t) => t.bottom);
  assert.ok(
    Math.max(...tops) - Math.min(...tops) <= 1.5 && Math.max(...bottoms) - Math.min(...bottoms) <= 1.5,
    `INV-HELPS-TABS-REACHABLE (${context}): tabs wrapped onto multiple rows: tops=${JSON.stringify(tops)}`,
  );
  for (const [i, tab] of m.tabs.entries()) {
    assert.ok(tab.width > 0 && tab.height > 0, `INV-HELPS-TABS-REACHABLE (${context}): tab ${i} is not visible`);
    assert.ok(
      tab.left >= m.pane.left - 0.5 && tab.right <= m.pane.right + 0.5,
      `INV-HELPS-TABS-REACHABLE (${context}): tab ${i} extends outside panel (${tab.left}..${tab.right} vs ${m.pane.left}..${m.pane.right})`,
    );
  }
  const allIcons = m.tabs.every((t) => t.svg);
  const noIcons = m.tabs.every((t) => !t.svg);
  assert.ok(allIcons || noIcons, `INV-HELPS-TABS-REACHABLE (${context}): mixed icon and non-icon tabs`);
  const selected = m.tabs.filter((t) => t.selected);
  assert.equal(selected.length, 1, `${context}: expected exactly one selected tab`);
  assert.ok(selected[0].text.length > 0, `INV-SWITCHER-SHOWS-THE-CURRENT-NAME (${context}): selected tab has no visible name`);
  if (allIcons) {
    for (const [i, tab] of m.tabs.entries()) {
      if (!tab.selected) {
        assert.equal(tab.text, '', `${context}: unselected icon tab ${i} must not show text`);
        assert.ok(tab.ariaLabel.length > 0, `INV-SWITCHER-NAMES-ITS-OPTIONS (${context}): unselected icon tab ${i} lacks aria-label`);
      }
    }
  }
}

async function checkTabsAtWidths(page, context, widths, clickMode) {
  await panel(page).getByRole('tab').first().waitFor();
  for (const width of widths) {
    await resize(page, width);
    const initial = await tabMetrics(page);
    assertSingleRowAndForm(initial, `${context} @ ${width}px`);
    if (clickMode === 'none') continue;
    const count = initial.tabs.length;
    const indices = clickMode === 'all' ? [...Array(count).keys()].slice(1) : [count - 1];
    for (const i of indices) {
      await panel(page).getByRole('tab').nth(i).click();
      const after = await tabMetrics(page);
      assertSingleRowAndForm(after, `${context} @ ${width}px tab ${i}`);
      assert.equal(after.tabs[i].selected, true, `${context} @ ${width}px: tab ${i} became selected`);
    }
    await panel(page).getByRole('tab').first().click();
  }
}

async function openMode(page, modeIndex, readySelector) {
  await page.getByTestId('mode-switch').getByRole('tab').nth(modeIndex).click();
  await page.locator(readySelector).first().waitFor();
}

browserTest('inv_helps_tabs_reachable', async () => {
  await withApp(async ({ page }) => {
    // Bible: all 10 languages in Understand and Translate at 340 px and 280 px.
    await page.getByTestId('project-sample_burrito').getByTestId('book-tile-TIT').click();
    await page.getByTestId('helps-note').first().waitFor();
    for (const loc of LOCALES) {
      if (loc.id !== 'en') await applyLanguage(page, loc.id);
      const clickMode = ['en', 'ru', 'ar'].includes(loc.id) ? 'all' : 'last';
      await openMode(page, 0, '[data-testid="understand"]');
      await checkTabsAtWidths(page, `${loc.id} bible understand`, [340, 280], clickMode);
      await openMode(page, 1, '[data-testid="draft-target-text"]');
      await checkTabsAtWidths(page, `${loc.id} bible translate`, [280, 340], clickMode);
    }
  }, { scenario: 'en-pins' });
});

browserTest('inv_helps_tabs_reachable_story', async () => {
  await withApp(async ({ page, env }) => {
    const storyProjectId = env.projectId('_local_/_local_/sample_burrito_obs');
    // Story: all 10 languages in Understand and Translate at 340 px and 280 px.
    await page.getByTestId(`project-${storyProjectId}`).getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();
    await page.getByTestId('helps-note').first().waitFor();
    for (const loc of LOCALES) {
      if (loc.id !== 'en') await applyLanguage(page, loc.id);
      const clickMode = ['en', 'ru', 'ar'].includes(loc.id) ? 'all' : 'none';
      await openMode(page, 0, '[data-testid="story-understand"]');
      await checkTabsAtWidths(page, `${loc.id} story understand`, [340, 280], clickMode);
      await openMode(page, 1, '[data-testid="story-draft"]');
      await checkTabsAtWidths(page, `${loc.id} story translate`, [280, 340], clickMode);
    }
  }, { scenario: 'en-pins' });
});

browserTest('helps_tabs_drag_steady_tooltips_and_rtl_arrows', async () => {
  // LTR: form switching, tooltips on hover and focus, steady drag without flicker, arrow keys.
  await withApp(async ({ page }) => {
    await page.getByTestId('project-sample_burrito').getByTestId('book-tile-TIT').click();
    await page.getByTestId('helps-note').first().waitFor();
    await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate', exact: true }).click();
    await page.getByRole('button', { name: 'Draft section 1–3', exact: true }).waitFor();

    const defaultM = await tabMetrics(page);
    assertSingleRowAndForm(defaultM, 'en translate 340px');

    await resize(page, 400);
    const wideM = await tabMetrics(page);
    assertSingleRowAndForm(wideM, 'en translate 400px');
    assert.equal(wideM.tabs.every((t) => !t.svg), true, 'at 400 px English Translate fits names');

    await resize(page, 280);
    const narrowM = await tabMetrics(page);
    assertSingleRowAndForm(narrowM, 'en translate 280px');
    assert.equal(narrowM.tabs.every((t) => t.svg), true, 'at 280 px English Translate shows icons');

    // Hover and keyboard focus on an unselected icon tab both show its tooltip.
    const wordsTab = panel(page).getByRole('tab', { name: 'Words', exact: true });
    await wordsTab.hover();
    await until('hover tooltip shows Words', async () => {
      const tip = page.locator('[role="tooltip"]');
      return (await tip.count()) > 0 && (await tip.first().textContent()).trim() === 'Words';
    });
    await page.mouse.move(1, 1);
    await until('hover tooltip closes', async () => (await page.locator('[role="tooltip"]').count()) === 0);

    await wordsTab.focus();
    await until('focus tooltip shows Words', async () => {
      const tip = page.locator('[role="tooltip"]');
      return (await tip.count()) > 0 && (await tip.first().textContent()).trim() === 'Words';
    });

    // Keyboard navigation from Notes across icon tabs.
    const notesTab = panel(page).getByRole('tab').first();
    await notesTab.focus();
    await page.keyboard.press('ArrowRight');
    await until('ArrowRight moves to Words', async () => (await tabMetrics(page)).tabs[1].selected);
    await page.keyboard.press('End');
    await until('End moves to Comments', async () => (await tabMetrics(page)).tabs[4].selected);
    await page.keyboard.press('Home');
    await until('Home moves to Notes', async () => (await tabMetrics(page)).tabs[0].selected);
    await page.keyboard.press('ArrowLeft');
    await until('ArrowLeft wraps to Comments', async () => (await tabMetrics(page)).tabs[4].selected);
    await page.keyboard.press('Home');

    // Continuous drag across the threshold (280 -> 440 -> 280) flips once each way, no flicker.
    const divider = await page.getByTestId('helps-divider').boundingBox();
    const startX = divider.x + divider.width / 2;
    const y = divider.y + 100;
    await page.mouse.move(startX, y);
    await page.mouse.down();
    const formsUp = [];
    for (let dx = 0; dx <= 160; dx += 20) {
      await page.mouse.move(startX - dx, y);
      await settled(page);
      const isIcons = (await tabMetrics(page)).tabs[0].svg;
      if (formsUp.at(-1) !== isIcons) formsUp.push(isIcons);
    }
    const formsDown = [];
    for (let dx = 160; dx >= 0; dx -= 20) {
      await page.mouse.move(startX - dx, y);
      await settled(page);
      const isIcons = (await tabMetrics(page)).tabs[0].svg;
      if (formsDown.at(-1) !== isIcons) formsDown.push(isIcons);
    }
    await page.mouse.up();
    assert.deepEqual(formsUp, [true, false], 'dragging wider switches Icons -> Names once');
    assert.deepEqual(formsDown, [false, true], 'dragging narrower switches Names -> Icons once');

    // RTL (Arabic) in the same session: visual tab order and arrow keys run right to left.
    await applyLanguage(page, 'ar');
    await resize(page, 280);
    const m = await tabMetrics(page);
    assertSingleRowAndForm(m, 'ar translate 280px');
    assert.ok(m.tabs[0].left > m.tabs[1].left, 'in Arabic, tab 0 sits to the right of tab 1');

    const first = panel(page).getByRole('tab').first();
    await first.focus();
    await page.keyboard.press('ArrowLeft');
    await until('ArrowLeft in RTL advances to tab 1', async () => (await tabMetrics(page)).tabs[1].selected);
    await page.keyboard.press('ArrowRight');
    await until('ArrowRight in RTL returns to tab 0', async () => (await tabMetrics(page)).tabs[0].selected);
  }, { scenario: 'en-pins' });
});
