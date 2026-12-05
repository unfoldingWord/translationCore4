// #991: the helps stay filtered to the section, verse or frame the translator clicked, also after
// Save, until another is picked or the person leaves: Bible Translate by section and by verse,
// Bible Understand, and an Open Bible Story in Translate and Understand.
//
// With TC4_EVIDENCE set to a folder, each step also saves a screenshot there (the issue's
// evidence: `docs/evidence/helps-filter-after-save-2026-11-10/` for #991,
// `docs/evidence/helps-filter-source-click-2026-11-18/` for #1057).
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_UI_HOOKS=target/tc-ui-app-hooks \
//     node --test parity/app/journeys/helps-focus.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { newRequestId } from '../env-rust.mjs';
import { browserTest, until, withApp } from './kit.mjs';

const BIBLE = 'sample_burrito';
const OBS = 'sample_burrito_obs';
const SCENARIO = { scenario: 'en-pins' };

const indicator = (page) => page.getByTestId('save-indicator');
const notes = (page) => page.getByTestId('helps-note');

/** Waits until the panel lists `cards`, every one of them at one of `frames` (a verse, or a
 * story's frame). */
async function onlyAt(cards, frames, what) {
  await until(what, async () => {
    const shown = await cards.evaluateAll((all) => all.map((c) => c.getAttribute('data-frame')));
    return shown.length > 0 && shown.every((f) => frames.includes(f));
  });
}
const notesOnlyAt = (page, frames, what) => onlyAt(notes(page), frames, what);
const wordsOnlyAt = (page, frames, what) => onlyAt(page.getByTestId('helps-word'), frames, what);

async function shot(page, name) {
  if (process.env.TC4_EVIDENCE) await page.screenshot({ path: path.join(process.env.TC4_EVIDENCE, `${name}.png`) });
}

async function saved(page) {
  await until('saved', async () => (await indicator(page).getAttribute('data-state')) === 'saved');
}

/** Titus 1 in Translate, by section. */
async function openTranslate(page) {
  await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
  await page.getByTestId('understand-unit-s1').waitFor();
  await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
  await page.getByRole('button', { name: /Draft section 1–3/ }).waitFor();
  await notes(page).first().waitFor();
}

/** The translation cell of the section whose pill reads `span`. */
const cell = (page, span) => page.getByRole('button', { name: `Draft section ${span}` }).locator('xpath=../..');

/** The source text of the section whose pill reads `span`: the cell before its translation. */
const source = (page, span) => cell(page, span).locator('xpath=preceding-sibling::div[1]').getByTestId('draft-source-text').first();

/** The number of source verse `n`, a click target that is never on another verse's words. */
const sourceVerse = (page, n) => page.getByTestId('draft-source-text').locator('sup').filter({ hasText: new RegExp(`^${n}$`) });

browserTest('a_section_clicked_in_translate_filters_the_helps_and_keeps_them_after_save', async () => {
  await withApp(async ({ page }) => {
    await openTranslate(page);
    await cell(page, '4–5').getByTestId('draft-target-text').first().click();
    await notesOnlyAt(page, ['4', '5'], 'a click on the translation filters the helps to 4–5');
    assert.equal(await page.getByTestId('section-editor').count(), 0, 'the click opens no card');
    await shot(page, '1a-translate-section-clicked');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    await notesOnlyAt(page, ['4', '5'], 'a tab change keeps the filter');
    await page.getByRole('button', { name: 'Draft section 4–5' }).click();
    const box = page.getByRole('textbox', { name: 'Section 4–5' });
    await box.fill(`${await box.inputValue()} revisado`);
    await page.getByRole('button', { name: 'Save section' }).click();
    await page.getByTestId('section-editor').waitFor({ state: 'detached' });
    await saved(page);
    await notesOnlyAt(page, ['4', '5'], 'the helps stay on 4–5 after Save');
    await shot(page, '1b-translate-section-after-save');
    // Cancel leaves the filter where the card was opened.
    await page.getByRole('button', { name: 'Draft section 1–3' }).click();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await page.getByTestId('section-editor').waitFor({ state: 'detached' });
    await notesOnlyAt(page, ['intro', '1', '2', '3'], 'Cancel keeps the section the card was opened on');
  }, SCENARIO);
});

