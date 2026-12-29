// Create a project, add books and save settings (C6), through the app on the store: tC4's J1
// (a Bible with one book), J20 (Open Bible Stories), `language-tags` (a code a project cannot
// hold is refused with its reason and leaves nothing; regional and private-use codes are kept),
// and `settings-contract` (a new project's settings are the presentation fields only; a Save
// from a Home card writes the direction and the font). The server's side of each is tested in
// tc-app (crates/tc-app/tests/app/create.rs); this file is what a person sees and does.
//
//   TC4_BIN=target/debug/tc4 TC4_UI=target/tc-ui-app node --test parity/app/journeys/create.test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { REPO } from '../env-rust.mjs';
import { sideloadBundledHelps } from '../bundled-helps.mjs';
import { browserTest, catalog, settled, until, withApp } from './kit.mjs';

const en = catalog('en');
const rebuilt = JSON.parse(fs.readFileSync(path.join(REPO, 'crates', 'tc-ui', 'assets', 'i18n-rebuild', 'en.json'), 'utf8'));
const read = (env, ...parts) => fs.readFileSync(path.join(env.projectsDir, ...parts), 'utf8');
const json = (env, ...parts) => JSON.parse(read(env, ...parts));
// A story project keeps its stories under `ingredients/content/` (STORAGE.md, the 1.1 capsules).
const STORY_INGREDIENT = /^ingredients\/content\/\d{2}\.md$/;
const story = (env, folder, file) => read(env, folder, 'ingredients', 'content', file);
const listed = (env) => fs.readdirSync(env.projectsDir).filter((name) => !name.startsWith('.')).sort();
const fixture = (...parts) => path.join(REPO, 'fixtures', 'tc4', 'test-fixtures', ...parts);

const nameField = (page, obs = false) => page.getByLabel(obs ? 'Project name' : 'Bible name');
const codeField = (page) => page.getByLabel('Code', { exact: true });
const languageField = (page) => page.getByLabel('Language name');

async function openNew(page, which) {
  await page.getByTestId('add-project').click();
  await page.getByTestId(`add-project-${which}`).click();
  await page.getByTestId(which === 'bible' ? 'nb-start-blank' : 'no-start-blank').click();
  await languageField(page).waitFor();
}

async function fill(page, { obs = false, name, language, code, dir = 'Left to right' }) {
  await nameField(page, obs).fill(name);
  await languageField(page).fill(language);
  await codeField(page).click(); // leaving the field closes its suggestions
  await codeField(page).fill(code);
  await page.getByRole('button', { name: dir }).click();
}

const createBible = (page) => page.getByRole('button', { name: en['newBible.create'] });
const createStories = (page) => page.getByRole('button', { name: en['newObs.create'] });

browserTest('J1: a Bible is created with its language and direction, then a blank book makes it a valid project', async () => {
  await withApp(async ({ page, env }) => {
    const before = listed(env);
    await openNew(page, 'bible');
    await fill(page, { name: 'Equipo Rig — Tito', language: 'Español', code: 'es_419!' });
    // A language code a project cannot hold is refused in words, and leaves nothing behind.
    await createBible(page).click();
    const alert = page.getByRole('alert');
    await alert.waitFor();
    assert.match(await alert.textContent(), /language code/i);
    assert.deepEqual(listed(env), before, 'the refused create made no folder');
    // The corrected code creates it, and Add a book follows.
    await codeField(page).fill('es-419');
    await createBible(page).click();
    await page.getByRole('button', { name: en['addBook.blankTitle'] }).click();
    await page.getByRole('combobox', { name: en['addBook.book'], exact: true }).click();
    await page.getByRole('option', { name: 'Titus' }).click();
    await page.getByRole('button', { name: en['addBook.create'] }).click();
    await page.getByTestId('understand').waitFor();
    await page.getByRole('heading', { name: 'Titus 1', exact: true }).waitFor();

    const created = listed(env).filter((name) => !before.includes(name));
    assert.deepEqual(created, ['equipo_rig_tito'], 'exactly one new project folder');
    const [folder] = created;
    assert.ok(fs.existsSync(path.join(env.projectsDir, folder, 'ingredients', 'tc', 'project.json')));
    const meta = json(env, folder, 'metadata.json');
    assert.equal(meta.languages[0].tag, 'es-419');
    assert.equal(meta.languages[0].name.en, 'Español');
    assert.equal(meta.identification.name.en, 'Equipo Rig — Tito');
    assert.ok(meta.ingredients['ingredients/TIT.usfm'], 'metadata lists the book');
    // The book is the stub book: three chapters, a stub for every verse, the paragraphs of the
    // source, no \ts and no alignment markup.
    const titus = read(env, folder, 'ingredients', 'TIT.usfm');
    assert.equal((titus.match(/^\\c /gm) ?? []).length, 3);
    assert.match(titus, /^\\v 1 ___$/m);
    assert.match(titus, /^\\p$/m);
    assert.doesNotMatch(titus, /\\ts|\\zaln/);
    assert.ok(json(env, folder, 'ingredients', 'vrs.json').maxVerses.TIT, 'the versification is written');
    const pins = json(env, folder, 'ingredients', 'checking', 'resources.json');
    assert.equal(pins.schemaVersion, 2);
    assert.deepEqual(pins.languageSets.primary, pins.languageSets.fallback, 'no gateway chosen yet');
    assert.equal(pins.extraScripture.find((e) => e.id === 'ult').version, 'v92');
    // The settings contract: the presentation fields, and no checking language.
    const settings = json(env, folder, 'ingredients', 'checking', 'settings.json');
    assert.deepEqual(Object.keys(settings).sort(), ['languageName', 'schemaVersion', 'textDirection', 'textFont']);
    assert.equal(settings.textDirection, 'ltr');
    assert.equal(settings.languageName, 'Español');
  }, { editState: sideloadBundledHelps });
});

