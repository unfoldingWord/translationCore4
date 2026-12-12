// #1139 (J2, J4, J5, J16): a project whose gateway is BSOJ's Arabic package reads its Arabic
// Bibles right to left, in Arabic and in the Arabic face, from the package on disk to the screen,
// with no reply changed on the way: Understand's passage, the helps panel's simplified Bible,
// Translate's source column, Check's gateway and simplified cards and its quote heading, and
// Align's gateway lens. The package is the whole of Titus from `ar_avd` v6.9 (the literal
// Bible) and `ar_arst` v4.9 (the simplified one), in `fixtures/tc4/test-fixtures/resources/`.
// #1145 (J2, J4): with the package's helps installed too (`ar_tn` v6.1, `ar_twl` v6, `ar_tw` v5
// and `ar_ta` v3 for Titus, `ar_tq` v4 for 1 Timothy, the same folder), the helps panel's cards
// and articles and Check's note and Academy drawer read right to left and in Arabic, from their
// package.
// The edges are proved beside it: a heading of the original quote keeps Greek (this package) or
// Hebrew (Jonah on the English gateway), and a book the package lacks reads its English fallback
// as English.
//
// With TC4_EVIDENCE set to a folder, each screen is also saved there as a screenshot.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_EVIDENCE=target/evidence/1139 \
//     node --test parity/app/journeys/arabic-gateway-package.test.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { sideloadBundledHelps } from '../bundled-helps.mjs';
import { REPO } from '../env-rust.mjs';
import { applyLanguage, browserTest, until, withApp } from './kit.mjs';
import { assertEnds, drawn } from './quote-ends.mjs';

const BIBLE = 'sample_burrito';
const RESOURCE_SLICES = path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', 'resources');
const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => fs.writeFileSync(file, JSON.stringify(value, null, 2));

/** Each helps slot of BSOJ's package: its fixture folder, which holds the export's own tree. */
const HELPS = [
  ['ar_tn', 'v6.1', 'translationNotes'],
  ['ar_twl', 'v6', 'translationWordsLinks'],
  ['ar_tq', 'v4', 'translationQuestions'],
  ['ar_tw', 'v5', 'translationWords'],
  ['ar_ta', 'v3', 'translationAcademy'],
];

/** The scenario's state with BSOJ's package as the project's primary gateway: its literal Bible
 * (`ar_avd`) as the only source pane (`glt`) and its simplified Bible (`ar_arst`) in the primary
 * set, both sideloaded as burritos of Titus. The helps stay the English fallback's, unless
 * `helps`: then the primary set pins the package's Titus helps, sideloaded as they were
 * exported. With `literal` false, the literal Bible is pinned and not on the computer. With
 * `book`, the Titus slices are relabelled as that book, so the package lacks Titus. */
const arabicPackage = ({ literal = true, book = 'TIT', helps = false } = {}) => (state) => {
  const records = path.join(state, 'client_settings', 'uw-tc4.json');
  const installed = readJson(records);
  const slice = (repo, tag, install = true) => {
    const from = path.join(RESOURCE_SLICES, `${repo}@${tag}`);
    const metadata = readJson(path.join(from, 'metadata.json'));
    const pin = {
      repoPath: `git.door43.org/BSOJ/${repo}`,
      version: tag,
      sha: metadata.identification.primary.dcs[`BSOJ/${repo}`].revision,
      flavor: 'scripture/textTranslation',
    };
    if (!install) return pin;
    const to = path.join(state, 'repos', '_local_', '_sideloaded_', repo);
    fs.mkdirSync(path.join(to, 'ingredients'), { recursive: true });
    const ingredient = { ...metadata.ingredients['ingredients/TIT.usfm'], scope: { [book]: [] } };
    metadata.ingredients = { [`ingredients/${book}.usfm`]: ingredient };
    writeJson(path.join(to, 'metadata.json'), metadata);
    fs.copyFileSync(path.join(from, 'TIT.usfm'), path.join(to, 'ingredients', `${book}.usfm`));
    installed.installedResources[`_local_/_sideloaded_/${repo}`] = pin;
    return pin;
  };
  const file = path.join(state, 'repos', '_local_', '_local_', BIBLE, 'ingredients', 'checking', 'resources.json');
  const pins = readJson(file);
  pins.languageSets.primary.gatewayLanguage = { languageId: 'ar', owner: 'BSOJ' };
  pins.languageSets.primary.simplifiedText = slice('ar_arst', 'v4.9');
  pins.extraScripture = [{ id: 'glt', ...slice('ar_avd', 'v6.9', literal) }];
  if (helps) {
    // The scenario's saved Titus checks were made under the English pins; a project whose
    // primary helps are BSOJ's would have its own.
    for (const tool of ['translationNotes', 'translationWords']) {
      fs.rmSync(path.join(state, 'repos', '_local_', '_local_', BIBLE, 'ingredients', 'checking', tool, 'TIT.json'));
    }
    for (const [repo, tag, slot] of HELPS) {
      const from = path.join(RESOURCE_SLICES, `${repo}@${tag}`);
      const metadata = readJson(path.join(from, 'metadata.json'));
      const flavor = metadata.type.flavorType;
      const pin = {
        repoPath: `git.door43.org/BSOJ/${repo}`,
        version: tag,
        sha: metadata.identification.primary.dcs[`BSOJ/${repo}`].revision,
        flavor: `${flavor.name}/${flavor.flavor.name}`,
      };
      fs.cpSync(from, path.join(state, 'repos', '_local_', '_sideloaded_', repo), { recursive: true });
      installed.installedResources[`_local_/_sideloaded_/${repo}`] = pin;
      pins.languageSets.primary[slot] = pin;
    }
  }
  writeJson(file, pins);
  writeJson(records, installed);
};