// #1057: a click on the source filters the helps as a click on the translation does.
browserTest('a_source_click_in_translate_filters_the_helps_to_its_section_and_keeps_them_after_save', async () => {
  await withApp(async ({ page }) => {
    await openTranslate(page);
    await source(page, '4–5').click();
    await notesOnlyAt(page, ['4', '5'], 'a click on the source filters the Notes to 4–5');
    assert.equal(await page.getByTestId('section-editor').count(), 0, 'the click opens no card');
    await shot(page, '6a-translate-source-clicked');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await wordsOnlyAt(page, ['4', '5'], 'a click on the source filters the Words to 4–5');
    await shot(page, '6b-translate-source-clicked-words');
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    // A click on the source moves the filter that a click on the translation set.
    await cell(page, '6–7').getByTestId('draft-target-text').first().click();
    await notesOnlyAt(page, ['6', '7'], 'a click on the translation filters the helps to 6–7');
    await sourceVerse(page, '5').click();
    await notesOnlyAt(page, ['4', '5'], 'in Section mode a click on the source of verse 5 filters to all of 4–5');
    await page.getByRole('button', { name: 'Draft section 4–5' }).click();
    const box = page.getByRole('textbox', { name: 'Section 4–5' });
    await box.waitFor();
    // A press on the source while the section card is open picks nothing: the check after Save
    // below would see 6–7 if it did (while the card is open the helps follow the card).
    await sourceVerse(page, '7').click();
    assert.equal(await page.getByTestId('section-editor').count(), 1, 'the section card stays open');
    await box.fill(`${await box.inputValue()} revisado`);
    await page.getByRole('button', { name: 'Save section' }).click();
    await page.getByTestId('section-editor').waitFor({ state: 'detached' });
    await saved(page);
    await notesOnlyAt(page, ['4', '5'], 'the helps stay on 4–5 after Save');
    await shot(page, '6c-translate-source-after-save');
  }, SCENARIO);
});

browserTest('a_source_click_in_verse_mode_filters_the_helps_to_that_verse_unless_a_card_is_open', async () => {
  await withApp(async ({ page }) => {
    await openTranslate(page);
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await sourceVerse(page, '9').click();
    await notesOnlyAt(page, ['9'], 'a click on the source of verse 9 filters the Notes to 9, not to 8–9');
    assert.equal(await page.getByLabel('Verse 9', { exact: true }).count(), 0, 'the click opens no card');
    await shot(page, '7a-translate-verse-mode-source-clicked');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    await wordsOnlyAt(page, ['9'], 'a click on the source of verse 9 filters the Words to 9');
    await shot(page, '7b-translate-verse-mode-source-clicked-words');
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    await sourceVerse(page, '8').click();
    await notesOnlyAt(page, ['8'], 'a click on the source of verse 8 moves the filter to 8');
    // A press on the source while verse 4's card is open leaves the helps on the card's verse
    // (owner, 2026-11-18). The card stays open until Save or Cancel (#1061).
    await page.getByTitle('Edit this verse').nth(3).click();
    const box = page.getByLabel('Verse 4', { exact: true });
    await box.waitFor();
    await notesOnlyAt(page, ['4'], 'the open card filters the helps to verse 4');
    await box.fill(`${await box.inputValue()} revisado`);
    await sourceVerse(page, '5').click();
    assert.equal(await box.count(), 1, 'an outside press keeps the card');
    await page.getByRole('button', { name: 'Save verse' }).click();
    await box.waitFor({ state: 'detached' });
    await saved(page);
    await notesOnlyAt(page, ['4'], 'INV-HELPS-FOLLOW-THE-UNIT-CLICKED: a press on the source while verse 4\'s card is open leaves the helps on verse 4');
    await shot(page, '7c-translate-verse-mode-source-press-with-card-open');
    // With no card open, a click on the source moves the filter that verse 4's card set.
    await sourceVerse(page, '5').click();
    await notesOnlyAt(page, ['5'], 'with no card open, a click on the source of verse 5 moves the filter from 4 to 5');
    await shot(page, '7d-translate-verse-mode-source-click-after-the-card');
  }, SCENARIO);
});