browserTest('J20: Open Bible Stories are created with fifty stories, and Home shows the project at 0%', async () => {
  await withApp(async ({ page, env }) => {
    const before = listed(env);
    await openNew(page, 'obs');
    await fill(page, { obs: true, name: 'Equipo Rig — Historias', language: 'Español', code: 'es' });
    await createStories(page).click();
    const [folder] = await until('the project folder', () => {
      const made = listed(env).filter((name) => !before.includes(name));
      return made.length ? made : null;
    });
    assert.equal(folder, 'equipo_rig_historias');
    const card = page.getByTestId(`project-${folder}`);
    await card.waitFor();
    assert.equal(await card.getByTestId('obs-marker').textContent(), 'OBS');
    await until('0% drafted', async () => (await card.getByTestId('obs-progress').textContent()).includes('0%'));
    assert.equal(await card.getByRole('button', { name: en['home.addBookTile'] }).count(), 0, 'stories have no book to add');
    const stories = fs.readdirSync(path.join(env.projectsDir, folder, 'ingredients', 'content')).filter((n) => /^\d\d\.md$/.test(n));
    assert.equal(stories.length, 50);
    const meta = json(env, folder, 'metadata.json');
    assert.equal(meta.type.flavorType.name, 'gloss');
    assert.deepEqual(meta.type.flavorType.flavor, { name: 'textStories' });
    assert.ok(meta.localizedNames);
    assert.equal(meta.identification.name.en, 'Equipo Rig — Historias');
    const settings = json(env, folder, 'ingredients', 'checking', 'settings.json');
    assert.deepEqual(Object.keys(settings).sort(), ['languageName', 'schemaVersion', 'textDirection', 'textFont']);
    assert.equal(settings.textDirection, 'ltr');
  });
});

browserTest('language-tags: a regional or private-use code is kept whole with its name, and an invalid one is refused with nothing left', async () => {
  await withApp(async ({ page, env }) => {
    const created = async (name, language, code) => {
      const before = listed(env);
      await page.goto('about:blank');
      await env.load(page, { locale: 'en' });
      await openNew(page, 'obs');
      await fill(page, { obs: true, name, language, code });
      await createStories(page).click();
      const [folder] = await until('the project folder', () => {
        const made = listed(env).filter((n) => !before.includes(n));
        return made.length ? made : null;
      });
      await page.getByTestId(`project-${folder}`).waitFor();
      return json(env, folder, 'metadata.json').languages[0];
    };
    // An invalid code: the reason shows, and no folder or staging folder is left.
    const before = listed(env);
    await openNew(page, 'obs');
    await fill(page, { obs: true, name: 'Historias', language: 'Español', code: 'es_419!' });
    await createStories(page).click();
    await page.getByRole('alert').waitFor();
    await settled(page);
    assert.deepEqual(listed(env), before);
    assert.equal(fs.readdirSync(env.projectsDir).filter((n) => n.startsWith('.staging')).length, 0);
    await page.keyboard.press('Escape');
    // A code a Burrito cannot hold is offered adjusted, with the Door43 code kept beside it (Q35).
    const regional = await created('Historias es', 'Español', 'es-419');
    assert.equal(regional.tag, 'es-419');
    assert.equal(regional.name.en, 'Español');
    const private_ = await created('Historias abc', 'Abc Language', 'x-abc');
    assert.equal(private_.tag, 'x-abc');
    assert.equal(private_.name.en, 'Abc Language');
  });
});

