// J34 (#952): review a foreign Burrito before adding its new books to an existing project.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, catalog, until, withApp } from './kit.mjs';
import { filesOf, zipped } from './burrito-fixtures.mjs';

const en = { ...catalog('en'), ...JSON.parse(fs.readFileSync(path.join(REPO, 'crates/tc-ui/assets/i18n-rebuild/en.json'), 'utf8')) };

async function createUsfmProject(page, { name, language, code, file }) {
  await page.getByTestId('add-project').click();
  await page.getByTestId('add-project-bible').click();
  await page.getByTestId('nb-start-usfm').click();
  await page.getByTestId('nb-usfm-input').setInputFiles(file);
  await until('the initial book is read', async () => !(await page.getByTestId('nb-usfm-next').isDisabled()));
  await page.getByTestId('nb-usfm-next').click();
  await page.getByLabel(en['newBible.name']).fill(name);
  await page.getByLabel(en['newBible.langName']).fill(language);
  await page.getByLabel(en['newBible.code'], { exact: true }).fill(code);
  await page.getByLabel(en['newBible.name']).click();
  await page.getByRole('button', { name: en['newBible.create'], exact: true }).click();
  await page.getByTestId('ab-burrito-option').waitFor();
}

browserTest('J34. Review a Burrito, cancel without writing, then add only its missing book with sidecars while keeping the receiving project details and versification', async () => {
  const source = filesOf(path.join(REPO, 'fixtures/tc4/sample-burrito'));
  const vrs = JSON.parse(source['ingredients/vrs.json']);
  vrs.maxVerses.TIT.push('1');
  vrs.mappedVerses['TIT 1:1'] = 'TIT 1:2';
  source['ingredients/vrs.json'] = Buffer.from(JSON.stringify(vrs));
  source['ingredients/TIT.usfm'] = Buffer.concat([source['ingredients/TIT.usfm'], Buffer.from('\n\\c 4\n\\p\n\\v 1 An additional chapter.\n')]);
  const metadata = JSON.parse(source['metadata.json']);
  for (const name of ['ingredients/vrs.json', 'ingredients/TIT.usfm']) {
    metadata.ingredients[name].checksum = { md5: crypto.createHash('md5').update(source[name]).digest('hex') };
    metadata.ingredients[name].size = source[name].length;
  }
  source['metadata.json'] = Buffer.from(JSON.stringify(metadata));
  if (process.env.TC4_VRS_ZIP) fs.writeFileSync(process.env.TC4_VRS_ZIP, zipped('different-numbering.zip', source).buffer);
  await withApp(async ({ page, env }) => {
    await createUsfmProject(page, {
      name: 'Existing J34', language: 'Kanuri', code: 'kr',
      file: { name: 'JON.usfm', mimeType: 'text/plain', buffer: source['ingredients/JON.usfm'] },
    });
    const folder = path.join(env.projectsDir, 'existing_j34');
    const file = (name) => fs.readFileSync(path.join(folder, name));
    const kept = ['ingredients/JON.usfm', 'ingredients/vrs.json', 'ingredients/checking/resources.json', 'ingredients/checking/settings.json'];
    const before = Object.fromEntries(kept.map((name) => [name, file(name)]));
    const details = JSON.parse(file('metadata.json'));
    const pick = async () => {
      await page.getByTestId('ab-burrito-option').click();
      await page.getByTestId('ab-burrito-input').setInputFiles(zipped('more-books.zip', source));
      await page.getByTestId('ab-burrito-review').waitFor();
    };
    await pick();
    if (process.env.TC4_REVIEW_SCREENSHOT) await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT, fullPage: true });
    assert.equal(await page.getByTestId('ab-burrito-details').isVisible(), false);
    const visibleReview = await page.getByTestId('ab-burrito-review').innerText();
    assert.ok(visibleReview.includes(en['addBook.burritoVrsKeep']), 'the project numbering policy is visible before Add');
    const referencePreview = page.getByTestId('ab-burrito-reference-preview');
    assert.equal(await referencePreview.isVisible(), true);
    const references = await referencePreview.innerText();
    assert.ok(references.includes(en['addBook.burritoMissingRef'].replace('{reference}', 'TIT 4:1')), references);
    assert.ok(references.includes(en['addBook.burritoMappedRef'].replace('{reference}', 'TIT 1:1').replace('{targets}', 'TIT 1:2')), references);
    for (const name of kept) assert.deepEqual(file(name), before[name], `reviewing keeps ${name}`);
    await page.getByTestId('ab-burrito-toggle-details').click();
    assert.equal(await page.getByTestId('ab-burrito-details').isVisible(), true);
    const review = await page.getByTestId('ab-burrito-review').textContent();
    assert.match(review, /Existing J34/);
    assert.match(review, /Kanuri/);
    assert.match(review, /Equipo Ejemplo/);
    assert.match(review, /TIT 4:1/);
    const detailedWords = await page.getByTestId('ab-burrito-details').innerText();
    assert.match(detailedWords, /Scripture Burrito: CC BY-SA 4\.0, Equipo Ejemplo/);
    assert.doesNotMatch(detailedWords, /Copyright and license: Copyright and license/);
    assert.ok(review.includes(en['addBook.burritoSourceReview']));
    assert.match(await page.getByTestId('ab-burrito-existing').textContent(), /Jonah/);
    assert.equal(await page.getByTestId('ab-burrito-book-JON').count(), 0);
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')), false);
    await page.getByRole('button', { name: en['addBook.back'], exact: true }).click();
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')), false, 'Back imported nothing');
    for (const name of kept) assert.deepEqual(file(name), before[name], `cancelling keeps ${name}`);
    await pick();
    const checkbox = page.getByTestId('ab-burrito-book-TIT').locator('input[type=checkbox]');
    assert.equal(await checkbox.isChecked(), false, 'a ZIP never preselects a book');
    await checkbox.uncheck();
    await until('nothing selected disables Add', () => page.getByTestId('ab-burrito-add').isDisabled());
    await checkbox.check();
    await until('Titus selected enables Add', async () => !(await page.getByTestId('ab-burrito-add').isDisabled()));
    if (process.env.TC4_REVIEW_SCREENSHOT) await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, "-books.png"), fullPage: true });
    await page.getByTestId('ab-burrito-add').click();
    await page.getByTestId('ab-burrito-review').waitFor({ state: 'hidden' });
    await page.getByTestId('project-existing_j34').getByTestId('book-tile-TIT').waitFor();
    await until('Titus is written', () => fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')));
    assert.deepEqual(file('ingredients/TIT.usfm'), source['ingredients/TIT.usfm'], 'the incoming verse text and numbers are not remapped');
    assert.equal(JSON.parse(file('ingredients/vrs.json')).maxVerses.TIT.length, 3, 'the receiving project keeps its three-chapter versification');
    for (const name of kept) assert.deepEqual(file(name), before[name], `the project keeps ${name}`);
    const after = JSON.parse(file('metadata.json'));
    for (const field of ['identification', 'languages', 'copyright']) assert.deepEqual(after[field], details[field], `the project keeps ${field}`);
    for (const sidecar of ['alignments', 'translationNotes', 'translationWords']) assert.ok(fs.existsSync(path.join(folder, `ingredients/checking/${sidecar}/TIT.json`)), sidecar);
  });
});