// #991's held save: verse 4's save waits while the source of verse 8 is clicked, and its landing
// leaves the filter the click set.
browserTest('a_source_click_during_a_held_save_keeps_the_helps_on_the_open_card', async () => {
  await withApp(async ({ page, env }) => {
    await openTranslate(page);
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await env.call('test/hold', { request: newRequestId(), at: 'save' });
    await page.getByTitle('Edit this verse').nth(3).click();
    const box = page.getByLabel('Verse 4', { exact: true });
    await box.waitFor();
    await box.fill(`${await box.inputValue()} revisado`);
    await page.getByRole('button', { name: 'Save verse' }).click();
    await until('saving', async () => (await indicator(page).getAttribute('data-state')) === 'saving', 5_000);
    await sourceVerse(page, '8').click();
    await notesOnlyAt(page, ['4'], 'a click on verse 8 while verse 4 saves keeps the open card filter');
    await env.call('test/release', { request: newRequestId(), at: 'save' });
    await saved(page);
    await box.waitFor({ state: 'detached' });
    await notesOnlyAt(page, ['4'], 'the helps stay on verse 4 after Save');
    await sourceVerse(page, '8').click();
    await notesOnlyAt(page, ['8'], 'after Save a source click moves the filter');
    await shot(page, '7e-translate-source-click-after-a-held-save');
  }, SCENARIO);
});

browserTest('a_verse_saved_in_verse_mode_keeps_the_helps_on_that_verse', async () => {
  await withApp(async ({ page }) => {
    await openTranslate(page);
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await page.getByTitle('Edit this verse').nth(3).click();
    const box = page.getByLabel('Verse 4', { exact: true });
    await box.waitFor();
    await notesOnlyAt(page, ['4'], 'the open card filters the helps to verse 4');
    await box.fill(`${await box.inputValue()} revisado`);
    await page.getByRole('button', { name: 'Save verse' }).click();
    await box.waitFor({ state: 'detached' });
    await saved(page);
    await notesOnlyAt(page, ['4'], 'after Save the helps stay on verse 4, not its section');
    await shot(page, '2-translate-verse-after-save');
  }, SCENARIO);
});

// A project open on another computer opens read-only (read-only.test.mjs): no card opens, and a
// click on a verse, or Draft section, still filters the helps to it.
browserTest('a_verse_or_section_picked_in_a_read_only_project_filters_the_helps', async () => {
  await withApp(async ({ page, env }) => {
    const tc = path.join(env.projectsDir, BIBLE, '.tc');
    fs.mkdirSync(tc, { recursive: true });
    fs.writeFileSync(path.join(tc, 'lock'), JSON.stringify({ host: 'other-computer', pid: 4242, device: 'Other', at: '2026-10-25T09:00:00Z' }));
    await openTranslate(page);
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await page.getByTitle('Edit this verse').nth(3).click();
    await notesOnlyAt(page, ['4'], 'a click on verse 4 filters the helps to it');
    assert.equal(await page.getByLabel('Verse 4', { exact: true }).count(), 0, 'a read-only open opens no card');
    // Draft section, the keyboard's way to a section, picks it too.
    await page.getByRole('tab', { name: 'Section', exact: true }).click();
    await page.getByRole('button', { name: 'Draft section 6–7' }).press('Enter');
    await notesOnlyAt(page, ['6', '7'], 'Draft section filters the helps to 6–7');
  }, SCENARIO);
});