browserTest('Add a book from USFM files: each file shows what it is, a held book is refused in its row, and the rest are added whole', async () => {
  await withApp(async ({ page, env }) => {
    const project = 'sample_burrito';
    const card = page.getByTestId(`project-${project}`);
    await card.getByRole('button', { name: en['home.addBookTile'] }).click();
    await page.getByTestId('ab-usfm-option').click();
    // Titus is in the project; Genesis 1 is not.
    await page.getByTestId('ab-usfm-input').setInputFiles([
      fixture('en_ult', 'TIT.usfm'),
      fixture('en_ult', 'GEN-1.usfm'),
    ]);
    const rows = page.getByTestId('ab-usfm-file');
    await until('both files are read', async () => (await rows.count()) === 2 && !(await page.getByText(rebuilt['addBook.usfmReading']).count()));
    assert.equal(await rows.nth(0).getAttribute('data-status'), 'refused');
    assert.equal(await rows.nth(0).textContent(), `TIT.usfm${rebuilt['addBook.usfmExistsUpdate'].replace('{name}', 'Titus')}✕`);
    assert.equal(await rows.nth(1).getAttribute('data-status'), 'valid');
    // The label stays "Add book" with one valid file; a removed file leaves the list.
    const add = page.getByTestId('ab-usfm-add');
    assert.equal(await add.textContent(), en['addBook.addOne']);
    await rows.nth(0).getByRole('button', { name: en['importer.files.remove'] }).click();
    assert.equal(await rows.count(), 1);
    await add.click();
    await page.getByTestId('ab-usfm').waitFor({ state: 'detached' });
    await card.getByTestId('book-tile-GEN').waitFor();
    // The book is in whole, with its alignments split out of the verses.
    const gen = read(env, project, 'ingredients', 'GEN.usfm');
    assert.match(gen, /^\\c 1$/m);
    assert.doesNotMatch(gen, /\\zaln/);
    assert.ok(fs.existsSync(path.join(env.projectsDir, project, 'ingredients', 'checking', 'alignments', 'GEN.json')));
  });
});

browserTest('settings-contract: Save from a Home card writes the direction and the font, and the dialog reads them back', async () => {
  await withApp(async ({ page, env }) => {
    const project = 'sample_burrito';
    const settings = () => page.getByTestId(`project-${project}`).getByRole('button', { name: en['home.settings'], exact: true });
    await settings().click();
    const save = page.getByRole('button', { name: en['settings.save'] });
    await until('Save is enabled once the values came', () => save.isEnabled());
    await page.getByRole('button', { name: en['wizard.rtl'] }).click();
    await page.getByRole('combobox', { name: en['newBible.font'] }).click();
    await page.getByRole('option', { name: 'Charis SIL' }).click();
    await save.click();
    await page.getByRole('button', { name: en['settings.save'] }).waitFor({ state: 'detached' });
    const written = json(env, project, 'ingredients', 'checking', 'settings.json');
    assert.equal(written.textDirection, 'rtl');
    assert.equal(written.textFont, 'Charis SIL');
    assert.ok(!('checkingLanguage' in written));
    await settings().click();
    await until('Save is enabled once the values came', () => save.isEnabled());
    assert.equal(await page.getByRole('button', { name: en['wizard.rtl'] }).getAttribute('data-selected'), 'true');
  });
});

function zipped(name, files) {
  const modules = process.env.PLAYWRIGHT_MODULE ? path.dirname(process.env.PLAYWRIGHT_MODULE) : path.join(REPO, 'parity', 'tc4-baseline', 'node_modules');
  const fflate = createRequire(import.meta.url)(path.join(modules, 'fflate'));
  const entries = Object.fromEntries(Object.entries(files).map(([at, text]) => [at, Buffer.from(text, 'utf8')]));
  return { name, mimeType: 'application/zip', buffer: Buffer.from(fflate.zipSync(entries)) };
}