browserTest('J34. A project with only Genesis adds only the explicitly selected Titus from a two-book ZIP', async () => {
  const source = filesOf(path.join(REPO, 'fixtures/tc4/sample-burrito'));
  await withApp(async ({ page, env }) => {
    await createUsfmProject(page, {
      name: 'Genesis J34', language: 'English', code: 'en',
      file: path.join(REPO, 'fixtures/tc4/test-fixtures/en_ult/GEN-1.usfm'),
    });
    await page.getByTestId('ab-burrito-option').click();
    const folder = path.join(env.projectsDir, 'genesis_j34');
    const genesis = fs.readFileSync(path.join(folder, 'ingredients/GEN.usfm'));
    await page.getByTestId('ab-burrito-input').setInputFiles(zipped('two-books.zip', source));
    const review = page.getByTestId('ab-burrito-review');
    await review.waitFor();
    const titus = page.getByTestId('ab-burrito-book-TIT').locator('input[type=checkbox]');
    const jonah = page.getByTestId('ab-burrito-book-JON').locator('input[type=checkbox]');
    const add = page.getByTestId('ab-burrito-add');
    assert.equal(await titus.isChecked(), false);
    assert.equal(await jonah.isChecked(), false);
    assert.equal(await add.isDisabled(), true);
    assert.equal(await page.getByTestId('ab-burrito-details').isVisible(), false);
    assert.doesNotMatch(await review.innerText(), /repoPath|settings\.ui|userSettings/);
    const books = await page.getByTestId('ab-burrito-books').boundingBox();
    assert.ok(books && books.y + books.height < page.viewportSize().height, 'book choices are visible without scrolling');
    await titus.check();
    await until('only Titus is selected', async () => (await add.textContent()).includes(en['addBook.burritoAddSelected'].replace('{n}', '1')));
    if (process.env.TC4_REVIEW_SCREENSHOT) await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, '-genesis.png'), fullPage: true });
    await page.getByTestId('ab-burrito-toggle-details').click();
    assert.equal(await page.getByTestId('ab-burrito-details').isVisible(), true);
    const details = await page.getByTestId('ab-burrito-details').innerText();
    assert.match(details, /Preferred source/);
    assert.match(details, /Translation Notes/);
    assert.match(details, /v66/);
    assert.match(details, /Reading panes and tool preferences/);
    assert.doesNotMatch(details, /repoPath|\bsha\b|Fallback\.|Primary\.|settings\.ui|paneSettings|toolsSettings|[a-f0-9]{40}|\{\"/);
    if (process.env.TC4_REVIEW_SCREENSHOT) {
      await page.getByText('Preferred source · Translation Notes', { exact: true }).scrollIntoViewIfNeeded();
      await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, '-sources.png'), fullPage: true });
      await page.getByText('Reading panes and tool preferences', { exact: true }).scrollIntoViewIfNeeded();
      await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, '-preferences.png'), fullPage: true });
    }
    await page.getByTestId('ab-burrito-toggle-details').click();
    assert.equal(await titus.isChecked(), true, 'opening details preserves the choice');
    assert.equal(await jonah.isChecked(), false);
    await add.click();
    await review.waitFor({ state: 'hidden' });
    await page.getByTestId('project-genesis_j34').getByTestId('book-tile-TIT').waitFor();
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/JON.usfm')), false, 'the unselected book is not imported');
    assert.deepEqual(fs.readFileSync(path.join(folder, 'ingredients/GEN.usfm')), genesis);
    assert.deepEqual(fs.readFileSync(path.join(folder, 'ingredients/TIT.usfm')), source['ingredients/TIT.usfm']);
  });
});

