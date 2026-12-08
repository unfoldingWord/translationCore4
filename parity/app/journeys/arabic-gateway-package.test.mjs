// #1139 (J2, J4, J5, J16): a project whose gateway is BSOJ's Arabic package reads its Arabic
// Bibles right to left, in Arabic and in the Arabic face, from the package on disk to the screen,
// with no reply changed on the way: Understand's passage, the helps panel's simplified Bible,
// Translate's source column, Check's gateway and simplified cards and its quote heading, and
// Align's gateway lens. The package is the whole of Titus from `ar_avd` v6.9 (the literal
// Bible) and `ar_arst` v4.9 (the simplified one), in `fixtures/tc4/test-fixtures/resources/`.
// The same rig proves the edges: a heading of the original quote keeps Greek or Hebrew, and a book
// the package lacks reads its English fallback as English.
//
// With TC4_EVIDENCE set to a folder, each screen is also saved there as a screenshot.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_EVIDENCE=target/evidence/1139 \
//     node --test parity/app/journeys/arabic-gateway-package.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, until, withApp } from './kit.mjs';
import { assertEnds, drawn } from './quote-ends.mjs';

const BIBLE = 'sample_burrito';
const RESOURCE_SLICES = path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', 'resources');
const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => fs.writeFileSync(file, JSON.stringify(value, null, 2));

/** The scenario's state with BSOJ's package as the project's primary gateway: its literal Bible
 * (`ar_avd`) as the only source pane (`glt`) and its simplified Bible (`ar_arst`) in the primary
 * set, both sideloaded as burritos of Titus. The helps stay the English fallback's. With
 * `literal` false, the literal Bible is pinned and not on the computer. With `book`, the Titus
 * slices are relabelled as that book, so the package lacks Titus. */
const arabicPackage = ({ literal = true, book = 'TIT' } = {}) => (state) => {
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
  writeJson(file, pins);
  writeJson(records, installed);
};

/** The installer's English literal Bible (`en_ult` v92, `bundle/en/`), which a gateway pane falls
 * back to on a book its own Bible lacks (#1048), sideloaded with its Titus alone. */
const bundledEnglishLiteral = (state) => {
  const zip = path.join(REPO, 'bundle', 'en', 'en_ult_v92.sb.zip');
  const entry = (name) => execFileSync('unzip', ['-p', zip, `en_ult/${name}`], { maxBuffer: 1 << 26 });
  const metadata = JSON.parse(entry('metadata.json'));
  const to = path.join(state, 'repos', '_local_', '_sideloaded_', 'en_ult_v92');
  fs.mkdirSync(path.join(to, 'ingredients'), { recursive: true });
  metadata.ingredients = { 'ingredients/TIT.usfm': metadata.ingredients['ingredients/TIT.usfm'] };
  writeJson(path.join(to, 'metadata.json'), metadata);
  fs.writeFileSync(path.join(to, 'ingredients', 'TIT.usfm'), entry('ingredients/TIT.usfm'));
  const records = path.join(state, 'client_settings', 'uw-tc4.json');
  const installed = readJson(records);
  installed.installedResources['_local_/_sideloaded_/en_ult_v92'] = {
    repoPath: 'git.door43.org/unfoldingWord/en_ult',
    version: 'v92',
    sha: metadata.identification.primary.dcs['unfoldingWord/en_ult'].revision,
    flavor: 'scripture/textTranslation',
  };
  writeJson(records, installed);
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
  assert.equal(await direction(locator), 'ltr', `${where}: direction`);
  const lang = await locator.getAttribute('lang');
  assert.ok(lang === null || lang === 'en', `${where}: lang ${lang}`);
  assert.match(await font(locator), /Charis/, `${where}: the scripture face`);
  assert.doesNotMatch(await font(locator), /Amiri/, `${where}: not the Arabic face`);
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
    bundledEnglishLiteral(state);
  } });
});

// The same screens on the English gateway read as they did: left to right, in Charis SIL.
browserTest('an_english_gateway_reads_left_to_right_on_the_same_screens', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openTitus(page);
    await page.getByRole('tab', { name: 'UST', exact: true }).click();
    await readsEnglish(page.getByTestId('understand-simplified').locator('p'), 'helps Bible box');
    await openTool(page, 'translationNotes');
    await readsEnglish(page.getByTestId('ult-pane-text'), 'Check gateway card');
    await readsEnglish(page.getByTestId('simplified-pane-text'), 'Check simplified card');
    const heading = await headingOf(page, /[A-Za-z]/);
    await readsEnglish(heading, 'Check quote heading');
  }, { scenario: 'en-pins' });
});
