# Per-Language Conventions

Consult the relevant language section before translating or reviewing strings.

## Cross-language rules

- **Plain, calm tone:** Match the English source's Simplified Technical English style — short, active sentences; state what happened and what the translator can do next.
- **No ICU / CLDR plural syntax:** `t()` performs plain `{name}` string replacement only. Do not introduce `{n, plural, ...}` expressions or new keys.
  - When English provides a `*One` / plural pair, translate each naturally.
  - When a single key takes `{n}` in a language with complex plural inflection (`ar`, `ru`, `uk`), use a count-label structure (`عدد الآيات: {n}`, `Размещённых слов: {n}`) so the sentence stays grammatically sound for every integer.
- **Book names (`book.*`):** Use standard Protestant Bible book names for each language. Keep Western digits (`1`, `2`, `3`) before numbered books (for example `1 Samuel`, `1 صموئيل`, `1 शमूएल`).
- **Ellipsis:** Use the Unicode ellipsis `…` (`U+2026`), matching English.

## Language-by-language notes

### `es-419` — Spanish (Latin America)
- **Address:** Neutral Latin American `tú` (consistent with `tu traducción`, `tu computadora`); avoid Spain-specific `vosotros` and regionalisms (`ordenador` → `computadora`, `fichero` → `archivo`).
- **Punctuation:** Use opening `¿` and `¡` for questions and exclamations.

### `fr` — French
- **Address:** Formal `vous`.
- **Typography:** Space before `:`, `;`, `?`, `!` (for example `Dossier : {path}`). Use typographic apostrophe `’` or straight `'` consistently with surrounding keys; use French guillemets `« … »` when quoting UI labels.

### `pt-BR` — Portuguese (Brazil)
- **Address:** Brazilian `você` / `seu` / `sua`; avoid European Portuguese vocabulary (`ficheiro` → `arquivo`, `ecrã` → `tela`).
- **Orthography:** Follow the 1990 Orthographic Agreement (for example `Oseias`, `Miqueias`, `ideia`).

### `id` — Indonesian
- **Address:** Polite standard `Anda`.
- **Terminology:** Use `kitab` for biblical books, `pasal` for chapters, `ayat` for verses, `Alkitab` for Bible.

### `ru` — Russian
- **Address:** Polite `вы` / `ваш` (lowercase in mid-sentence).
- **Typography:** Use `ё` where natural (`несохранённый`, `отсоединённые`), guillemets `«»` for UI labels, and em-dash `—` with spaces.
- **Bible book names:** Standard Russian Synodal names (`Бытие`, `1 Царств`–`4 Царств`, `1 Паралипоменон`, `Псалтирь`, `Откровение`).
- **Plurals:** Use count-label phrasing (`Изменений получено: {n}`) when a single key has `{n}` and no `*One` pair.

### `uk` — Ukrainian
- **Address:** Polite `ви` / `ваш`.
- **Typography:** Use `проєкт` (2019 Ukrainian orthography), typographic apostrophe `’` (`об’єднання`, `від’єднані`, `комп’ютер`), and guillemets `«»`.
- **Bible book names:** Standard Ukrainian Protestant names (`Буття`, `1 Самуїлова`, `1 Царів`, `1 Хронік`, `Псалми`, `Об’явлення`).

### `ar` — Arabic (`dir="rtl"`)
- **Direction & numerals:** Keep Western digits (`0–9`) for verse numbers, counts, and sizes (`4 GB` → `4 غيغابايت`, `1`, `2`, `3`). Keep `{placeholder}` tokens intact; the UI sets `dir="rtl"` at the document level.
- **Quotation marks:** Use guillemets `«»` when quoting UI labels.
- **Mandatory distinctions (tC4 #730):**
  - **Pin** = `اعتمد` / `مُعتمَد` / `تغيير الاعتماد`
  - **Install** = `ثبّت` / `مثبّت` / `تثبيت`
  - **Book** = `سفر` (pl. `أسفار`), **Chapter** = `أصحاح` (pl. `أصحاحات`), **Verse** = `آية` (pl. `آيات`)
  - **Sync** = `مزامنة`, **Exchange** = `تبادل`
- **Plurals:** Use count-label phrasing (`عدد الإصدارات: {n}`, `لعدد {n} من الآيات`) for single-key `{n}` strings.
- **Bible book names:** Standard Arabic Van Dyck / Bible Society names (`التكوين`, `1 صموئيل`, `1 ملوك`, `المزامير`, `تيطس`, `الرؤيا`).

### `hi` — Hindi
- **Address:** Polite `आप` / `आपका`.
- **Punctuation:** Use Devanagari danda `।` at the end of full sentences (not ASCII `.`). Keep `?` for questions.
- **Terminology:** Use `पुस्तक` (book), `अध्याय` (chapter), `पद` (verse), `संरेखण` (alignment), `जाँच` (check), `सिंक` (sync), `परियोजना` (project).
- **Bible book names:** Standard Hindi IRV / BSI names (`उत्पत्ति`, `भजन संहिता`, `मत्ती`, `तीतुस`, `प्रकाशितवाक्य`).

### `vi` — Vietnamese
- **Address:** Polite `bạn` / `của bạn`.
- **Terminology:** Use `sách` (book), `chương` (chapter), `câu` (verse), `căn chỉnh` (alignment), `kiểm tra` (check), `đồng bộ` (sync), `dự án` (project), `tập tin` (file).
- **Bible book names:** Standard Vietnamese 1925 Truyền Thống names (`Sáng Thế Ký`, `Thi Thiên`, `Ma-thi-ơ`, `Tít`, `Khải Huyền`).