/** The project with a 1 Timothy of its own, where BSOJ's questions are (it has no Arabic Titus
 * questions): the sample's Titus relabelled, listed in its metadata like its other books. */
const withFirstTimothy = (state) => {
  const project = path.join(state, 'repos', '_local_', '_local_', BIBLE);
  const book = Buffer.from(fs.readFileSync(path.join(project, 'ingredients', 'TIT.usfm'), 'utf8').replace('\\id TIT', '\\id 1TI'));
  fs.writeFileSync(path.join(project, 'ingredients', '1TI.usfm'), book);
  const metadata = readJson(path.join(project, 'metadata.json'));
  metadata.ingredients['ingredients/1TI.usfm'] = {
    checksum: { md5: crypto.createHash('md5').update(book).digest('hex') },
    mimeType: 'text/plain',
    size: book.length,
    scope: { '1TI': [] },
  };
  metadata.type.flavorType.currentScope['1TI'] = [];
  writeJson(path.join(project, 'metadata.json'), metadata);
};

/** The scenario's installed Translation Notes with Jonah's: v86's `JON.tsv` stands in for v91's,
 * its checksum and size recorded in the metadata. No English literal Bible holds Jonah here, so
 * no gateway words render a note's quote. */
const jonahNotes = (state) => {
  const notes = path.join(state, 'repos', '_local_', '_sideloaded_', 'en_tn');
  const bytes = fs.readFileSync(path.join(RESOURCE_SLICES, 'en_tn@v86', 'JON.tsv'));
  const metadata = readJson(path.join(notes, 'metadata.json'));
  Object.assign(metadata.ingredients['ingredients/JON.tsv'], {
    checksum: { md5: crypto.createHash('md5').update(bytes).digest('hex') },
    size: bytes.length,
  });
  writeJson(path.join(notes, 'metadata.json'), metadata);
  fs.writeFileSync(path.join(notes, 'ingredients', 'JON.tsv'), bytes);
};

const direction = (locator) => locator.evaluate((el) => getComputedStyle(el).direction);
const font = (locator) => locator.evaluate((el) => getComputedStyle(el).fontFamily);
const ARABIC_LETTER = /[؀-ۿ]/;

