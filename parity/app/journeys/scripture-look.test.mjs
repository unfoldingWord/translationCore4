// INV-SCRIPTURE-TEXT-HAS-ONE-LOOK (#1166): every screen draws scripture text through one
// component, so a text reads in its own direction, under its own language and in the face of its
// script wherever it is shown. A project in Arabic letters on each screen that shows its text; an
// Arabic gateway story in a left-to-right project; the Hebrew and Greek of one verse sized the
// same on five screens; a help card titled by an Arabic phrase.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/scripture-look.test.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { sideloadBundledHelps } from '../bundled-helps.mjs';
import { REPO, newRequestId } from '../env-rust.mjs';
import { createArabicTitus, listed } from './arabic-project.mjs';
import { browserTest, catalog, until, withApp } from './kit.mjs';

const en = catalog('en');
const BIBLE = 'sample_burrito';
const OBS = 'sample_burrito_obs';
const ARABIC_LETTER = /[؀-ۿ]/u;
const direction = (locator) => locator.evaluate((el) => getComputedStyle(el).direction);
const font = (locator) => locator.evaluate((el) => getComputedStyle(el).fontFamily);
const indicator = (page) => page.getByTestId('save-indicator');
const scope = async (env) => (await env.call('app/hello', {})).sessions[0].at;

