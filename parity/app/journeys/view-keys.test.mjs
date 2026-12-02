// View-switching shortcuts (tC4 #569): Ctrl+1, Ctrl+2 and Ctrl+3 (Cmd on macOS) switch
// between Understand, Translate and Check inside an open project through Actions::go, name
// their shortcut on the header tabs with aria-keyshortcuts, obey the editing lock (#698) and the
// unsaved-words gate (#853), return to All checking tools on Ctrl+3 inside a tool (#854), and
// do nothing while any modal dialog is open or on Home.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/view-keys.test.mjs
import assert from 'node:assert/strict';
import { browserTest, catalog, rebuildCatalog, until, withApp } from './kit.mjs';

const en = catalog('en');
const rebuilt = rebuildCatalog('en');
const BIBLE = 'sample_burrito';

const tab = (page, name) => page.getByTestId('mode-switch').getByRole('tab', { name, exact: true });
const question = (page) => page.getByRole('alertdialog');
const answer = (page, key) => question(page).getByRole('button', { name: rebuilt[key], exact: true }).click();

async function openProject(page) {
  await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
  await page.getByTestId('understand-unit-s1').waitFor();
}

async function assertSelectedTab(page, name) {
  await until(`INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: ${name} tab is selected`, async () => (await tab(page, name).getAttribute('aria-selected')) === 'true');
}

browserTest('view_keys_switch_between_understand_translate_and_check_and_name_their_shortcuts', async () => {
  await withApp(async ({ page, env }) => {
    // Home: no project open, so Ctrl+1/2/3 do nothing.
    for (const key of ['Control+Digit1', 'Control+Digit2', 'Control+Digit3']) {
      await page.keyboard.press(key);
    }
    await page.getByTestId(`project-${BIBLE}`).waitFor();

    await openProject(page);
    // Req 5: each header tab names its shortcut for assistive technology.
    assert.equal(
      await tab(page, en['nav.understand']).getAttribute('aria-keyshortcuts'),
      'Control+1',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Understand tab names Control+1',
    );
    assert.equal(
      await tab(page, en['nav.draft']).getAttribute('aria-keyshortcuts'),
      'Control+2',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Translate tab names Control+2',
    );
    assert.equal(
      await tab(page, en['nav.check']).getAttribute('aria-keyshortcuts'),
      'Control+3',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Check tab names Control+3',
    );

    // Focus inside Understand's comment box: Ctrl+2 leaves through Actions::go (saving the comment)
    // and switches to Translate.
    const understandComment = page.locator('[data-testid^="understand-unit-"] textarea').first();
    await understandComment.focus();
    await understandComment.fill('Shortcut comment');
    await page.keyboard.press('Control+Digit2');
    await page.getByRole('button', { name: /Draft section 1–/ }).waitFor();
    await assertSelectedTab(page, en['nav.draft']);
    const scope = (await env.call('app/hello', {})).sessions[0].at;
    await until('INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: leaving Understand via Ctrl+2 saved the comment', async () => {
      const book = await env.call('editor/book', { at: scope, book: 'TIT' });
      return book.comments.some((c) => c.text === 'Shortcut comment');
    });

    // From Translate, Ctrl+3 opens Check (tools list).
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('preflight-translationNotes').waitFor();
    await assertSelectedTab(page, en['nav.check']);

    // Open a checking tool, switch to Understand via Ctrl+1, return via Ctrl+3 (tool stays open),
    // focus Check's comment box and press Ctrl+3 -> returns to All checking tools (#854).
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-progress').waitFor();
    await page.keyboard.press('Control+Digit1');
    await page.getByTestId('understand-unit-s1').waitFor();
    await assertSelectedTab(page, en['nav.understand']);
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('check-progress').waitFor();
    await page.getByTestId('comment-toggle').click();
    const checkComment = page.locator('textarea').first();
    await checkComment.waitFor();
    await checkComment.focus();
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('preflight-translationNotes').waitFor();

    // From an open tool -> Translate (Ctrl+2) -> Check (Ctrl+3 keeps tool) -> Check (Ctrl+3 closes tool).
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-progress').waitFor();
    await page.keyboard.press('Control+Digit2');
    await page.getByRole('button', { name: /Draft section 1–/ }).waitFor();
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('check-progress').waitFor();
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('preflight-translationNotes').waitFor();

    // Non-matching modifiers do not switch away from Check.
    for (const key of ['Alt+Digit1', 'Control+Shift+Digit1', 'Control+Alt+Digit1', 'Meta+Digit1']) {
      await page.keyboard.press(key);
    }
    await page.getByTestId('preflight-translationNotes').waitFor();
    await assertSelectedTab(page, en['nav.check']);

    // Leaving the project removes the listener: Ctrl+2 on Home does nothing.
    await page.getByTestId('project-switch').click();
    await page.getByTestId(`project-${BIBLE}`).waitFor();
    await page.keyboard.press('Control+Digit2');
    await page.getByTestId(`project-${BIBLE}`).waitFor();
    assert.equal(await page.getByTestId('mode-switch').count(), 0);
  });
});