browserTest('a_unit_clicked_in_understand_keeps_the_helps_filtered_after_its_comment_is_saved', async () => {
  await withApp(async ({ page }) => {
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
    const unit = page.getByTestId('understand-unit-s4');
    await unit.waitFor();
    await unit.locator('p').first().click();
    await notesOnlyAt(page, ['4', '5'], 'a click on the source filters the helps to 4–5');
    await shot(page, '3a-understand-source-clicked');
    const comment = unit.getByRole('textbox');
    await comment.click();
    await comment.fill('Una nota sobre 4–5');
    await page.getByRole('tab', { name: 'Questions', exact: true }).click();
    await saved(page);
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    await notesOnlyAt(page, ['4', '5'], 'the helps stay on 4–5 after the comment is saved');
    await shot(page, '3b-understand-after-comment');
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    const verse = page.getByTestId('understand-unit-v5');
    await verse.getByRole('textbox').click();
    await notesOnlyAt(page, ['5'], 'a click on a verse\'s comment field filters the helps to it');
  }, SCENARIO);
});

/** Story 1 from its tile on Home, in Understand. */
async function openStory1(page, env) {
  await page.getByTestId(`project-${env.projectId(`_local_/_local_/${OBS}`)}`).getByTestId('story-tile-1').click();
  await page.getByTestId('story-understand').waitFor();
  await notes(page).first().waitFor();
}

browserTest('a_frame_clicked_in_a_story_filters_the_helps_to_it_also_after_save', async () => {
  await withApp(async ({ page, env }) => {
    await openStory1(page, env);
    const unit = page.getByTestId('story-understand-unit-2');
    await unit.getByTestId('story-understand-gateway').click();
    await notesOnlyAt(page, ['2'], 'a click on the source filters the helps to frame 2');
    await shot(page, '5a-story-understand-source-clicked');
    const comment = unit.locator('[data-testid="story-understand-comment"] textarea');
    await comment.click();
    await notesOnlyAt(page, ['2'], 'the comment field keeps frame 2');
    await comment.fill('Una nota sobre el cuadro 2');
    await page.getByRole('tab', { name: 'Translate', exact: true }).click();
    await page.getByTestId('story-draft').waitFor();
    await saved(page);
    const comments = () => page.getByTestId('helps-comment').evaluateAll((c) => c.map((e) => e.getAttribute('data-frame')));
    await page.getByRole('tab', { name: 'Comments', exact: true }).click();
    await until('the Comments tab lists frame 2’s comment', async () => (await comments()).join() === '2');
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    const row = page.getByTestId('story-frame-3');
    await row.locator(':scope > *').first().click();
    await notesOnlyAt(page, ['3'], 'a click on the source filters the helps to frame 3');
    await page.getByRole('tab', { name: 'Comments', exact: true }).click();
    await until('the Comments tab hides frame 2’s comment', async () => (await comments()).length === 0);
    await page.getByRole('tab', { name: 'Notes', exact: true }).click();
    // An undrafted frame shows its draft button where a drafted one shows its words.
    const text = row.getByTestId('story-unit-text');
    if (await text.count()) await text.click();
    else await row.getByRole('button').click();
    const editor = page.getByTestId('story-unit-editor');
    await editor.waitFor();
    await notesOnlyAt(page, ['3'], 'opening the translation keeps frame 3');
    await editor.getByRole('textbox').fill('Dios hizo la luz.');
    await editor.getByRole('button', { name: 'Save', exact: true }).click();
    await editor.waitFor({ state: 'detached' });
    await saved(page);
    await notesOnlyAt(page, ['3'], 'after Save the helps stay on frame 3');
    await shot(page, '4-story-translate-after-save');
  }, SCENARIO);
});
