// The six fields a translator types project text into (#1167), for the one set of checks of
// `typed-field.test.mjs`: how to reach each, what its text reads like (`like`: the `dir` and
// `lang` of the project's text beside it; a comment has no `lang`), and how a teammate changes it.
import { newRequestId } from '../env-rust.mjs';
import { catalog } from './kit.mjs';

const en = catalog('en');
const BIBLE = 'sample_burrito';
const OBS = 'sample_burrito_obs';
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

export const FIELDS = {
  'the verse card': {
    scripture: true,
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
    scripture: true,
    async open(page) {
      await openTitusTranslate(page);
      const reads = page.getByTestId('draft-target-text').first();
      const like = { dir: await reads.getAttribute('dir'), lang: await reads.getAttribute('lang') };
      await page.getByRole('button', { name: 'Draft section 1–3' }).click();
      return { field: page.getByRole('textbox', { name: 'Section 1–3' }), like };
    },
  },
  'a story frame': {
    scripture: true,
    async open(page) {
      await openStoryTranslate(page);
      return storyUnit(page, 'story-frame-1');
    },
    teammate: storyWrite((story) => story.frames[0].token),
  },
  'a story title': {
    scripture: true,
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
