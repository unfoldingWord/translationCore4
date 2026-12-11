// #1052 (J16): every helps tab stays in one row inside the panel, at the default width and at the
// narrowest, in every app language, on Understand and Translate, for a Bible and a story. When
// the names do not fit, the tabs show icons; the current tab keeps its name.
//
// With TC4_EVIDENCE set to a folder, each test also writes the form and widths it measured.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_UI_HOOKS=target/tc-ui-app-hooks \
//     node --test parity/app/journeys/helps-tabs.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { LOCALES, browserTest, catalog, settled, until, withApp } from './kit.mjs';

const OBS = 'sample_burrito_obs';
const panel = (page) => page.getByTestId('helps-panel');
const tablist = (page) => panel(page).getByRole('tablist').first();

async function resize(page, width) {
  // A mode change draws the panel anew: read both boxes from the panel now on the page.
  let before;
  let divider;
  await until('the panel and its divider are drawn', async () => {
    before = await panel(page).boundingBox();
    divider = await page.getByTestId('helps-divider').boundingBox();
    return Boolean(before && divider);
  });
  const x = divider.x + divider.width / 2;
  const y = divider.y + 100;
  const direction = await panel(page).evaluate((el) => getComputedStyle(el).direction);
  const delta = direction === 'rtl' ? width - before.width : before.width - width;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + delta, y, { steps: 4 });
  await page.mouse.up();
  await until(`helps width ${width}`, async () => Math.round((await panel(page).boundingBox()).width) === width);
  await settled(page);
}

/** The row as drawn: its edges and each tab's box, text and hidden name. */
const row = (page) => tablist(page).evaluate((list) => {
  const r = list.getBoundingClientRect();
  const tabs = [...list.querySelectorAll('[role="tab"]')].map((t) => {
    const b = t.getBoundingClientRect();
    const name = t.querySelector('[data-name]');
    return {
      left: b.left, right: b.right, top: b.top, text: t.innerText.trim(), aria: t.getAttribute('aria-label'), selected: t.getAttribute('aria-selected') === 'true',
      cut: Boolean(name && name.scrollWidth > name.clientWidth),
    };
  });
  return { left: r.left, right: r.right, tabs };
});

/** INV-HELPS-TABS-REACHABLE, INV-SWITCHER-NAMES-ITS-OPTIONS, INV-SWITCHER-SHOWS-THE-CURRENT-NAME:
 * one row inside the panel, in one form. Returns the form. */
function checkRow(r, where) {
  for (const t of r.tabs) {
    assert.ok(t.left >= r.left - 0.5 && t.right <= r.right + 0.5, `${where}: "${t.text || t.aria}" is inside the row (${t.left}–${t.right} in ${r.left}–${r.right})`);
    assert.ok(Math.abs(t.top - r.tabs[0].top) < 1, `${where}: "${t.text || t.aria}" is in the first row`);
  }
  // A tab drawn over its neighbour hides part of it from the mouse.
  const byLeft = [...r.tabs].sort((a, b) => a.left - b.left);
  for (let i = 1; i < byLeft.length; i += 1) {
    assert.ok(byLeft[i].left >= byLeft[i - 1].right - 0.5, `${where}: "${byLeft[i - 1].text || byLeft[i - 1].aria}" does not cover "${byLeft[i].text || byLeft[i].aria}"`);
  }
  const current = r.tabs.filter((t) => t.selected);
  assert.equal(current.length, 1, `${where}: one current tab`);
  assert.ok(current[0].text, `${where}: the current tab shows its name`);
  const names = r.tabs.every((t) => t.text && !t.aria);
  const icons = r.tabs.every((t) => (t.selected ? t.text : !t.text && t.aria));
  assert.ok(names || icons, `${where}: every tab shows its name, or every other tab its icon with its name for screen readers: ${JSON.stringify(r.tabs)}`);
  return names ? 'names' : 'icons';
}

async function toMode(page, mode) {
  const tab = page.getByTestId('mode-switch').getByRole('tab').nth(mode);
  await tab.click();
  await until(`mode ${mode} is current`, async () => (await tab.getAttribute('aria-selected')) === 'true');
  await tablist(page).waitFor();
}

async function openBible(page) {
  await page.getByTestId('project-sample_burrito').getByTestId('book-tile-TIT').click();
  await page.getByTestId('helps-note').first().waitFor();
}

async function openStory(page, env) {
  await page.getByTestId(`project-${env.projectId(`_local_/_local_/${OBS}`)}`).getByTestId('story-tile-1').click();
  await page.getByTestId('story-understand').waitFor();
  await page.getByTestId('helps-note').first().waitFor();
}

for (const { id: locale } of LOCALES) {
  for (const project of ['bible', 'story']) {
    browserTest(`inv_helps_tabs_reachable_${locale}_${project}`, async () => {
      const records = [];
      await withApp(async ({ page, env }) => {
        await (project === 'bible' ? openBible(page) : openStory(page, env));
        // The mode switch reads Understand, Translate, Check in every language.
        for (const mode of [0, 1]) {
          await toMode(page, mode);
          for (const width of [340, 280]) {
            await resize(page, width);
            const count = await tablist(page).getByRole('tab').count();
            for (let i = 0; i < count; i += 1) {
              await tablist(page).getByRole('tab').nth(i).click();
              await until(`tab ${i} is current`, async () => (await tablist(page).getByRole('tab').nth(i).getAttribute('aria-selected')) === 'true');
              await settled(page);
              const where = `${locale} ${project} mode ${mode} ${width}px tab ${i}`;
              const r = await row(page);
              records.push({ where, form: checkRow(r, where), row: r.right - r.left, used: Math.max(...r.tabs.map((t) => t.right)) - Math.min(...r.tabs.map((t) => t.left)) });
            }
          }
        }
      }, { scenario: 'en-pins', locale }).finally(() => {
        if (process.env.TC4_EVIDENCE) fs.writeFileSync(path.join(process.env.TC4_EVIDENCE, `${locale}-${project}.json`), `${JSON.stringify(records, null, 2)}\n`);
      });
    }, { timeout: 240_000 });
  }
}