const VALID_STORY_01 = `# 1. The Creation

![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)

In the beginning God created the heavens and the earth.

_A Bible story from: Genesis 1-2_
`;

const VALID_STORY_02 = `# 2. Sin Enters the World

![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-02-01.jpg)

Adam and Eve lived in the garden.

_A Bible story from: Genesis 3_
`;

browserTest('J32: create an OBS project from Markdown files refuses a damaged file with its line and creates a valid 50-story Burrito', async () => {
  await withApp(async ({ page, env }) => {
    const before = listed(env);
    await page.getByTestId('add-project').click();
    await page.getByTestId('add-project-obs').click();
    const markdownCard = page.getByTestId('no-start-markdown');
    await markdownCard.waitFor();
    assert.equal(await markdownCard.getByText(en['importer.kind.usfm.icon'], { exact: true }).count(), 0, 'Markdown start card must not show a USFM badge');
    assert.equal(await markdownCard.getByText(rebuilt['newObs.startMarkdownIcon'], { exact: true }).count(), 1, 'Markdown start card shows the MD badge');
    await markdownCard.click();

    await page.getByTestId('no-md-input').setInputFiles([
      { name: '01.md', mimeType: 'text/markdown', buffer: Buffer.from(VALID_STORY_01, 'utf8') },
      { name: '02.md', mimeType: 'text/markdown', buffer: Buffer.from('Not a title\n', 'utf8') },
    ]);

    const rows = page.getByTestId('no-md-file');
    // A row that is still reading also shows as valid, so wait for both answers, not the count.
    await until('both markdown files are reviewed', async () => (await rows.count()) === 2
      && !(await page.getByText(rebuilt['newObs.mdReading']).count())
      && (await rows.nth(1).getAttribute('data-status')) === 'refused');
    assert.equal(await rows.nth(0).getAttribute('data-status'), 'valid');
    assert.match(await rows.nth(1).textContent(), /line 1/);

    const next = page.getByTestId('no-md-next');
    assert.equal(await next.isEnabled(), false);

    // Removing the damaged file unblocks Next, leaving only the valid story.
    await rows.nth(1).getByRole('button', { name: en['importer.files.remove'] }).click();
    assert.equal(await rows.count(), 1);
    await until('Next enables once no refused files remain', () => next.isEnabled());
    await next.click();

    await page.getByTestId('no-md-summary').waitFor();
    await fill(page, { obs: true, name: 'Creation OBS', language: 'Spanish', code: 'es' });
    await createStories(page).click();

    const [folder] = await until('the created OBS folder', () => {
      const made = listed(env).filter((n) => !before.includes(n));
      return made.length ? made : null;
    });
    const card = page.getByTestId(`project-${folder}`);
    await card.waitFor();
    // The line shows "—" until Home has read the project's progress; only story 1 holds text.
    const drafted = new RegExp(en['home.drafted'].replace('{n}', '\\d+'));
    const line = await until('the card shows its progress', async () => {
      const text = await card.textContent();
      return drafted.test(text) ? text : null;
    });
    assert.match(line, new RegExp(en['home.inProgress'].replace('{n}', '1')));

    const metadata = json(env, folder, 'metadata.json');
    assert.equal(metadata.type.flavorType.flavor.name, 'textStories');
    assert.equal(Object.keys(metadata.ingredients).filter((k) => STORY_INGREDIENT.test(k)).length, 50);
    assert.match(story(env, folder, '01.md'), /In the beginning God created the heavens and the earth\./);
    assert.doesNotMatch(story(env, folder, '02.md'), /Adam and Eve/);
  });
});