/** `locator` reads right to left, in Arabic, in the Arabic face, and shows Arabic letters. */
async function readsArabic(locator, where) {
  await locator.waitFor();
  assert.equal(await locator.getAttribute('dir'), 'rtl', `${where}: dir`);
  assert.equal(await direction(locator), 'rtl', `${where}: direction`);
  assert.equal(await locator.getAttribute('lang'), 'ar', `${where}: lang`);
  assert.match(await font(locator), /^["']?Amiri/, `${where}: the Arabic face`);
  assert.match(await locator.textContent(), ARABIC_LETTER, `${where}: Arabic text`);
}

/** `locator` reads left to right in English, in Charis SIL and not in the Arabic face. */
async function readsEnglish(locator, where) {
  await locator.waitFor();
  assert.equal(await locator.getAttribute('dir'), 'ltr', `${where}: dir`);
  assert.equal(await direction(locator), 'ltr', `${where}: direction`);
  const lang = await locator.getAttribute('lang');
  assert.ok(lang === null || lang === 'en', `${where}: lang ${lang}`);
  assert.match(await font(locator), /Charis/, `${where}: the scripture face`);
  assert.doesNotMatch(await font(locator), /Amiri/, `${where}: not the Arabic face`);
}

/** `locator` is laid out right to left and in Arabic, as its helps package says, in the
 * interface's face (helps keep `--font-ui`); with `letters`, it shows Arabic letters. */
async function readsArabicHelps(locator, where, { letters = true } = {}) {
  await locator.waitFor();
  assert.equal(await locator.getAttribute('dir'), 'rtl', `${where}: dir`);
  assert.equal(await direction(locator), 'rtl', `${where}: direction`);
  assert.equal(await locator.getAttribute('lang'), 'ar', `${where}: lang`);
  assert.doesNotMatch(await font(locator), /Amiri/, `${where}: the interface's face`);
  if (letters) assert.match(await locator.textContent(), ARABIC_LETTER, `${where}: Arabic text`);
}

async function evidence(page, name) {
  if (!process.env.TC4_EVIDENCE) return;
  fs.mkdirSync(process.env.TC4_EVIDENCE, { recursive: true });
  await page.screenshot({ path: path.join(process.env.TC4_EVIDENCE, `${name}.png`) });
}

async function openTitus(page) {
  await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
  await page.getByTestId('understand-unit-s1').waitFor();
}

async function openTool(page, tool) {
  await page.getByRole('tab', { name: 'Check', exact: true }).click();
  await page.getByTestId(`open-${tool}`).click();
  await page.getByTestId('check-quote').waitFor();
}

// INV-TW-GATEWAY-TITLE, INV-TW-GATEWAY-ORDER: package bytes to the rail, with no
// intercepted replies. The interface language never chooses the article collation.
function arabicTarget(state) {
  const project = path.join(state, 'repos', '_local_', '_local_', BIBLE);
  const file = 'ingredients/TIT.usfm';
  const text = fs.readFileSync(path.join(RESOURCE_SLICES, 'ar_avd@v6.9', 'TIT.usfm'));
  fs.writeFileSync(path.join(project, file), text);
  const meta = readJson(path.join(project, 'metadata.json'));
  meta.languages = [{ tag: 'ar', name: { en: 'Arabic' }, scriptDirection: 'rtl' }];
  Object.assign(meta.ingredients[file], { checksum: { md5: crypto.createHash('md5').update(text).digest('hex') }, size: text.length });
  writeJson(path.join(project, 'metadata.json'), meta);
}

for (const [gateway, locale] of [['ar', 'en'], ['ar', 'ar'], ['en', 'en']]) {
  browserTest(`word_groups_use_${gateway}_titles_and_collation_under_${locale}_interface`, async () => {
    await withApp(async ({ page, env }) => {
      await openTitus(page);
      await openTool(page, 'translationWords');
      if (locale !== 'en') await applyLanguage(page, locale);
      const at = (await env.call('app/hello', {})).sessions[0].at;
      const list = { tool: 'translationWords', unit: { type: 'book', value: 'TIT' } };
      const view = await env.call('check/open', { at, list, since: null });
      const titleOf = (slug) => view.groupTitles[view.terms.indexOf(slug)];
      assert.equal(titleOf('paul'), gateway === 'ar' ? 'بولس، شاول' : 'Paul, Saul');
      assert.equal(titleOf('god'), gateway === 'ar' ? 'الله، إله' : 'God');
      for (const slug of ['paul', 'god']) {
        const row = view.rows.value.find((row) => row.term === view.terms.indexOf(slug));
        const item = await env.call('check/item', { at, list, index: row.index });
        assert.equal(item.article.title, titleOf(slug), 'the Learn more link uses the same title');
      }
      const collator = new Intl.Collator(gateway);
      for (let i = 1; i < view.groupTitles.length; i += 1) {
        assert.ok(collator.compare(view.groupTitles[i - 1], view.groupTitles[i]) <= 0,
          `INV-TW-GATEWAY-ORDER: ${view.groupTitles[i - 1]} before ${view.groupTitles[i]}`);
      }
      if (gateway === 'ar') {
        for (const [a, b] of [['envy', 'zealous'], ['receive', 'holy'], ['shame', 'sin'], ['god', 'faithful']]) {
          assert.ok(view.terms.indexOf(a) >= 0 && view.terms.indexOf(a) < view.terms.indexOf(b), `${a} before ${b}`);
        }
        const arabic = view.groupTitles.filter((t) => /\p{Script=Arabic}/u.test(t));
        const latin = view.groupTitles.filter((t) => !/\p{Script=Arabic}/u.test(t));
        assert.equal(arabic[0], titleOf('believe'));
        // The committed TWL v6 slice differs from the issue's earlier TWL v5.1 list.
        assert.equal(latin.length, 13);
        assert.deepEqual(view.groupTitles, [...arabic, ...latin]);
      }
      const headings = page.getByTestId('rail-group-title');
      assert.deepEqual(await headings.allTextContents(), view.groupTitles, 'headings show titles alone in served order');
      const paul = page.getByTestId('rail-group').filter({ has: page.getByTestId('rail-group-title').filter({ hasText: titleOf('paul') }) });
      const text = paul.getByTestId('rail-group-title');
      assert.equal(await text.getAttribute('dir'), 'auto');
      assert.deepEqual(await text.evaluate((el) => {
        const css = getComputedStyle(el);
        return [css.direction, css.letterSpacing, css.textTransform];
      }), [gateway === 'ar' ? 'rtl' : 'ltr', 'normal', 'none']);
      await paul.scrollIntoViewIfNeeded();
      await evidence(page, `word-rail-${gateway}-${locale}`);
    }, { scenario: 'en-pins', editState: (state) => {
      if (gateway === 'ar') arabicPackage({ helps: true })(state);
      arabicTarget(state);
    } });
  });
}

browserTest('j22_word_groups_use_the_arabic_gateway_titles_and_order', async () => {
  await withApp(async ({ page, env }) => {
    const obs = env.projectId('_local_/_local_/sample_burrito_obs');
    await page.getByTestId(`project-${obs}`).getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();
    await openTool(page, 'translationWords');
    const at = (await env.call('app/hello', {})).sessions[0].at;
    const view = await env.call('check/open', { at, list: { tool: 'translationWords', unit: { type: 'story', value: 1 } }, since: null });
    assert.equal(view.groupTitles[view.terms.indexOf('god')], 'الله، إله');
    const collation = new Intl.Collator('ar');
    for (let i = 1; i < view.groupTitles.length; i += 1) {
      assert.ok(collation.compare(view.groupTitles[i - 1], view.groupTitles[i]) <= 0, 'INV-TW-GATEWAY-ORDER: OBS');
    }
    assert.deepEqual(await page.getByTestId('rail-group-title').allTextContents(), view.groupTitles);
    await evidence(page, 'word-rail-obs-ar');
  }, { scenario: 'en-pins', editState: (state) => {
    arabicPackage({ helps: true })(state);
    const resources = (project) => path.join(state, 'repos', '_local_', '_local_', project, 'ingredients', 'checking', 'resources.json');
    const bible = readJson(resources(BIBLE));
    const file = resources('sample_burrito_obs');
    const pins = readJson(file);
    pins.languageSets.primary.gatewayLanguage = bible.languageSets.primary.gatewayLanguage;
    pins.languageSets.primary.translationWords = bible.languageSets.primary.translationWords;
    writeJson(file, pins);
  } });
});

browserTest('long_word_titles_fit_a_virtual_rail_without_covering_its_rows', async () => {
  await withApp(async ({ page }) => {
    let longTitle;
    await page.route('**/api/v1/check/open', async (route) => {
      const response = await route.fetch();
      const reply = await response.json();
      const view = reply.value;
      longTitle = view.groupTitles.reduce((longest, title) => title.length > longest.length ? title : longest, '');
      // The package's own rows, repeated to exercise the large-book renderer.
      const rows = view.rows.value;
      view.start = rows.find((row) => row.term === view.groupTitles.indexOf(longTitle)).index;
      view.rows.value = Array.from({ length: rows.length * 3 }, (_, index) => ({ ...rows[index % rows.length], index }));
      view.progress.total = view.rows.value.length;
      await route.fulfill({ response, json: reply });
    });
    await openTitus(page);
    await openTool(page, 'translationWords');
    const title = page.getByTestId('rail-group-title').filter({ hasText: longTitle });
    await title.waitFor();
    const heading = page.getByTestId('rail-group').filter({ has: title });
    assert.ok((await title.textContent()).length > 30, 'the real Arabic title needs more than one line');
    const [textBox, headBox] = await Promise.all([title.boundingBox(), heading.boundingBox()]);
    assert.ok(textBox.height <= headBox.height, 'INV-TW-GATEWAY-TITLE: a long title fits its virtual heading');
    assert.equal(await page.getByTestId('check-list').evaluate((el) => el.scrollWidth <= el.clientWidth), true, 'the heading and its count fit the rail width');
    assert.equal(await title.getAttribute('title'), await title.textContent(), 'the full title remains available');
    await evidence(page, 'word-rail-virtual-ar');
  }, { scenario: 'en-pins', editState: arabicPackage({ helps: true }) });
});

for (const missing of ['heading', 'articles']) {
  browserTest(`word_group_falls_back_to_slug_without_${missing}`, async () => {
    await withApp(async ({ page, env }) => {
      await openTitus(page);
      await openTool(page, 'translationWords');
      const at = (await env.call('app/hello', {})).sessions[0].at;
      const view = await env.call('check/open', { at, list: { tool: 'translationWords', unit: { type: 'book', value: 'TIT' } }, since: null });
      assert.equal(view.groupTitles[view.terms.indexOf('paul')], 'paul');
      assert.ok(view.groupTitles.every((title, i) => i === 0 || new Intl.Collator('en').compare(view.groupTitles[i - 1], title) <= 0));
      if (missing === 'articles') assert.deepEqual(view.groupTitles, view.terms);
      assert.deepEqual(await page.getByTestId('rail-group-title').allTextContents(), view.groupTitles);
    }, { scenario: 'en-pins', editState: (state) => {
      const dir = path.join(state, 'repos', '_local_', '_sideloaded_', 'en_tw');
      if (missing === 'articles') {
        const file = path.join(state, 'repos', '_local_', '_local_', BIBLE, 'ingredients', 'checking', 'resources.json');
        const pins = readJson(file);
        for (const set of Object.values(pins.languageSets)) if (set) delete set.translationWords;
        writeJson(file, pins);
      } else {
        const file = 'ingredients/payload/names/paul.md';
        const bytes = Buffer.from(fs.readFileSync(path.join(dir, file), 'utf8').replace(/^# .*\r?\n/, ''));
        fs.writeFileSync(path.join(dir, file), bytes);
        const meta = readJson(path.join(dir, 'metadata.json'));
        Object.assign(meta.ingredients[file], { checksum: { md5: crypto.createHash('md5').update(bytes).digest('hex') }, size: bytes.length });
        writeJson(path.join(dir, 'metadata.json'), meta);
      }
    } });
  });
}

/** The check heading's phrase, once a check with `text` in it is shown. */
async function headingOf(page, text) {
  const rows = page.locator('[data-testid="check-list"] [data-rail-index]');
  const heading = page.getByTestId('check-quote').locator('bdi');
  for (let i = 0; i < (await rows.count()); i += 1) {
    await rows.nth(i).click();
    await until('the check shows', async () => (await page.getByTestId('check-quote').getAttribute('data-check-index')) === String(i));
    if (text.test(await heading.textContent())) return heading;
  }
  throw new Error(`no check is headed by ${text}`);
}

browserTest('arabic_gateway_package_from_package_to_screen', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openTitus(page);

    // J2: Understand's passage and the helps panel's simplified Bible.
    await readsArabic(page.getByTestId('understand-unit-s1').locator('p').first(), 'Understand passage');
    await page.getByRole('tab', { name: 'ARST', exact: true }).click();
    await readsArabic(page.getByTestId('understand-simplified').locator('p'), 'helps Bible box');
    await evidence(page, 'understand-and-helps-bible-box');

    // The Arabic face is the bundled one, loaded and in use, not a face of the computer's.
    await until('the Arabic face loads', () => page.evaluate(() => [...document.fonts]
      .some((face) => face.family.replace(/["']/g, '') === 'Amiri' && face.status === 'loaded')));

    // J16: Translate's source column.
    await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
    await readsArabic(page.getByTestId('draft-source-text').first(), 'Translate source');
    await evidence(page, 'translate');

    // J4: Check's gateway and simplified cards, and a heading of the gateway Bible's words.
    await openTool(page, 'translationNotes');
    await readsArabic(page.getByTestId('ult-pane-text'), 'Check gateway card');
    await readsArabic(page.getByTestId('simplified-pane-text'), 'Check simplified card');
    const orig = page.getByTestId('orig-pane-text');
    assert.equal(await orig.getAttribute('lang'), 'el', 'the original keeps its language');
    assert.doesNotMatch(await font(orig), /Amiri/, 'the original keeps its face');
    const heading = await headingOf(page, ARABIC_LETTER);
    await readsArabic(heading, 'Check quote heading');
    // #1075 under the English interface: the phrase reads right to left, “ stays at the left end
    // and ” at the right, so the text's first mark (”) is drawn at the right.
    await page.evaluate(() => document.fonts.ready);
    assertEnds(await page.getByTestId('check-quote').evaluate(drawn), {
      open: '\u{201D}', close: '\u{201C}', ends: ['right', 'left'], where: 'the Arabic heading',
    });
    await evidence(page, 'check');

    // J5: Align's gateway lens and the gateway words heading its cards.
    await page.getByRole('tab', { name: 'Check', exact: true }).click();
    await page.getByTestId('open-align').click();
    await page.getByTestId('align-bank').waitFor();
    const lens = page.getByTestId('align-ref-text').locator('p');
    await until('the gateway lens', async () => (await lens.getAttribute('lang')) === 'ar');
    await readsArabic(lens, 'Align gateway lens');
    assert.equal(await direction(page.getByTestId('align-bank')), 'ltr', 'the translation keeps its own direction');
    await evidence(page, 'align');
  }, { scenario: 'en-pins', editState: arabicPackage() });
});

// #1145 (J2, J4): BSOJ's helps, from the package on disk to the screen, with no reply changed on
// the way.
browserTest('arabic_helps_from_package_to_screen', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openTitus(page);

    // J2: the helps panel's cards and articles.
    await readsArabicHelps(page.getByTestId('helps-note').first(), 'notes card');
    await page.getByRole('tab', { name: 'Words', exact: true }).click();
    const word = page.getByTestId('helps-word').first();
    await readsArabicHelps(word, 'words card');
    await word.getByText('Read the article').click();
    await readsArabicHelps(page.getByTestId('understand-article'), 'translationWords article');
    await evidence(page, 'helps-words-article');
    await page.getByTestId('helps-article-close').click();

    // J4: Check's note card and its Academy drawer.
    await openTool(page, 'translationNotes');
    await readsArabicHelps(page.getByTestId('check-note-text'), 'Check note card');
    await page.getByTestId('open-academy').click();
    await readsArabicHelps(page.getByTestId('academy-drawer').getByTestId('article-panel'), 'Academy drawer');
    await evidence(page, 'check-academy-drawer');
  }, { scenario: 'en-pins', editState: arabicPackage({ helps: true }) });
});

// #1145 (J2): BSOJ's questions, on 1 Timothy, where it has them. The package's Bibles hold
// Titus only, so they are relabelled as 1 Timothy to give Understand a passage; the questions
// are the package's own 1 Timothy questions.
browserTest('arabic_questions_from_package_to_screen', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /1 Timothy/ }).click();
    await page.getByTestId('understand-unit-s1').waitFor();
    await page.getByRole('tab', { name: 'Questions', exact: true }).click();
    await readsArabicHelps(page.getByTestId('understand-question').first(), 'questions card');
    await evidence(page, 'helps-questions');
  }, { scenario: 'en-pins', editState: (state) => {
    arabicPackage({ book: '1TI', helps: true })(state);
    withFirstTimothy(state);
  } });
});

