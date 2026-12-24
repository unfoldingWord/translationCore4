# Localizing translationCore4

Repeatable workflow for translating pending interface strings in `crates/tc-ui/assets/i18n-rebuild/` across all nine target languages (`es-419`, `fr`, `hi`, `pt-BR`, `id`, `uk`, `ru`, `vi`, `ar`).

**Reference files (read before translating):**
- [GLOSSARY.md](GLOSSARY.md) — approved product terms across all nine languages, protected tokens, and semantic distinctions that must stay separate (such as *pin* vs. *install*).
- [LANGUAGE-NOTES.md](LANGUAGE-NOTES.md) — per-language register, punctuation, RTL/script rules, pluralization patterns, and Bible book names.
- [crates/tc-ui/assets/i18n-rebuild/README.md](../../crates/tc-ui/assets/i18n-rebuild/README.md) — catalog file layout and H10 release gate.

## Branch hygiene

Work on a dedicated branch (for example `localize-<issue-or-topic>`), branched from `main` or from the specific feature commit the request names. Keep the working tree clean of unrelated edits. Never push directly to `main` or onto another active feature branch; push your branch so a pull request or the feature branch can merge it cleanly.

## Steps

### 1. Inspect pending strings

Run:

```bash
python3 tools/localization/localize.py status
```

To inspect every pending key with its English source, placeholders, and sibling translations in a target language:

```bash
python3 tools/localization/localize.py extract --lang es-419 --with-context
```

**Done when:** you have the complete list of pending keys and understand where each string appears in the UI (grep `crates/tc-ui/src/` for the key constant or key name if any phrasing is ambiguous).

### 2. Translate one language completely before starting the next

Work through all nine languages in order: `es-419`, `fr`, `hi`, `pt-BR`, `id`, `uk`, `ru`, `vi`, `ar`.

For each language:

1. Consult [GLOSSARY.md](GLOSSARY.md) and the language's section in [LANGUAGE-NOTES.md](LANGUAGE-NOTES.md).
2. Write a flat JSON object (`{ "key": "translated string" }`) in a temporary file outside the repo (such as `/tmp/<lang>.json`) containing every pending key for that language.
3. Apply and validate it:

```bash
python3 tools/localization/localize.py apply <lang> /tmp/<lang>.json
```

`apply` rejects placeholder mismatches, URL/HTML mismatches, empty strings, shadowed vendored keys, and verbatim English sentences before touching disk. On success it preserves existing key order in `<lang>.json`, appends new keys in `en.json` order, and removes applied keys from `<lang>.pending.json`.

**Done when:** `apply` succeeds for all nine languages and `localize.py validate --strict` prints `PASS` with `0 pending` for every language.

### 3. Update `prepare.html` when `prepare.*` keys changed

If any translated key starts with `prepare.`, regenerate `crates/tc-ui/app/prepare.html` and verify it:

```bash
UPDATE_PREPARE=1 cargo test -p tc-ui --test prepare_page
cargo test -p tc-ui --test prepare_page
```

Skip this step if no `prepare.*` key changed (`localize.py apply` prints a reminder when one does).

**Done when:** `cargo test -p tc-ui --test prepare_page` passes without `UPDATE_PREPARE`.

### 4. Run the Rust verification gates

Run all catalog, key, runtime, refusal, and release-gate checks:

```bash
python3 tools/localization/localize.py validate --strict
cargo test -p tc-ui --test i18n_catalogs --test i18n_keys --test i18n_runtime --test i18n_books
cargo test -p tc-api --test refusals
cargo test --release -p tc-api --test refusals -- release_has_no_pending_translation
```

If `crates/tc-ui/tests/i18n_books.rs` is not present on the branch you are localizing, omit `--test i18n_books`.

**Done when:** every command above exits `0` with `0 failed`.

### 5. Review the diff and hand off

Run:

```bash
git status --short
git diff --stat
git diff --check
```

Confirm:
- Only `crates/tc-ui/assets/i18n-rebuild/<lang>.json`, `crates/tc-ui/assets/i18n-rebuild/<lang>.pending.json` (and `crates/tc-ui/app/prepare.html` if `prepare.*` changed) were modified.
- `crates/tc-ui/assets/i18n/` (vendored tC4 4.0 catalogs) and `crates/tc-ui/assets/i18n-rebuild/en.json` are untouched.
- Commit with a plain-word message naming the issue or keys translated, and push your branch.

## Reviewing existing translations

To audit existing translations without inventing new keys:

1. Run `python3 tools/localization/localize.py validate` to check structural integrity.
2. Inspect entries against `crates/tc-ui/assets/i18n-rebuild/en.json`, [GLOSSARY.md](GLOSSARY.md), and [LANGUAGE-NOTES.md](LANGUAGE-NOTES.md).
3. Fix identifiable accuracy, terminology, or grammar defects via `localize.py apply <lang> <patch.json>`. Keep sound translations as they are.
4. Re-run Step 4 and Step 5.