browserTest('J32: create an OBS project from a Door43-like Markdown zip imports only NN.md stories', async () => {
  await withApp(async ({ page, env }) => {
    const before = listed(env);
    await page.getByTestId('add-project').click();
    await page.getByTestId('add-project-obs').click();
    const markdownCard = page.getByTestId('no-start-markdown');
    await markdownCard.waitFor();
    assert.equal(await markdownCard.getByText(en['importer.kind.usfm.icon'], { exact: true }).count(), 0, 'Markdown start card must not show a USFM badge');
    assert.equal(await markdownCard.getByText(rebuilt['newObs.startMarkdownIcon'], { exact: true }).count(), 1, 'Markdown start card shows the MD badge');
    await markdownCard.click();

    await page.getByTestId('no-md-input').setInputFiles(zipped('en_obs.zip', {
      'en_obs/content/01.md': VALID_STORY_01,
      'en_obs/content/02.md': VALID_STORY_02,
      'en_obs/README.md': '# Not a story\n',
      'en_obs/LICENSE.md': '# License\n',
      'en_obs/CONTRIBUTING.md': '# Contributing\n',
      'en_obs/content/_sidebar.md': '* [01](01.md)\n',
      'en_obs/content/front/title.md': 'Open Bible Stories\n',
    }));

    const rows = page.getByTestId('no-md-file');
    // One picked file is one row: the archive's row lists the two NN.md stories it holds.
    await until('the archive is reviewed', async () => (await rows.count()) === 1
      && !(await page.getByText(rebuilt['newObs.mdReading']).count()));
    assert.equal(await rows.nth(0).getAttribute('data-status'), 'valid');
    assert.match(await rows.nth(0).textContent(), /2 stories \(1, 2\)/);

    await page.getByTestId('no-md-next').click();
    await page.getByTestId('no-md-summary').waitFor();
    await fill(page, { obs: true, name: 'Zipped OBS', language: 'French', code: 'fr' });
    await createStories(page).click();

    const [folder] = await until('the zipped OBS folder', () => {
      const made = listed(env).filter((n) => !before.includes(n));
      return made.length ? made : null;
    });
    await page.getByTestId(`project-${folder}`).waitFor();
    assert.match(story(env, folder, '01.md'), /In the beginning God created/);
    assert.match(story(env, folder, '02.md'), /Adam and Eve lived in the garden\./);
  });
});

async function pickIndonesianGateway(page, obs = false) {
  const combo = page.getByTestId(obs ? 'no-gateway' : 'nb-gateway');
  await combo.waitFor();
  await combo.click();
  await page.getByPlaceholder(rebuilt['newBible.findGateway']).fill('Bahasa Indonesia');
  await page.getByRole('option', { name: /Bahasa Indonesia/ }).click();
  await until('Indonesian is selected', async () => (await combo.textContent()).includes('Bahasa Indonesia'));
}

async function seedIndonesian(env) {
  await env.door43.addGatewayPackage({
    owner: 'bahtraku',
    language: 'id',
    autonym: 'Bahasa Indonesia',
    direction: 'ltr',
    tag: 'v25',
    literalText: '\\id TIT\n\\c 1\n\\p\n\\v 1 Paulus, hamba Allah dan rasul Yesus Kristus.\n',
    obsText: '# 1. Penciptaan\n\n![OBS Image](https://cdn.door43.org/obs/jpg/360px/obs-en-01-01.jpg)\n\nPada mulanya Allah menciptakan langit dan bumi.\n\n_Sebuah cerita Alkitab dari: Kejadian 1-2_\n',
  });
}

browserTest('J1 (#1120): a Bible created with Indonesian chosen asks to go online when offline, downloads it, writes its pins, and Check shows its literal text', async () => {
  await withApp(async ({ page, env }) => {
    await seedIndonesian(env);
    const before = listed(env);
    await openNew(page, 'bible');
    await fill(page, { name: 'Alkitab Bahasa', language: 'Bahasa Indonesia', code: 'id' });
    await pickIndonesianGateway(page, false);
    await page.getByTestId('nb-gateway-will-download').waitFor();

    // With internet off, pressing Create asks to go online and creates nothing.
    await createBible(page).click();
    const ask = page.getByTestId('net-ask');
    await ask.waitFor();
    assert.equal(await ask.getAttribute('data-kind'), 'sources');
    assert.deepEqual(listed(env), before, 'INV-CREATE-GATEWAY-OFFLINE-GATED: nothing created before answering');

    await page.getByTestId('net-cancel').click();
    await ask.waitFor({ state: 'detached' });
    await settled(page);
    assert.deepEqual(listed(env), before, 'INV-CREATE-GATEWAY-OFFLINE-GATED: Not now creates nothing');

    // Confirming turns internet on, downloads Indonesian, creates the Bible, and opens Add a book.
    await createBible(page).click();
    await ask.waitFor();
    await page.getByTestId('net-confirm').click();
    await page.getByRole('button', { name: en['addBook.blankTitle'] }).waitFor({ timeout: 60_000 });
    await page.getByRole('button', { name: en['addBook.blankTitle'] }).click();
    await page.getByRole('combobox', { name: en['addBook.book'], exact: true }).click();
    await page.getByRole('option', { name: 'Titus' }).click();
    await page.getByRole('button', { name: en['addBook.create'] }).click();
    await page.getByTestId('understand').waitFor();

    const created = listed(env).filter((name) => !before.includes(name));
    assert.deepEqual(created, ['alkitab_bahasa']);
    const [folder] = created;
    const pins = json(env, folder, 'ingredients', 'checking', 'resources.json');
    assert.deepEqual(pins.languageSets.primary.gatewayLanguage, { languageId: 'id', owner: 'bahtraku' });
    assert.deepEqual(pins.languageSets.fallback.gatewayLanguage, { languageId: 'en', owner: 'unfoldingWord' });
    assert.ok(pins.extraScripture.some((p) => p.repoPath === 'git.door43.org/bahtraku/id_ult'));

    await page.getByRole('tab', { name: 'Check', exact: true }).click();
    await page.getByTestId('open-translationNotes').click();
    await page.getByTestId('check-quote').waitFor();
    await until('Check shows the Indonesian literal text', async () =>
      (await page.textContent('body')).includes('Paulus, hamba Allah'), 30_000);
  }, { door43: true });
});