/** `locator` shows Arabic letters right to left, under `lang`, in the Arabic face. */
async function readsArabic(locator, lang, where) {
  await locator.waitFor();
  assert.match(await locator.textContent(), ARABIC_LETTER, `${where}: Arabic text`);
  assert.equal(await locator.getAttribute('dir'), 'rtl', `${where}: dir`);
  assert.equal(await direction(locator), 'rtl', `${where}: direction`);
  assert.equal(await locator.getAttribute('lang'), lang, `${where}: lang`);
  assert.match(await font(locator), /^["']?Amiri/, `${where}: the Arabic face`);
}

/** `locator` is a field for typing scripture right to left, under `lang`, in the Arabic face
 * (#1167). */
async function typesArabic(locator, lang, where) {
  await locator.waitFor();
  assert.equal(await locator.getAttribute('dir'), 'rtl', `${where}: dir`);
  assert.equal(await locator.getAttribute('lang'), lang, `${where}: lang`);
  assert.match(await font(locator), /^["']?Amiri/, `${where}: the Arabic face`);
}

/** Every failed reading of `steps`, so one run names each screen that is wrong. */
async function each(steps) {
  const failed = [];
  for (const step of steps) {
    try {
      await step();
    } catch (error) {
      failed.push(error.message.split('\n')[0]);
    }
  }
  assert.deepEqual(failed, []);
}

/** Home, and the leave's checkpoint written. */
async function leave(page, env, project) {
  await page.getByTitle(/Switch project/).click();
  await page.getByTestId(`project-${project}`).waitFor();
  await env.call('settings/viewFromHome', { project });
}

/** A checking tool of the open book, from Check's list of tools; a tool that is open is left
 * first. */
async function openTool(page, tool) {
  await page.getByRole('tab', { name: en['nav.check'], exact: true }).click();
  const tile = page.getByTestId(`open-${tool}`);
  const all = page.getByRole('button', { name: /All checking tools/ });
  await until(`Check lists ${tool}`, async () => {
    if (await tile.count()) return true;
    if (await all.count()) await all.click({ timeout: 2_000 }).catch(() => {});
    return false;
  });
  await tile.click();
}

// The project's own text, in Arabic letters, on each screen of a Bible project that shows it.
browserTest('an_arabic_project_reads_right_to_left_in_arabic_on_every_screen', async () => {
  await withApp(async ({ page, env }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    const project = await createArabicTitus(page, env);
    const tile = page.getByTestId(`project-${project}`).getByTestId('book-tile-TIT');
    const failed = [];
    const noting = (check) => async (locator, where) => {
      try {
        await check(locator, 'ar', where);
      } catch (error) {
        failed.push(error.message.split('\n')[0]);
      }
    };
    const reads = noting(readsArabic);
    const types = noting(typesArabic);

    // J2: Translate's own column, by verse.
    await tile.click();
    await page.getByRole('heading', { name: 'Titus 1', exact: true }).waitFor();
    await page.getByTestId('mode-switch').getByRole('tab', { name: en['nav.draft'] }).click();
    await page.getByRole('tab', { name: 'Verse', exact: true }).click();
    await reads(page.getByTestId('draft-target-text').first(), 'Translate target');

    // J18: a teammate changes verse 2 under an open card; the save is a second version.
    await page.getByTitle(en['draft.editVerse']).nth(1).click();
    const verse = page.getByLabel(en['draft.verseLabel'].replace('{n}', '2'), { exact: true });
    await types(verse, 'verse editor');
    await verse.fill('على رجاء الحياة');
    const at = await scope(env);
    const stored = (await env.call('editor/chapters', { at, book: 'TIT' })).chapters[0].verses.find((v) => v.key === '2');
    await env.call('editor/saveVerse', { at, request: newRequestId(), shown: stored.words.token, words: 'رجاء الحياة الأبدية الموعودة' });
    await page.getByTestId('verse-changed-notice').waitFor();
    await page.getByRole('button', { name: 'Save verse' }).click();
    await until('saved', async () => (await indicator(page).getAttribute('data-state')) === 'saved');
    await page.getByTestId('conflict-marker-1:2').click();
    await page.getByTestId('conflict-review').waitFor();
    await reads(page.getByTestId('conflict-text').first(), 'Review version');
    await page.getByTestId('conflict-history').click();
    await page.getByTestId('history-version').first().waitFor();
    await reads(page.getByTestId('history-version').first().locator('span', { hasText: ARABIC_LETTER }).last(), 'History row');
    await page.getByTestId('conflict-back').click();

    // J2: the section card's words, where verse numbers are placed.
    await page.getByRole('tab', { name: 'Section', exact: true }).click();
    await page.getByRole('button', { name: /Draft section/ }).last().click();
    await types(page.getByTestId('section-editor').getByRole('textbox'), 'section editor');
    await page.getByRole('tab', { name: 'Place verse numbers' }).click();
    await reads(page.getByTestId('place-words'), 'section card words');
    await page.getByTestId('section-editor').getByRole('button', { name: 'Cancel', exact: true }).click();
    await page.getByTestId('section-editor').waitFor({ state: 'detached' });
    await leave(page, env, project);

    // J4: Check's line of the verse's words.
    await tile.click();
    await openTool(page, 'translationNotes');
    await page.getByTestId('check-quote').waitFor();
    await page.locator('[data-testid="check-list"] [data-rail-index="0"]').click();
    const target = page.getByTestId('check-target');
    await until('the drafted verse shows', async () => (await target.getAttribute('data-drafted')) === '1');
    await reads(target, 'Check word line');
    await leave(page, env, project);

    // J5: Align's words to place.
    await tile.click();
    await openTool(page, 'align');
    await page.getByTestId('align-bank').waitFor();
    await reads(page.locator('[data-testid="align-bank"] > button').first(), 'Align chip');
    assert.deepEqual(failed, []);
  }, { editState: sideloadBundledHelps });
}, { timeout: 240_000 });

// A story project in Arabic letters: the drafted frame in Story Translate and on the Community
// Checking sheet.
browserTest('an_arabic_story_project_reads_right_to_left_in_arabic', async () => {
  await withApp(async ({ page, env }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    const before = listed(env);
    await page.getByTestId('add-project').click();
    await page.getByTestId('add-project-obs').click();
    await page.getByTestId('no-start-blank').click();
    await page.getByLabel('Language name').waitFor();
    await page.getByLabel('Project name').fill('Arabic Stories');
    await page.getByLabel('Language name').fill('العربية');
    await page.getByLabel('Code', { exact: true }).click(); // leaving the field closes its suggestions
    await page.getByLabel('Code', { exact: true }).fill('ar');
    await page.getByRole('button', { name: en['wizard.rtl'] }).click();
    await page.getByRole('button', { name: en['newObs.create'] }).click();
    const [folder] = await until('the project folder', () => {
      const made = listed(env).filter((name) => !before.includes(name));
      return made.length ? made : null;
    });
    await page.getByTestId(`project-${folder}`).getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();
    await page.getByRole('tab', { name: 'Translate', exact: true }).click();
    await page.getByTestId('story-draft').waitFor();
    const row = page.getByTestId('story-frame-1');
    await row.getByRole('button').click();
    const editor = page.getByTestId('story-unit-editor');
    await editor.waitFor();
    await row.getByRole('textbox').fill('هكذا خلق الله كل شيء في البدء');
    await editor.getByRole('button', { name: 'Save', exact: true }).click();
    await editor.waitFor({ state: 'detached' });
    await until('saved', async () => (await indicator(page).getAttribute('data-state')) === 'saved');
    // An empty unit takes its script from the story's drafted text on the screen.
    await page.getByTestId('story-title').getByRole('button').click();
    await editor.waitFor();
    const title = page.getByTestId('story-title').getByRole('textbox');
    const cancelEditor = async () => {
      await editor.getByRole('button', { name: 'Cancel', exact: true }).click();
      await editor.waitFor({ state: 'detached' });
    };
    await each([
      () => typesArabic(title, 'ar', 'story title editor'),
      cancelEditor,
      async () => {
        await page.getByTestId('story-ref').getByRole('button').click();
        await editor.waitFor();
      },
      () => typesArabic(page.getByTestId('story-ref').getByRole('textbox'), 'ar', 'story reference editor'),
      cancelEditor,
      async () => {
        await row.getByTestId('story-unit-text').click();
        await editor.waitFor();
      },
      () => typesArabic(row.getByRole('textbox'), 'ar', 'story frame editor'),
      cancelEditor,
      () => readsArabic(row.getByTestId('story-unit-text'), 'ar', 'Story Translate frame'),
      async () => {
        await page.getByTestId('mode-switch').getByRole('tab', { name: 'Check' }).click();
        await page.getByTestId('open-community-checking').click();
        await page.getByTestId('cc-frame-1').waitFor();
        await readsArabic(page.getByTestId('cc-frame-1').locator('p'), 'ar', 'Community Checking frame');
      },
    ]);
  }, { scenario: 'en-pins' });
});

// A gateway story in Arabic beside a left-to-right project. The fixtures hold no Arabic Open
// Bible Stories, so the replies are the server's with the story's direction, language and words
// changed, as `an_arabic_bible_pane_reads_right_to_left_in_understand_and_translate` does for a
// Bible. The server's own answer is proved in `crates/tc-app/tests/app/story.rs`.
browserTest('an_arabic_gateway_story_reads_right_to_left_in_a_left_to_right_project', async () => {
  await withApp(async ({ page, env }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.route('**/api/v1/story/open', async (route) => {
      const reply = await (await route.fetch()).json();
      const gateway = reply.value?.gateway;
      if (gateway) {
        Object.assign(gateway, {
          dir: 'rtl', lang: 'ar', title: 'الخلق', frames: gateway.frames.map(() => 'هكذا خلق الله كل شيء في البدء'),
        });
      }
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    // The story's text on a check: an object with `tokens` and `lit`.
    const arabic = (value) => {
      if (!value || typeof value !== 'object') return;
      if (Array.isArray(value.tokens) && Array.isArray(value.lit)) {
        Object.assign(value, { dir: 'rtl', lang: 'ar', tokens: ['الخلق', ' ', 'العظيم'], lit: [0] });
        return;
      }
      for (const v of Object.values(value)) arabic(v);
    };
    await page.route('**/api/v1/check/item', async (route) => {
      const reply = await (await route.fetch()).json();
      arabic(reply.value?.sources);
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await page.getByTestId(`project-${env.projectId(`_local_/_local_/${OBS}`)}`).getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();
    await page.getByTestId('story-understand-unit-1').waitFor();
    await each([
      () => readsArabic(page.getByTestId('story-understand-gateway').first(), 'ar', 'Story Understand'),
      async () => {
        await page.getByRole('tab', { name: 'Translate', exact: true }).click();
        await page.getByTestId('story-draft').waitFor();
        await readsArabic(page.getByTestId('story-frame-1').locator('p', { hasText: ARABIC_LETTER }).first(), 'ar', 'Story Translate source');
      },
      async () => {
        await page.getByRole('tab', { name: 'Check' }).click();
        await page.getByTestId('open-translationNotes').click();
        await page.getByTestId('check-quote').waitFor();
        await readsArabic(page.getByTestId('story-pane-text'), 'ar', 'Check story card');
        assert.equal(await direction(page.getByTestId('check-target')), 'ltr', 'the project keeps its own direction');
      },
    ]);
  }, { scenario: 'en-pins' });
});

/** The scenario's installed Translation Notes with Jonah's (v86's `JON.tsv`), so Jonah has checks. */
const jonahNotes = (state) => {
  const notes = path.join(state, 'repos', '_local_', '_sideloaded_', 'en_tn');
  const bytes = fs.readFileSync(path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', 'resources', 'en_tn@v86', 'JON.tsv'));
  const file = path.join(notes, 'metadata.json');
  const metadata = JSON.parse(fs.readFileSync(file, 'utf8'));
  Object.assign(metadata.ingredients['ingredients/JON.tsv'], {
    checksum: { md5: crypto.createHash('md5').update(bytes).digest('hex') },
    size: bytes.length,
  });
  fs.writeFileSync(file, JSON.stringify(metadata, null, 2));
  fs.writeFileSync(path.join(notes, 'ingredients', 'JON.tsv'), bytes);
};

/** Understand shows the gateway panes, and this scenario pins no Hebrew or Greek Bible as one. So
 * the first pane's reply carries the server's own original text of the chapter (its direction,
 * language and verses), as a project that pins the original as a source text has it. Translate,
 * Align and Check show the original itself. */
async function originalAsAPane(page) {
  await page.route('**/api/v1/editor/sources', async (route) => {
    const reply = await (await route.fetch()).json();
    const { original, panes } = reply.value;
    if (original && panes[0]) Object.assign(panes[0], { dir: original.dir, lang: original.lang, text: original.text });
    await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
  });
}

/** The language and the computed `font-size-adjust` of the original text on five screens of
 * `book`: Understand, Translate's source column, Align's band, an Align card header and Check's
 * original card. */
async function originalOnFiveScreens(page, book, letters, lang) {
  const seen = {};
  const read = async (where, locator) => {
    await locator.waitFor();
    seen[where] = {
      lang: await locator.getAttribute('lang'),
      adjust: await locator.evaluate((el) => getComputedStyle(el).fontSizeAdjust),
    };
  };
  await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: book }).click();
  await read('Understand', page.locator('main p', { hasText: letters }).first());
  await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
  await page.getByTestId('draft-source-text').first().waitFor();
  await page.getByTestId('source-tab-orig').click();
  await read('Translate source', page.getByTestId('draft-source-text').first());
  await openTool(page, 'align');
  await page.getByTestId('align-bank').waitFor();
  await read('Align card header', page.locator(`[data-testid^="align-card-"] span[lang="${lang}"]`).first());
  await page.getByTestId('align-mode-orig').click();
  await until('the original lens', async () => (await page.getByTestId('align-ref-text').textContent()).includes('Original'));
  await read('Align band', page.getByTestId('align-ref-text').locator('p'));
  await openTool(page, 'translationNotes');
  await page.getByTestId('check-quote').waitFor();
  await read('Check original card', page.getByTestId('orig-pane-text'));
  return seen;
}

const FIVE = ['Understand', 'Translate source', 'Align band', 'Align card header', 'Check original card'];

/** The original text of `book` has `lang` and one size adjustment on the five screens. */
function sameOnFiveScreens(seen, lang) {
  const adjust = seen.Understand.adjust;
  assert.notEqual(adjust, 'none', 'the face is sized to the scripture face');
  assert.deepEqual(seen, Object.fromEntries(FIVE.map((where) => [where, { lang, adjust }])));
}

browserTest('the_greek_of_a_verse_is_sized_the_same_on_five_screens', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await originalAsAPane(page);
    sameOnFiveScreens(await originalOnFiveScreens(page, /Titus/, /[\u0370-\u03FF\u1F00-\u1FFF]/u, 'el'), 'el');
  }, { scenario: 'en-pins' });
});

// Jonah 1:1 of the sample is a stub, so the test drafts it first, as a teammate's verse arrives.
browserTest('the_hebrew_of_a_verse_is_sized_the_same_on_five_screens', async () => {
  await withApp(async ({ page, env }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await originalAsAPane(page);
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Jonah/ }).click();
    await page.getByRole('heading', { name: 'Jonah 1', exact: true }).waitFor();
    const at = await scope(env);
    const stub = (await env.call('editor/chapters', { at, book: 'JON' })).chapters[0].verses.find((v) => v.key === '1');
    await env.call('editor/saveVerse', { at, request: newRequestId(), shown: stub.words.token, words: 'Vino palabra de Jehová a Jonás' });
    await page.getByTitle(/Switch project/).click();
    await page.getByTestId(`project-${BIBLE}`).waitFor();
    sameOnFiveScreens(await originalOnFiveScreens(page, /Jonah/, /[\u0590-\u05FF]/u, 'hbo'), 'hbo');
  }, { scenario: 'en-pins', editState: jonahNotes });
});

// A help card titled by a phrase of an Arabic Bible is in the Arabic face. The reply is faked as
// `note_and_word_titles_under_an_arabic_set_read_in_their_own_direction` fakes it (#1145).
browserTest('a_help_card_title_that_quotes_an_arabic_phrase_is_in_the_arabic_face', async () => {
  await withApp(async ({ page }) => {
    await page.route('**/api/v1/helps/passage', async (route) => {
      const reply = await (await route.fetch()).json();
      const note = reply.value.notes.value.items.find((n) => n.quote);
      Object.assign(note, { panes: [], quote: 'بولس' });
      await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(reply) });
    });
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
    await page.getByTestId('understand-unit-s1').waitFor();
    const title = (card) => card.locator(':scope > p');
    const arabic = title(page.getByTestId('helps-note').filter({ hasText: 'بولس' }));
    await arabic.waitFor();
    assert.equal(await direction(arabic), 'rtl');
    assert.match(await font(arabic), /^["']?Amiri/, 'the Arabic title is in the Arabic face');
    const english = title(page.getByTestId('helps-note').filter({ hasText: 'of the chosen people' }));
    assert.doesNotMatch(await font(english), /Amiri/, 'an English title keeps its face');
  }, { scenario: 'en-pins' });
});