// With the literal Bible not on the computer, no gateway words render a quote: the heading is
// the original quote, in Greek and in the Greek face, not the Arabic one.
browserTest('a_heading_of_the_original_quote_reads_in_greek', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    // Understand has no passage to show without the Bible: the book opens straight to Check.
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
    await openTool(page, 'translationNotes');
    const heading = await headingOf(page, /[\u0370-\u03FF\u1F00-\u1FFF]/u);
    assert.equal(await heading.getAttribute('lang'), 'el');
    assert.equal(await heading.getAttribute('dir'), 'ltr');
    assert.match(await font(heading), /^["']?Noto Serif/, 'the Greek face');
    assert.doesNotMatch(await font(heading), /Amiri/);
    // #1075 under the English interface: a left-to-right phrase, “ at its left end.
    await page.evaluate(() => document.fonts.ready);
    assertEnds(await page.getByTestId('check-quote').evaluate(drawn), {
      open: '\u{201C}', close: '\u{201D}', ends: ['left', 'right'], where: 'the Greek heading',
    });
    await evidence(page, 'check-original-quote');
  }, { scenario: 'en-pins', editState: arabicPackage({ literal: false }) });
});

// In an Old Testament book with no gateway words to render a quote, the heading is the original
// quote in Hebrew: right to left, `hbo`, in the Hebrew face, its marks at its two ends.
browserTest('a_heading_of_the_original_quote_reads_in_hebrew', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Jonah/ }).click();
    await openTool(page, 'translationNotes');
    const heading = await headingOf(page, /[\u0590-\u05FF]/u);
    assert.equal(await heading.getAttribute('lang'), 'hbo');
    assert.equal(await heading.getAttribute('dir'), 'rtl');
    assert.equal(await direction(heading), 'rtl');
    assert.match(await font(heading), /^["']?Noto Serif Hebrew/, 'the Hebrew face');
    // #1075 under the English interface, as for the Arabic heading.
    await page.evaluate(() => document.fonts.ready);
    assertEnds(await page.getByTestId('check-quote').evaluate(drawn), {
      open: '\u{201D}', close: '\u{201C}', ends: ['right', 'left'], where: 'the Hebrew heading',
    });
    await evidence(page, 'check-hebrew-original-quote');
  }, { scenario: 'en-pins', editState: jonahNotes });
});