browserTest('J20 (#1120): an OBS project created with Indonesian chosen downloads the package and writes its OBS pins', async () => {
  await withApp(async ({ page, env }) => {
    await seedIndonesian(env);
    const before = listed(env);
    await openNew(page, 'obs');
    await fill(page, { obs: true, name: 'Cerita Bahasa', language: 'Bahasa Indonesia', code: 'id' });
    await pickIndonesianGateway(page, true);
    await page.getByTestId('nb-gateway-will-download').waitFor();
    await createStories(page).click();
    await page.getByTestId('net-ask').waitFor();
    await page.getByTestId('net-confirm').click();

    const [folder] = await until('the Indonesian OBS folder', () => {
      const made = listed(env).filter((name) => !before.includes(name));
      return made.length ? made : null;
    }, 60_000);
    const card = page.getByTestId(`project-${folder}`);
    await card.waitFor();
    const pins = json(env, folder, 'ingredients', 'checking', 'resources.json');
    assert.deepEqual(pins.languageSets.primary.gatewayLanguage, { languageId: 'id', owner: 'bahtraku' });
    for (const slot of ['obs', 'obs-tn', 'obs-twl', 'translationWords', 'translationAcademy']) {
      assert.ok(
        pins.languageSets.primary[slot]?.repoPath?.startsWith('git.door43.org/bahtraku/'),
        `expected bahtraku pin for ${slot}`,
      );
    }
    assert.deepEqual(pins.languageSets.fallback.gatewayLanguage, { languageId: 'en', owner: 'unfoldingWord' });
    await card.getByTestId('story-tile-1').click();
    await page.getByTestId('story-understand').waitFor();
  }, { door43: true });
});

browserTest('J1 (#1120): a cancelled or failed gateway download leaves no half-made project and lets the translator choose again', async () => {
  await withApp(async ({ page, env }) => {
    await seedIndonesian(env);
    const before = listed(env);
    await env.door43.fault({ method: 'GET', path: '/bahtraku/', times: 1, fault: { type: 'hold' } });

    await openNew(page, 'bible');
    await fill(page, { name: 'Cancel Test', language: 'Bahasa Indonesia', code: 'id' });
    await pickIndonesianGateway(page, false);
    await createBible(page).click();
    await page.getByTestId('net-ask').waitFor();
    await page.getByTestId('net-confirm').click();

    await page.getByTestId('nb-gateway-progress').waitFor({ timeout: 30_000 });
    await until('Door43 holds /bahtraku/', async () => (await env.door43.held()) > 0);
    await page.getByTestId('nb-cancel').click();
    await page.getByTestId('nb-gateway-cancelled').waitFor({ timeout: 30_000 });
    await env.door43.release();
    assert.deepEqual(listed(env), before, 'INV-CREATE-GATEWAY-ATOMIC: cancelled download created no project');

    // Now simulate a failed download from Door43.
    await env.door43.fault({ method: 'GET', path: '/bahtraku/', times: null, fault: { type: 'status', status: 500, message: 'boom' } });
    await createBible(page).click();
    await page.getByRole('alert').waitFor({ timeout: 30_000 });
    assert.deepEqual(listed(env), before, 'INV-CREATE-GATEWAY-ATOMIC: failed download created no project');
    assert.equal(await page.getByTestId('nb-gateway').isEnabled(), true, 'translator can choose again after failure');
  }, { door43: true });
});