browserTest('J34. Equal schemes still warn about an out-of-scheme verse before adding', async () => {
  const source = filesOf(path.join(REPO, 'fixtures/tc4/sample-burrito'));
  source['ingredients/TIT.usfm'] = Buffer.concat([source['ingredients/TIT.usfm'], Buffer.from('\n\\c 4\n\\p\n\\v 1 An additional chapter.\n')]);
  const metadata = JSON.parse(source['metadata.json']);
  metadata.ingredients['ingredients/TIT.usfm'].checksum = { md5: crypto.createHash('md5').update(source['ingredients/TIT.usfm']).digest('hex') };
  metadata.ingredients['ingredients/TIT.usfm'].size = source['ingredients/TIT.usfm'].length;
  source['metadata.json'] = Buffer.from(JSON.stringify(metadata));
  await withApp(async ({ page, env }) => {
    await createUsfmProject(page, {
      name: 'Equal J34', language: 'English', code: 'en',
      file: path.join(REPO, 'fixtures/tc4/test-fixtures/en_ult/GEN-1.usfm'),
    });
    const folder = path.join(env.projectsDir, 'equal_j34');
    const kept = ['ingredients/GEN.usfm', 'ingredients/vrs.json', 'ingredients/checking/resources.json', 'ingredients/checking/settings.json'];
    const before = Object.fromEntries(kept.map((name) => [name, fs.readFileSync(path.join(folder, name))]));
    assert.deepEqual(JSON.parse(before['ingredients/vrs.json']), JSON.parse(source['ingredients/vrs.json']), 'the two schemes actually match');
    await page.getByTestId('ab-burrito-option').click();
    await page.getByTestId('ab-burrito-input').setInputFiles(zipped('equal-scheme-extra-verse.zip', source));
    await page.getByTestId('ab-burrito-review').waitFor();
    assert.equal(await page.getByTestId('ab-burrito-details').isVisible(), false);
    const preview = page.getByTestId('ab-burrito-reference-preview');
    assert.equal(await preview.isVisible(), true);
    assert.equal(await preview.innerText(), en['addBook.burritoMissingRef'].replace('{reference}', 'TIT 4:1'));
    if (process.env.TC4_REVIEW_SCREENSHOT) await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, '-equal.png'), fullPage: true });
    assert.equal(await page.getByTestId('ab-burrito-add').isDisabled(), true);
    await page.getByTestId('ab-burrito-book-TIT').locator('input[type=checkbox]').check();
    await page.getByTestId('ab-burrito-add').click();
    await page.getByTestId('project-equal_j34').getByTestId('book-tile-TIT').waitFor();
    assert.deepEqual(fs.readFileSync(path.join(folder, 'ingredients/TIT.usfm')), source['ingredients/TIT.usfm']);
    for (const name of kept) assert.deepEqual(fs.readFileSync(path.join(folder, name)), before[name], `the project keeps ${name}`);
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/JON.usfm')), false);
  });
});

