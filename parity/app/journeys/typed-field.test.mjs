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
import { browserTest, filesHolding, sleep, storageDump, until, withApp } from './kit.mjs';
import { FIELDS } from './typed-fields.mjs';

const TYPED = ' qzx typed here';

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

for (const [name, { open, teammate, scripture }] of Object.entries(FIELDS)) {
  const slug = name.replace(/[^a-z]+/gi, '_').toLowerCase();

  browserTest(`typing_in_${slug}_is_named_registered_and_kept`, async () => {
    await withApp(async ({ page, env }) => {
      await recordTracked(page);
      const { field, like } = await open(page, env);
      await field.waitFor();
      assert.equal(await field.getAttribute('dir'), like.dir, `${name}: dir`);
      assert.equal(await field.getAttribute('lang'), like.lang, `${name}: lang`);
      if (scripture) assert.ok(like.lang, `${name}: the project's text has a lang to compare with`);
      assert.ok((await field.getAttribute('aria-label'))?.trim(), `${name}: an accessible name`);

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
