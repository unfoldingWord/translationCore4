// J32 (#952): review a foreign Burrito before adding its new books to an existing project.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { browserTest, catalog, until, withApp } from './kit.mjs';
import { filesOf, zipped } from './burrito-fixtures.mjs';

const en = { ...catalog('en'), ...JSON.parse(fs.readFileSync(path.join(REPO, 'crates/tc-ui/assets/i18n-rebuild/en.json'), 'utf8')) };

browserTest('J32. Review a Burrito, cancel without writing, then add only its missing book with sidecars while keeping the receiving project details and versification', async () => {
  const source = filesOf(path.join(REPO, 'fixtures/tc4/sample-burrito'));
  const vrs = JSON.parse(source['ingredients/vrs.json']);
  vrs.maxVerses.TIT.push('1');
  source['ingredients/vrs.json'] = Buffer.from(JSON.stringify(vrs));
  source['ingredients/TIT.usfm'] = Buffer.concat([source['ingredients/TIT.usfm'], Buffer.from('\n\\c 4\n\\p\n\\v 1 An additional chapter.\n')]);
  const metadata = JSON.parse(source['metadata.json']);
  for (const name of ['ingredients/vrs.json', 'ingredients/TIT.usfm']) {
    metadata.ingredients[name].checksum = { md5: crypto.createHash('md5').update(source[name]).digest('hex') };
    metadata.ingredients[name].size = source[name].length;
  }
  source['metadata.json'] = Buffer.from(JSON.stringify(metadata));
  await withApp(async ({ page, env }) => {
    await page.getByTestId('add-project').click();
    await page.getByTestId('add-project-bible').click();
    await page.getByTestId('nb-start-usfm').click();
    await page.getByTestId('nb-usfm-input').setInputFiles({ name: 'JON.usfm', mimeType: 'text/plain', buffer: source['ingredients/JON.usfm'] });
    await until('Jonah is read', async () => !(await page.getByTestId('nb-usfm-next').isDisabled()));
    await page.getByTestId('nb-usfm-next').click();
    await page.getByLabel(en['newBible.name']).fill('Existing J32');
    await page.getByLabel(en['newBible.langName']).fill('Kanuri');
    await page.getByLabel(en['newBible.code'], { exact: true }).fill('kr');
    await page.getByLabel(en['newBible.name']).click();
    await page.getByRole('button', { name: en['newBible.create'], exact: true }).click();
    await page.getByTestId('ab-burrito-option').waitFor();
    const folder = path.join(env.projectsDir, 'existing_j32');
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
    const review = await page.getByTestId('ab-burrito-review').textContent();
    assert.match(review, /Existing J32/);
    assert.match(review, /Kanuri/);
    assert.match(review, /Equipo Ejemplo/);
    assert.match(review, /TIT 4:1/);
    assert.ok(review.includes(en['addBook.burritoSourceReview']));
    assert.match(await page.getByTestId('ab-burrito-existing').textContent(), /Jonah/);
    assert.equal(await page.getByTestId('ab-burrito-book-JON').count(), 0);
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')), false);
    await page.getByRole('button', { name: en['addBook.back'], exact: true }).click();
    assert.equal(fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')), false, 'Back imported nothing');
    await pick();
    const checkbox = page.getByTestId('ab-burrito-book-TIT').locator('input[type=checkbox]');
    await checkbox.uncheck();
    await until('nothing selected disables Add', () => page.getByTestId('ab-burrito-add').isDisabled());
    await checkbox.check();
    await until('Titus selected enables Add', async () => !(await page.getByTestId('ab-burrito-add').isDisabled()));
    if (process.env.TC4_REVIEW_SCREENSHOT) await page.screenshot({ path: process.env.TC4_REVIEW_SCREENSHOT.replace(/\.png$/, "-books.png"), fullPage: true });
    await page.getByTestId('ab-burrito-add').click();
    await page.getByTestId('ab-burrito-review').waitFor({ state: 'hidden' });
    await page.getByTestId('project-existing_j32').getByTestId('book-tile-TIT').waitFor();
    await until('Titus is written', () => fs.existsSync(path.join(folder, 'ingredients/TIT.usfm')));
    assert.deepEqual(file('ingredients/TIT.usfm'), source['ingredients/TIT.usfm']);
    for (const name of kept) assert.deepEqual(file(name), before[name], `the project keeps ${name}`);
    const after = JSON.parse(file('metadata.json'));
    for (const field of ['identification', 'languages', 'copyright']) assert.deepEqual(after[field], details[field], `the project keeps ${field}`);
    for (const sidecar of ['alignments', 'translationNotes', 'translationWords']) assert.ok(fs.existsSync(path.join(folder, `ingredients/checking/${sidecar}/TIT.json`)), sidecar);
  });
});