browserTest('view_keys_ask_about_unsaved_check_words_and_ignore_keys_while_dialog_shows', async () => {
  await withApp(async ({ page }) => {
    await openProject(page);
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('tw-4').waitFor();
    await page.getByTestId('tw-1').click();

    // Req 2: leaving a check with unsaved words asks Stay or Leave (#853).
    await page.keyboard.press('Control+Digit1');
    await question(page).waitFor();

    // Req 4: while the alertdialog is open, Ctrl+1/2/3 do nothing.
    for (const key of ['Control+Digit1', 'Control+Digit2', 'Control+Digit3']) {
      await page.keyboard.press(key);
    }
    await question(page).waitFor();
    await answer(page, 'check.leave.stay');
    await question(page).waitFor({ state: 'detached' });
    await page.getByTestId('check-progress').waitFor();
    assert.equal(await page.getByTestId('tw-1').getAttribute('aria-pressed'), 'true');

    // Ctrl+3 also asks Stay or Leave, and Leave without them closes the tool (#854).
    await page.keyboard.press('Control+Digit3');
    await question(page).waitFor();
    await answer(page, 'check.leave.leave');
    await page.getByTestId('preflight-translationNotes').waitFor();
  });
});

browserTest('view_keys_do_nothing_under_an_open_dialog_or_while_editing', async () => {
  await withApp(async ({ page }) => {
    await openProject(page);
    await page.keyboard.press('Control+Digit3');
    await page.getByTestId('preflight-translationNotes').waitFor();

    // Req 4: while a modal dialog (guided-fix) is open, Ctrl+1/2/3 do nothing.
    await page.getByTestId('fix-translationWords').click();
    const dialog = page.getByTestId('guided-fix');
    await dialog.waitFor();
    for (const key of ['Control+Digit1', 'Control+Digit2', 'Control+Digit3']) {
      await page.keyboard.press(key);
    }
    await dialog.waitFor();
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });

    // Once closed, Ctrl+2 goes to Translate.
    await page.keyboard.press('Control+Digit2');
    await page.getByRole('button', { name: /Draft section 1–/ }).waitFor();

    // Req 2: while a section editing card is open, Understand and Check tabs are off, so Ctrl+1
    // and Ctrl+3 do nothing and keep focus inside the editor.
    await page.getByRole('button', { name: /Draft section 1–3/ }).click();
    const sectionBox = page.locator('textarea').first();
    await sectionBox.waitFor();
    await sectionBox.focus();
    await page.keyboard.press('Control+Digit1');
    await page.keyboard.press('Control+Digit3');
    assert.equal(
      await sectionBox.evaluate((el) => el === document.activeElement),
      true,
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: disabled Ctrl+1/3 keep focus in the section editor',
    );
    await page.getByRole('button', { name: 'Cancel' }).click();
    await sectionBox.waitFor({ state: 'detached' });

    // Also in Verse mode: while a verse card is open, Ctrl+1 and Ctrl+3 do nothing.
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await page.getByTitle('Edit this verse').first().click();
    const verseBox = page.getByLabel('Verse 1', { exact: true });
    await verseBox.waitFor();
    await verseBox.focus();
    await page.keyboard.press('Control+Digit1');
    await page.keyboard.press('Control+Digit3');
    assert.equal(
      await verseBox.evaluate((el) => el === document.activeElement),
      true,
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: disabled Ctrl+1/3 keep focus in the verse editor',
    );
    await page.getByRole('button', { name: 'Cancel' }).click();
    await verseBox.waitFor({ state: 'detached' });

    // Once closed, Ctrl+1 works (Understand keeps the Verse mode chosen in Translate).
    await page.keyboard.press('Control+Digit1');
    await page.getByTestId('understand-unit-v1').waitFor();
    await assertSelectedTab(page, en['nav.understand']);
  });
});

browserTest('view_keys_use_meta_on_macos', async () => {
  await withApp(async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'platform', { value: 'MacIntel', configurable: true });
      Object.defineProperty(navigator, 'userAgentData', { value: { platform: 'macOS' }, configurable: true });
    });
    await page.reload();
    await page.getByTestId(`project-${BIBLE}`).waitFor();
    await openProject(page);
    assert.equal(
      await tab(page, en['nav.understand']).getAttribute('aria-keyshortcuts'),
      'Meta+1',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Understand tab names Meta+1 on macOS',
    );
    assert.equal(
      await tab(page, en['nav.draft']).getAttribute('aria-keyshortcuts'),
      'Meta+2',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Translate tab names Meta+2 on macOS',
    );
    assert.equal(
      await tab(page, en['nav.check']).getAttribute('aria-keyshortcuts'),
      'Meta+3',
      'INV-VIEW-KEYS-GO-WHERE-THE-TABS-GO: Check tab names Meta+3 on macOS',
    );

    // On macOS, Control+2 does not switch; Meta+2, Meta+3, Meta+1 switch views.
    await page.keyboard.press('Control+Digit2');
    await assertSelectedTab(page, en['nav.understand']);

    await page.keyboard.press('Meta+Digit2');
    await page.getByRole('button', { name: /Draft section 1–/ }).waitFor();
    await assertSelectedTab(page, en['nav.draft']);

    await page.keyboard.press('Meta+Digit3');
    await page.getByTestId('preflight-translationNotes').waitFor();
    await assertSelectedTab(page, en['nav.check']);

    await page.keyboard.press('Meta+Digit1');
    await page.getByTestId('understand-unit-s1').waitFor();
    await assertSelectedTab(page, en['nav.understand']);
  });
});