browserTest('J34. A failed re-review keeps the completed and refused book outcomes visible', async () => {
  const source = filesOf(path.join(REPO, 'fixtures/tc4/sample-burrito'));
  await withApp(async ({ page, env, allow }) => {
    allow(/net::ERR_FAILED/);
    await createUsfmProject(page, {
      name: 'Partial J34', language: 'English', code: 'en',
      file: path.join(REPO, 'fixtures/tc4/test-fixtures/en_ult/GEN-1.usfm'),
    });
    await page.getByTestId('ab-burrito-option').click();
    await page.getByTestId('ab-burrito-input').setInputFiles(zipped('partial.zip', source));
    await page.getByTestId('ab-burrito-review').waitFor();
    await page.getByTestId('ab-burrito-book-TIT').locator('input[type=checkbox]').check();
    await page.getByTestId('ab-burrito-book-JON').locator('input[type=checkbox]').check();
    let failedReview = false;
    await page.route('**/api/v1/create/reviewBurritoBooks', async (route) => {
      await route.abort('failed');
      failedReview = true;
    });
    const reason = 'Injected book write failure';
    await page.route('**/api/v1/create/addBurritoBooks', async (route) => {
      const request = route.request().postDataJSON();
      // Write Titus through the actual API; the other book is an injected failed write.
      const response = await route.fetch({ postData: { ...request, books: ['TIT'] } });
      const reply = await response.json();
      assert.equal(reply.type, 'ok');
      assert.equal(reply.value.type, 'added');
      reply.value.value.rows.push({ name: 'JON', outcome: { type: 'notAdded', value: { reason } } });
      await route.fulfill({ response, json: reply });
    });
    await page.getByTestId('ab-burrito-add').click();
    await until('the follow-up review failed', () => failedReview);
    await until('the add has finished', () => page.getByTestId('ab-burrito-add').isEnabled());
    const words = await page.getByRole('dialog').innerText();
    assert.ok(words.includes(en['addBook.burritoSomeAdded'].replace('{books}', 'Titus')), words);
    assert.ok(words.includes(reason), words);
    const folder = path.join(env.projectsDir, 'partial_j34');
    assert.deepEqual(fs.readFileSync(path.join(folder, 'ingredients/TIT.usfm')), source['ingredients/TIT.usfm']);
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/JON.usfm')), false);
  });
});