// On a book the Arabic package lacks, the screens show the English Bible (#1048) and read it as
// English. Check's simplified card shows only the package's own simplified Bible: here, none.
browserTest('a_book_the_arabic_package_lacks_reads_its_english_fallback_as_english', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openTitus(page);
    await readsEnglish(page.getByTestId('understand-unit-s1').locator('p').first(), 'Understand passage');
    await page.getByRole('tab', { name: 'UST', exact: true }).click();
    await readsEnglish(page.getByTestId('understand-simplified').locator('p'), 'helps Bible box');
    await openTool(page, 'translationNotes');
    await readsEnglish(page.getByTestId('ult-pane-text'), 'Check gateway card');
    assert.equal(await page.getByTestId('simplified-pane-text').count(), 0, 'no simplified card');
    await readsEnglish(await headingOf(page, /[A-Za-z]/), 'Check quote heading');
    await evidence(page, 'check-english-fallback');
  }, { scenario: 'en-pins', editState: (state) => {
    arabicPackage({ book: 'JON' })(state);
    // The English Bibles a gateway pane falls back to are the installer's (#1048).
    sideloadBundledHelps(state);
  } });
});

// The same screens on the English gateway read as they did: left to right, in Charis SIL.
browserTest('an_english_gateway_reads_left_to_right_on_the_same_screens', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openTitus(page);
    // #1145: the English helps read left to right, in English.
    const note = page.getByTestId('helps-note').first();
    await note.waitFor();
    assert.deepEqual([await note.getAttribute('dir'), await note.getAttribute('lang')], ['ltr', 'en'], 'notes card');
    await page.getByRole('tab', { name: 'UST', exact: true }).click();
    await readsEnglish(page.getByTestId('understand-simplified').locator('p'), 'helps Bible box');
    await openTool(page, 'translationNotes');
    const checkNote = page.getByTestId('check-note-text');
    await checkNote.waitFor();
    assert.deepEqual([await checkNote.getAttribute('dir'), await checkNote.getAttribute('lang')], ['ltr', 'en'], 'Check note card');
    await readsEnglish(page.getByTestId('ult-pane-text'), 'Check gateway card');
    await readsEnglish(page.getByTestId('simplified-pane-text'), 'Check simplified card');
    const heading = await headingOf(page, /[A-Za-z]/);
    await readsEnglish(heading, 'Check quote heading');
  }, { scenario: 'en-pins' });
});
