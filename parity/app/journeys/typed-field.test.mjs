// INV-TYPED-TEXT-HAS-ONE-FIELD (#1167): every field a translator types project text into is the
// one core (`crates/tc-ui/src/views/typed_field.rs`), so one set of checks holds for each of
// them: the verse card, the section card, a story frame, a story title, Understand's comment box
// and Check's comment editor.
//
// The checks, each of which a missing wiring fails:
// - the field has a direction, an accessible name and, for scripture, the language of the
//   project's text (the element);
// - taking the focus registers the element with `boot.js`, which then writes each keystroke
//   before the app sees it (`focus`);
// - what is typed is in the browser's draft buffer (`input`), and after a reload it is in the
//   buffer or in the project's files (nothing is lost);
// - a field that has the focus does not take a teammate's change, and a composition that starts
//   before the change arrives keeps the typed text after it (`focus`, `compositionstart`), for
//   the fields a refresh reaches: the verse card and a story's frame and title. The section card
//   takes no refresh (B4b D3), and no journey writes a comment as a teammate.
import assert from 'node:assert/strict';
import { newRequestId } from '../env-rust.mjs';
import { browserTest, catalog, filesHolding, sleep, storageDump, until, withApp } from './kit.mjs';

const en = catalog('en');
const BIBLE = 'sample_burrito';
const OBS = 'sample_burrito_obs';
const TYPED = ' qzx typed here';
const scope = async (env) => (await env.call('app/hello', {})).sessions[0].at;

async function openTitusTranslate(page) {
  await page.getByTestId(`project-${BIBLE}`).getByTestId('book-tile-TIT').click();
  await page.getByTestId('understand-unit-s1').waitFor();
  await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
  await page.getByRole('button', { name: /Draft section 1–3/ }).waitFor();
}

async function openStoryTranslate(page) {
  await page.getByTestId(`project-${OBS}`).getByTestId('story-tile-1').click();
  await page.getByTestId('story-understand').waitFor();
  await page.getByRole('tab', { name: 'Translate', exact: true }).click();
  await page.getByTestId('story-draft').waitFor();
}

async function storyUnit(page, unit) {
  const row = page.getByTestId(unit);
  const reads = row.getByTestId('story-unit-text');
  const like = { dir: await reads.getAttribute('dir'), lang: await reads.getAttribute('lang') };
  await reads.click();
  await page.getByTestId('story-unit-editor').waitFor();
  return { field: row.getByRole('textbox'), like };
}

const storyWrite = (pick) => async (env, text) => {
  const at = await scope(env);
  const story = await env.call('story/open', { at, story: 1 });
  await env.call('story/saveFrame', { at, request: newRequestId(), shown: pick(story), text });
};

/** The six fields: how to reach each, what its text reads like (`like`: the `dir` and `lang` of
 * the project's text beside it; a comment has no `lang`), and how a teammate changes it. */
const FIELDS = {
  'the verse card': {
    async open(page) {
      await openTitusTranslate(page);
      await page.getByRole('tab', { name: 'Verse', exact: true }).click();
      const reads = page.getByTestId('draft-target-text').first();
      const like = { dir: await reads.getAttribute('dir'), lang: await reads.getAttribute('lang') };
      await page.getByTitle(en['draft.editVerse']).nth(1).click();
      return { field: page.getByLabel('Verse 2', { exact: true }), like };
    },
    async teammate(env, text) {
      const at = await scope(env);
      const row = (await env.call('editor/chapters', { at, book: 'TIT' })).chapters[0].verses.find((v) => v.key === '2');
      await env.call('editor/saveVerse', { at, request: newRequestId(), shown: row.words.token, words: text });
    },
  },
  'the section card': {
    async open(page) {
      await openTitusTranslate(page);
      const reads = page.getByTestId('draft-target-text').first();
      const like = { dir: await reads.getAttribute('dir'), lang: await reads.getAttribute('lang') };
      await page.getByRole('button', { name: 'Draft section 1–3' }).click();
      return { field: page.getByRole('textbox', { name: 'Section 1–3' }), like };
    },
  },
  'a story frame': {
    async open(page) {
      await openStoryTranslate(page);
      return storyUnit(page, 'story-frame-1');
    },
    teammate: storyWrite((story) => story.frames[0].token),
  },
  'a story title': {
    async open(page) {
      await openStoryTranslate(page);
      return storyUnit(page, 'story-title');
    },
    teammate: storyWrite((story) => story.titleToken),
  },
  "Understand's comment box": {
    async open(page) {
      await page.getByTestId(`project-${BIBLE}`).getByTestId('book-tile-TIT').click();
      await page.getByTestId('understand-unit-s1').waitFor();
      const field = page.locator('[data-testid^="understand-unit-"] textarea').first();
      return { field, like: { dir: 'ltr', lang: null } };
    },
  },
  "Check's comment editor": {
    async open(page) {
      await page.getByTestId(`project-${BIBLE}`).getByTestId('book-tile-TIT').click();
      await page.getByTestId('understand-unit-s1').waitFor();
      await page.getByRole('tab', { name: en['nav.check'], exact: true }).click();
      await page.getByTestId('open-translationNotes').click();
      await page.getByTestId('check-quote').waitFor();
      await page.getByTestId('comment-toggle').click();
      return { field: page.getByTestId('comment-text'), like: { dir: 'auto', lang: null } };
    },
  },
};

