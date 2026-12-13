// A Bible project in Arabic, right to left, made through the page as J1 makes one: shared by the
// journeys that read an Arabic project (`rtl-project.test.mjs`, `scripture-look.test.mjs`).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { catalog, until } from './kit.mjs';

const en = catalog('en');

/** The project folders on this computer. */
export const listed = (env) => fs.readdirSync(env.projectsDir).filter((name) => !name.startsWith('.')).sort();

// Titus 1 in Arabic (Van Dyck), three verses: enough for a book the app takes whole.
export const TITUS = Buffer.from([
  '\\id TIT',
  '\\usfm 3.0',
  '\\h تيطس',
  '\\mt تيطس',
  '\\c 1',
  '\\p',
  '\\v 1 بولس عبد الله',
  '\\v 2 على رجاء الحياة الأبدية',
  '\\v 3 وإنما أظهر كلمته في أوقاتها الخاصة',
  '',
].join('\n'));

/** A new Bible in Arabic, right to left, as J1 fills it, with Titus from `TITUS`. */
export async function createArabicTitus(page, env) {
  const before = listed(env);
  await page.getByTestId('add-project').click();
  await page.getByTestId('add-project-bible').click();
  await page.getByTestId('nb-start-blank').click();
  await page.getByLabel(en['newBible.langName']).waitFor();
  await page.getByLabel(en['newBible.name']).fill('Arabic Titus');
  await page.getByLabel(en['newBible.langName']).fill('العربية');
  await page.getByLabel(en['newBible.code'], { exact: true }).click(); // leaving the field closes its suggestions
  await page.getByLabel(en['newBible.code'], { exact: true }).fill('ar');
  await page.getByRole('button', { name: en['wizard.rtl'] }).click();
  await page.getByRole('button', { name: en['newBible.create'] }).click();
  await page.getByTestId('ab-usfm-option').click();
  await page.getByTestId('ab-usfm-input').setInputFiles([{ name: 'TIT.usfm', mimeType: 'text/plain', buffer: TITUS }]);
  const row = page.getByTestId('ab-usfm-file');
  await until('the file is read as valid', async () => (await row.count()) === 1 && (await row.getAttribute('data-status')) === 'valid');
  await page.getByTestId('ab-usfm-add').click();
  await page.getByTestId('ab-usfm').waitFor({ state: 'detached' });
  const [folder, ...more] = listed(env).filter((name) => !before.includes(name));
  assert.deepEqual(more, [], 'exactly one new project folder');
  await page.getByTestId(`project-${folder}`).getByTestId('book-tile-TIT').waitFor();
  return folder;
}