browserTest('helps_tab_names_come_back_when_the_panel_is_dragged_wider', async () => {
  await withApp(async ({ page }) => {
    await openBible(page);
    await toMode(page, 1);
    await resize(page, 280);
    assert.equal(checkRow(await row(page), 'en 280px'), 'icons');
    await resize(page, 480);
    assert.equal(checkRow(await row(page), 'en 480px'), 'names');
    await resize(page, 280);
    assert.equal(checkRow(await row(page), 'en 280px again'), 'icons');
  }, { scenario: 'en-pins' });
});

browserTest('an_icon_tab_shows_its_name_on_hover_and_the_focused_tab_shows_it_as_text', async () => {
  await withApp(async ({ page }) => {
    await openBible(page);
    await toMode(page, 1);
    await resize(page, 280);
    const words = tablist(page).getByRole('tab', { name: 'Words', exact: true });
    await words.hover();
    await until('the tooltip names Words', async () => (await page.getByRole('tooltip').allTextContents()).includes('Words'));
    await tablist(page).getByRole('tab', { selected: true }).focus();
    await page.keyboard.press('ArrowRight');
    await until('Words is current', async () => (await words.getAttribute('aria-selected')) === 'true');
    const questions = tablist(page).getByRole('tab', { name: 'Questions', exact: true });
    await page.keyboard.press('ArrowRight');
    // The arrows move the selection with the focus, so the focused tab is the current one and
    // shows its name as text.
    await until('Questions has the focus', async () => questions.evaluate((el) => el === document.activeElement));
    assert.equal((await questions.innerText()).trim(), 'Questions');
  }, { scenario: 'en-pins' });
});

browserTest('in_arabic_the_helps_tabs_run_right_to_left_and_left_moves_to_the_next', async () => {
  await withApp(async ({ page }) => {
    await openBible(page);
    await toMode(page, 1);
    await resize(page, 280);
    const r = await row(page);
    assert.ok(r.tabs[0].left > r.tabs[1].left, 'the first tab is on the right');
    await tablist(page).getByRole('tab').nth(0).click();
    await page.keyboard.press('ArrowLeft');
    await until('the second tab is current', async () => (await tablist(page).getByRole('tab').nth(1).getAttribute('aria-selected')) === 'true');
    await page.keyboard.press('ArrowRight');
    await until('the first tab is current again', async () => (await tablist(page).getByRole('tab').nth(0).getAttribute('aria-selected')) === 'true');
  }, { scenario: 'en-pins', locale: 'ar' });
});

// Owner, 2026-12-11: when the icons and the current tab's name still do not fit, the name is cut
// with "…"; its whole name stays its accessible name and tooltip. Six tabs (the test build's
// stand-in for BT Servant until #1116), 280 px, the five languages whose rows would not fit.
for (const locale of ['fr', 'ru', 'es-419', 'pt-BR', 'id']) {
  browserTest(`six_helps_tabs_fit_one_row_at_280_px_with_the_current_name_cut_in_${locale}`, async () => {
    const records = [];
    await withApp(async ({ page }) => {
      await openBible(page);
      await toMode(page, 1);
      await resize(page, 280);
      assert.equal(await tablist(page).getByRole('tab').count(), 6, 'six tabs');
      for (const key of ['helps.questions', 'helps.comments']) {
        const name = catalog(locale)[key];
        const tab = tablist(page).getByRole('tab', { name, exact: true });
        await tab.click();
        await until(`${name} is current`, async () => (await tab.getAttribute('aria-selected')) === 'true');
        await settled(page);
        const r = await row(page);
        const where = `${locale} 280px ${name}`;
        assert.equal(checkRow(r, where), 'icons');
        const current = r.tabs.find((t) => t.selected);
        records.push({ where, cut: current.cut, row: r.right - r.left, used: Math.max(...r.tabs.map((t) => t.right)) - Math.min(...r.tabs.map((t) => t.left)) });
        if (current.cut) {
          assert.equal(current.aria, name, `${where}: the cut name is whole for screen readers`);
          await tab.hover();
          await until(`${where}: the tooltip names it`, async () => (await page.getByRole('tooltip').allTextContents()).includes(name));
        } else {
          assert.equal(current.text, name, `${where}: the name shows whole`);
        }
      }
    }, { scenario: 'en-pins', locale, hooks: true, init: (context) => context.addInitScript(() => {
      // about:blank and opaque frames have no sessionStorage; the app's page has.
      try { sessionStorage.setItem('tc4.test.sixthHelpsTab', '1'); } catch { /* not the app */ }
    }) }).finally(() => {
      if (process.env.TC4_EVIDENCE) fs.writeFileSync(path.join(process.env.TC4_EVIDENCE, `six-${locale}.json`), `${JSON.stringify(records, null, 2)}\n`);
    });
  }, { hooks: true });
}