/** Records each element the app registers with `boot.js` from now on. */
const recordTracked = (page) => page.evaluate(() => {
  const boot = window.tc4Boot;
  const track = boot.track;
  window.__tracked = [];
  boot.track = (element, ...rest) => {
    window.__tracked.push(element);
    return track(element, ...rest);
  };
});
const isTracked = (field) => field.evaluate((el) => window.__tracked.includes(el));

for (const [name, { open, teammate }] of Object.entries(FIELDS)) {
  const slug = name.replace(/[^a-z]+/gi, '_').toLowerCase();

  browserTest(`typing_in_${slug}_is_named_registered_and_kept`, async () => {
    await withApp(async ({ page, env }) => {
      const { field, like } = await open(page, env);
      await field.waitFor();
      assert.equal(await field.getAttribute('dir'), like.dir, `${name}: dir`);
      assert.equal(await field.getAttribute('lang'), like.lang, `${name}: lang`);
      assert.ok((await field.getAttribute('aria-label'))?.trim(), `${name}: an accessible name`);

      await recordTracked(page);
      await field.blur();
      await field.focus();
      await field.pressSequentially('q');
      assert.equal(await isTracked(field), true, `${name}: the focus registers the field with boot.js`);

      await field.pressSequentially(TYPED);
      assert.ok((await field.inputValue()).includes(TYPED.trim()), `${name}: the field shows what is typed`);
      assert.ok((await storageDump(page)).includes(TYPED.trim()), `${name}: the draft buffer holds what is typed`);

      await page.reload();
      await page.getByTestId('account-menu').waitFor();
      await until(`${name}: what was typed is kept through a reload`, async () =>
        (await storageDump(page)).includes(TYPED.trim()) || filesHolding(env.projectsDir, TYPED.trim()).length > 0, 20_000);
    }, { scenario: 'en-pins' });
  });

  if (!teammate) continue;
  browserTest(`a_change_under_${slug}_waits_and_a_composition_keeps_the_typed_text`, async () => {
    await withApp(async ({ page, env, context }) => {
      const { field } = await open(page, env);
      await field.waitFor();
      await field.focus();
      const opened = await field.inputValue();
      const cdp = await context.newCDPSession(page);
      await cdp.send('Input.imeSetComposition', { text: 'مر', selectionStart: 2, selectionEnd: 2 });
      // The teammate's change and its frame arrive mid-composition.
      await teammate(env, 'El cambio de un compañero');
      await sleep(800);
      await cdp.send('Input.insertText', { text: 'مرحبا' });
      const typed = await field.inputValue();
      assert.ok(typed.includes('مرحبا'), `${name}: the composed text is in the field: ${typed}`);
      assert.ok(!typed.includes('El cambio de un compañero'), `${name}: the change is not written into a field that is being typed in`);
      assert.equal(typed.replace('مرحبا', ''), opened, `${name}: the rest of the text is as it was`);
    }, { scenario: 'en-pins' });
  });
}
