// #1147 (J2, J4, J5, J16): a project whose gateway is translationCore-Create-BCS's Hindi package
// reads its Hindi Bibles in Hindi, left to right, in the bundled Noto Serif Devanagari, from the
// package on disk to the screen, with no reply changed on the way: Understand's passage, the
// helps panel's simplified Bible, Translate's source column, Check's gateway and simplified cards
// and its quote heading, and Align's gateway lens. The package is the whole of Titus from
// `hi_glt` v8 (the literal Bible) and `hi_gst` v8 (the simplified one), in
// `fixtures/tc4/test-fixtures/resources/`. The six other Indic faces are proved by tc-ui's
// `an_indic_text_is_set_in_the_noto_serif_face_of_its_script`.
//
// With TC4_EVIDENCE set to a folder, each screen is also saved there as a screenshot.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app TC4_EVIDENCE=target/evidence/1147 \
//     node --test parity/app/journeys/hindi-gateway-package.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, until, withApp } from './kit.mjs';

const BIBLE = 'sample_burrito';
const OWNER = 'translationCore-Create-BCS';
const FACE = 'Noto Serif Devanagari';
const RESOURCE_SLICES = path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', 'resources');
const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, value) => fs.writeFileSync(file, JSON.stringify(value, null, 2));

/** The scenario's state with the Hindi package as the project's primary gateway: its literal
 * Bible (`hi_glt`) as the only source pane (`glt`) and its simplified Bible (`hi_gst`) in the
 * primary set, both sideloaded as burritos of Titus. The helps stay the English fallback's. */
const hindiPackage = (state) => {
  const records = path.join(state, 'client_settings', 'uw-tc4.json');
  const installed = readJson(records);
  const slice = (repo, tag) => {
    const from = path.join(RESOURCE_SLICES, `${repo}@${tag}`);
    const metadata = readJson(path.join(from, 'metadata.json'));
    const pin = {
      repoPath: `git.door43.org/${OWNER}/${repo}`,
      version: tag,
      sha: metadata.identification.primary.dcs[`${OWNER}/${repo}`].revision,
      flavor: 'scripture/textTranslation',
    };
    const to = path.join(state, 'repos', '_local_', '_sideloaded_', repo);
    fs.mkdirSync(path.join(to, 'ingredients'), { recursive: true });
    metadata.ingredients = { 'ingredients/TIT.usfm': metadata.ingredients['ingredients/TIT.usfm'] };
    writeJson(path.join(to, 'metadata.json'), metadata);
    fs.copyFileSync(path.join(from, 'TIT.usfm'), path.join(to, 'ingredients', 'TIT.usfm'));
    installed.installedResources[`_local_/_sideloaded_/${repo}`] = pin;
    return pin;
  };
  const file = path.join(state, 'repos', '_local_', '_local_', BIBLE, 'ingredients', 'checking', 'resources.json');
  const pins = readJson(file);
  pins.languageSets.primary.gatewayLanguage = { languageId: 'hi', owner: OWNER };
  pins.languageSets.primary.simplifiedText = slice('hi_gst', 'v8');
  pins.extraScripture = [{ id: 'glt', ...slice('hi_glt', 'v8') }];
  writeJson(file, pins);
  writeJson(records, installed);
};

const font = (locator) => locator.evaluate((el) => getComputedStyle(el).fontFamily);
const DEVANAGARI_LETTER = /[ऀ-ॿ]/u;

/** `locator` reads left to right, in Hindi, in the bundled Devanagari face, loaded, at its own
 * size, and shows Devanagari letters. */
async function readsHindi(page, locator, where) {
  await locator.waitFor();
  assert.equal(await locator.getAttribute('dir'), 'ltr', `${where}: dir`);
  assert.equal(await locator.evaluate((el) => getComputedStyle(el).direction), 'ltr', `${where}: direction`);
  assert.equal(await locator.getAttribute('lang'), 'hi', `${where}: lang`);
  assert.match(await font(locator), new RegExp(`^["']?${FACE}["']?,`), `${where}: the Devanagari face`);
  assert.match(await locator.textContent(), DEVANAGARI_LETTER, `${where}: Devanagari text`);
  // At the step's own size: an Indic face takes no size adjust (Birch, 2026-12-08).
  assert.equal(await locator.evaluate((el) => getComputedStyle(el).fontSizeAdjust), 'none', `${where}: size adjust`);
  // The face is the bundled one, loaded and in use, not a face of the computer's.
  await until(`${where}: ${FACE} loads`, () => page.evaluate((family) => [...document.fonts]
    .some((face) => face.family.replace(/["']/g, '') === family && face.status === 'loaded'), FACE));
}

async function evidence(page, name) {
  if (!process.env.TC4_EVIDENCE) return;
  fs.mkdirSync(process.env.TC4_EVIDENCE, { recursive: true });
  await page.screenshot({ path: path.join(process.env.TC4_EVIDENCE, `${name}.png`) });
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

browserTest('hindi_gateway_package_from_package_to_screen', async () => {
  await withApp(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.getByTestId(`project-${BIBLE}`).getByRole('button', { name: /Titus/ }).click();
    await page.getByTestId('understand-unit-s1').waitFor();

    // J2: Understand's passage and the helps panel's simplified Bible.
    await readsHindi(page, page.getByTestId('understand-unit-s1').locator('p').first(), 'Understand passage');
    await page.getByRole('tab', { name: 'HGST', exact: true }).click();
    await readsHindi(page, page.getByTestId('understand-simplified').locator('p'), 'helps Bible box');
    await evidence(page, 'understand-and-helps-bible-box');

    // J16: Translate's source column.
    await page.getByTestId('mode-switch').getByRole('tab', { name: 'Translate' }).click();
    await readsHindi(page, page.getByTestId('draft-source-text').first(), 'Translate source');
    await evidence(page, 'translate');

    // J4: Check's gateway and simplified cards, and a heading of the gateway Bible's words.
    await page.getByRole('tab', { name: 'Check', exact: true }).click();
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-quote').waitFor();
    await readsHindi(page, page.getByTestId('ult-pane-text'), 'Check gateway card');
    await readsHindi(page, page.getByTestId('simplified-pane-text'), 'Check simplified card');
    const orig = page.getByTestId('orig-pane-text');
    assert.equal(await orig.getAttribute('lang'), 'el', 'the original keeps its language');
    assert.doesNotMatch(await font(orig), new RegExp(FACE), 'the original keeps its face');
    await readsHindi(page, await headingOf(page, DEVANAGARI_LETTER), 'Check quote heading');
    await evidence(page, 'check');

    // J5: Align's gateway lens.
    // On release/4.1 the Check tab inside a tool stays in the tool (#854 is 4.2 work), so the way
    // back to the tools list is its button.
    await page.getByTestId('check-back').click();
    await page.getByTestId('open-align').click();
    await page.getByTestId('align-bank').waitFor();
    const lens = page.getByTestId('align-ref-text').locator('p');
    await until('the gateway lens', async () => (await lens.getAttribute('lang')) === 'hi');
    await readsHindi(page, lens, 'Align gateway lens');
    await evidence(page, 'align');
  }, { scenario: 'en-pins', editState: hindiPackage });
});
