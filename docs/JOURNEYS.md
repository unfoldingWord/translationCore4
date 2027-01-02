# User journeys

**Answers:** what a person does with the app, and what must be true when they finish. **Wins
over:** the design documents on what a person sees and what ends up on disk. Owner rulings win
over it, and a ruling updates the entry it touches in the same change. **Does not cover:** how
the app is built (`docs/APP-DESIGN.md`, `docs/STORAGE.md`) or whether a journey passes today
(run the proof).

This is the only list of journeys. J1 to J26 are tC4's (`docs/JOURNEYS.md` on branch
`legacy-4.0`, the same at the reference commit `d25b7871`), rewritten here for the rebuild. J27
and later are the rebuild's own; a new feature adds its journey here (`docs/PLAN.md` "How a new
feature enters").

## Rules

- A journey is a goal one actor reaches. It is done when its **end state** holds: what the person
  sees, and what is on disk. A screen state alone never counts.
- `Jn` never changes meaning. A retired number is never reused.
- Steps are in the person's words. Their order is not fixed unless they are numbered.
- Each journey serves one or more commitments of `docs/VISION.md` (V1 to V8).
- "Must not" lines are part of the end state. A journey that passes while breaking one fails.
- Where an entry says **Differs from tC4**, the app chose the translator's need over what tC4
  did. `docs/DIFFERENCES.md` keeps those choices, with reasons, as a record. A change needs no
  such line and no entry there (owner, 2026-12-01, #1091).
- **Proof.** The tests that prove each journey are listed under its id in
  `parity/app/journeys/coverage.json`: tC4's journeys under `journeys`, the rebuild's under
  `rebuildJourneys`. `parity/app/journeys/coverage.test.mjs` fails when a listed test is missing,
  when a journey has no entry, or when a pending card is done (INV-P1-COVERED). A journey whose
  test is not built yet is marked `"pending"`, with a card of the retired board (J30) or with
  the issue that will add the test (`"#1116"`); that issue's pull request replaces the marker.
  To find the proof of one journey: `grep -n '"J17"' parity/app/journeys/coverage.json`.
- Only reachable scenarios count: the app's own screens and API, the app or computer stopping at
  any moment, another program editing a project file, a teammate's work arriving by sync or file,
  a full disk, the network dropping. Nothing else is a journey or a bug.

Actors: **translator** (drafts and checks), **facilitator** (sets up projects, resources and
deliverables), **consultant** (reviews; Phase 2). Activities: Start, Understand, Translate,
Check, Exchange, Deliver.

## Index

| Id | Actor | Activity | Goal | Serves | Kind |
|---|---|---|---|---|---|
| J1 | facilitator | Start | Create a Bible project and add books | V6 | tC4 |
| J2 | translator | Translate | Draft verses beside the sources | V7, V1 | tC4 |
| J3 | facilitator | Start | Get pinned resources | V4, V2 | tC4 |
| J4 | translator | Check | Check a book with tN and tW | V7 | tC4 |
| J5 | translator | Check | Align a verse | V7 | tC4 |
| J6 | translator | Translate | Edit a checked verse and see the checks flagged | V1, V7 | tC4 |
| J7 | facilitator | Deliver | Export the book | V6, V5 | tC4 |
| J8 | translator | Translate | Resume work across sessions and books | V1 | tC4 |
| J9a | facilitator | Exchange | Import a tC3 project as a new project | V6, V1 | tC4 |
| J9c | facilitator | Exchange | Import raw USFM as a new project | V6, V1 | tC4 |
| J9d | facilitator | Exchange | Import a Scripture Burrito as a new project | V6, V1 | tC4 |
| J11 | facilitator | Exchange | Share the project to Door43 | V3 | tC4 |
| J12 | facilitator | Start | Upgrade the pinned resources | V4, V1 | tC4 |
| J13 | facilitator | Start | Change the gateway-language resource set | V4 | tC4 |
| J16 | translator | Understand | Read a passage with helps and write a user comment | V7 | tC4 |
| J17 | translator | Exchange | Open a shared project on another computer | V3 | tC4 |
| J18 | translator | Translate | Keep one version of a verse in conflict | V3, V1 | tC4 |
| J19 | consultant | Check | Record findings on a translation | V7 | Phase 2 |
| J20 | facilitator | Start | Create an OBS project | V6 | tC4 |
| J21 | translator | Translate | Translate a story frame by frame | V7 | tC4 |
| J22 | translator | Check | Check an OBS story | V7 | tC4 |
| J23 | facilitator | Deliver | Export an OBS project as Markdown and PDF | V6 | tC4 |
| J24 | facilitator | Exchange | Share an OBS project to Door43 | V3 | tC4 |
| J25 | translator | Understand | Read a story with helps and write a user comment | V7 | tC4 |
| J26 | translator | Exchange | Sync one project with two teammates through Door43 | V3, V1 | tC4 |
| J27 | translator | Exchange | Exchange a project by file, with no internet | V3, V2 | rebuild |
| J28 | translator | Exchange | See what a newer version replaced, and restore the older one | V1, V3 | rebuild |
| J29 | translator | Translate | Take in a book another program changed | V1 | rebuild |
| J30 | translator | Understand | Read helps from Aquifer | V4 | rebuild |
| J31 | translator | Start | Update translationCore itself | V2, V1 | rebuild |
| J32 | facilitator | Start | Create an OBS project from Markdown files | V6, V1 | rebuild |
| J33 | translator | Understand | Ask BT Servant about the verse or frame in front of you | V4, V7, V2 | rebuild |
| J34 | facilitator | Exchange | Add books from a Scripture Burrito to an existing project | V6, V1 | rebuild |

Retired: J9b (x-tcore import: no data exists), J10 (right to left is an axis of J2, J4, J5 and
J7, not a journey), J14 (project isolation is a "must not" of J1 and J2), J15 (a slow open is a
budget in `docs/PERFORMANCE.md`). Their tC4 tests stay mapped under `specs` in `coverage.json`.

## Entries

Across journeys, the desktop shell accepts Ctrl (Cmd on macOS) with the layout's `+`,
`-` and `0` to enlarge, reduce and reset the page, including numeric keypad signs.
This extends tC4's menu accelerators to unshifted plus keys (#976, `docs/DIFFERENCES.md`).

### J1 Create a Bible project

- Actor: facilitator. Activity: Start. Serves V6.
- Before: a fresh install. The first run and the interface language are steps here. The app
  starts in the computer's language when it has that catalog, else in English (#525).
- Steps: start the app · choose the interface language · choose the target language and its
  direction · name the project · add one or more books.
- End state: Home shows the new project. On disk, one new project folder that is a valid
  Scripture Burrito, with one USFM book per added book and its own author id. A regional or
  private-use language code is kept whole; an invalid one is refused and leaves nothing.
- Must not: touch any other project. A second project is a second folder, and the first stays
  byte for byte the same.
- Differs from tC4: the book lists of New Bible and Add a book name each book in the interface
  language, where tC4 shows its English name (#1043, DIFFERENCES). New Bible also lets the
  translator pick the gateway (checking) language from the gateway list (#1119), downloading it
  when needed or asking to go online first when offline (#1120); this reverses #766's rule of no
  new source-text choice at creation.

### J2 Draft verses beside the sources

- Actor: translator. Activity: Translate. Serves V7, V1.
- Before: J1.
- Steps: open a book · read the source texts and the original-language pane · type a section
  straight through · place the verse numbers · stack two verse numbers into a span, or drag one
  past text to break it · leave the section · see progress move. Verse by verse stays available.
- End state: the section's verse texts are in the book with every verse number placed. Text
  outside the edited verses is byte for byte the same. When a span was made or broken, the
  alignments and decisions on those verses are marked invalid and kept. "Saved" shows only when
  the save is on disk.
- Must not: write to another project; save a verse or section before Save; rewrite or drop an alignment or
  decision.
- Verse editor (#1061): only Save stores the verse; Cancel discards its draft. A click outside,
  Escape, or a click on another verse keeps the card open. The editing lock keeps exits off.
  Blur and idle preserve a draft, and a reload reopens it. A pending or failed Save keeps the
  text visible until it is stored. OBS, layout and comments keep their own timing.
- Differs from tC4: a section draft not yet saved survives a reload; its card opens again with
  the typed text. The section card fills the row its source sets (#915). A click on a section's
  translation filters the helps to it, and after Save they stay on that section, or on the verse
  in Verse mode (#991, DIFFERENCES). A click on its source does the same; in Verse mode it filters
  them to the verse clicked, and while a card is open it leaves them on the card (#1057,
  DIFFERENCES).
  Choosing BSOJ with `ar_arst` installed or `ru_gl` with `ru_rlob` and `ru_rsob` installed
  shows those Bibles in the source panes, and a pane whose Bible lacks the open book shows
  the pinned English ULT or UST (`ULT`/`UST`) without changing the pane's pin (#1048,
  DIFFERENCES). When the open source pane marks no `\ts\*` sections in a chapter and the
  translation marks none either, the sections fall back to the pinned English ULT's `\ts\*`
  starts for that chapter when English ULT is installed and the versification matches (#1050,
  DIFFERENCES). A source Bible's tab and name show the abbreviation in its metadata (`TPL`,
  `AVD`) where tC4 shows GLT or GST, the name under the tabs is the full name in its metadata
  ("Texto Puente Literal"), and the helps' simplified tab shows its own (#1045, DIFFERENCES).
  The helps tabs stay in one row: when their names do not fit, every tab shows an icon and the
  current tab its name too (#1052, DIFFERENCES). A note card's phrase has the interface language's quotation marks, as in J16
  (#1075, DIFFERENCES). The heading, the book rail and each verse's reference name the book in
  the interface language, with Western digits (#1043, DIFFERENCES). `Ctrl+1`, `Ctrl+2` and
  `Ctrl+3` (`Cmd` on macOS) switch between Understand, Translate and Check (#569, DIFFERENCES).
  A gateway Bible in the source column reads in its own direction and language, in its script's
  face (Amiri for Arabic, Noto Serif Devanagari for Hindi), where tC4 sets every gateway Bible
  left to right in Charis (#1137, #1147, DIFFERENCES). The helps beside the passage read in the
  direction and language of their package, as in J16 (#1145, DIFFERENCES).

### J3 Get pinned resources

- Actor: facilitator. Activity: Start. Serves V4, V2.
- Steps: choose the gateway language · pick the resource set · download.
- End state: the project's pins name each resource's exact release; the resources are installed
  and match their pins; the helps open with the internet off; a missing resource shows that it is
  missing. A missing source pane in Translate, Understand, Check or OBS Story Draft names the
  resource and its pinned version and offers Download in the pane, installing exactly the pinned
  commit without changing the project's pins or reloading the project (#1024). Download is always
  offered, except while a download runs. While the internet is off
  it asks "Turn on the internet?" first, and Not now sends nothing. A download keeps its progress
  line and its Cancel until it ends, whatever is chosen meanwhile, and its finished line names
  the book and language it downloaded (#982, `docs/DIFFERENCES.md`). The book list, those lines
  and the guided fix name a book in the interface language (#1043, `docs/DIFFERENCES.md`). Get
  source texts also lists every source package downloaded on this computer with its language,
  owner and version; updating a package downloads the newer version beside the existing one
  without moving any project's pins, and removing a package frees its folder when no project
  pins it or refuses and names every project that pins it (#1121).
- Must not: install a file of another release than the pin; change the book text.

### J4 Check a book

- Actor: translator. Activity: Check. Serves V7.
- Steps: open the translationWords or translationNotes list · read a note or an article · mark
  the words that translate it · write a check comment · set a bookmark.
- End state: one decision record per check, holding the marked words, the comment and the
  bookmark; they survive reopening; clearing a comment clears that field. The book text is
  unchanged.
- Translation Words groups show their gateway article titles and sort by that language's
  CLDR collation, with slugs as fallback; each heading reads in its own direction (#1044).
- Changed from tC4: Clear selection beside the hint removes all selected words in one click
  (#757, `docs/DIFFERENCES.md`). A change of the selected words after a mark takes the mark away until the
  check is marked again; words selected on a check with no decision turn Previous and Next
  off, and every other way out of the check asks before it drops them (#853,
  `docs/DIFFERENCES.md`). The compare card also shows the simplified Bible (UST or GST) of
  the checking package as a source text of its own (#996, `docs/DIFFERENCES.md`). Each source
  card is named after its Bible alone, by the abbreviation in its metadata (`ULT`, `TPL`),
  with no "Gateway ·" (#1045, `docs/DIFFERENCES.md`). The quotation marks around a check's
  phrase, in its heading and on its row of the list, are the interface language's, at the two
  ends of the phrase whichever way it reads (#1075, `docs/DIFFERENCES.md`). The tool picker's
  "Next:" line uses the same marks and phrase direction (#1086, `docs/DIFFERENCES.md`). "← All checking tools"
  is a bordered button in every checking tool, and the Check tab inside an open tool returns to
  the tools list through the same close path (#854, `docs/DIFFERENCES.md`). Bookmark and
  Comment sit as icon controls in the Your translation header with the saved-comment preview and
  editor at the card's bottom, one split action bar holds decisions and History opposite
  Previous and Next, and "Edit in Translate" beside the check's place replaces the rail's "← Back
  to translating" footer (`docs/DIFFERENCES.md`). The tool picker
  and a check's header name the book in the interface language (#1043, `docs/DIFFERENCES.md`).
  `Ctrl+1`, `Ctrl+2` and `Ctrl+3` (`Cmd` on macOS) switch between Understand, Translate and Check
  (#569, `docs/DIFFERENCES.md`). The literal and simplified cards and the check's heading read in
  their Bible's direction and language, in its script's face (Amiri for Arabic, Noto Serif
  Devanagari for Hindi), and a heading that shows the original quote in the original's, where
  tC4 sets them in Charis with no language and the literal card in `dir="auto"` (#1139, #1147,
  `docs/DIFFERENCES.md`). The note card and the Academy drawer read in the direction and language
  of their helps package (its metadata's, else its gateway's), where tC4 takes the registry's
  direction and sets no language (#1145, `docs/DIFFERENCES.md`).
- Must not: store a check comment anywhere but its decision; count a bookmarked or commented check
  differently from a plain one.

### J5 Align a verse

- Actor: translator. Activity: Check. Serves V7.
- Steps: link and unlink word pairs · turn suggestions on · accept or reject each suggestion, or
  all of them · clear every link of the verse, after a confirmation.
- End state: the verse's alignment is saved; the text is unchanged. An accepted suggestion is the
  same as a link made by hand. A suggestion shown and not accepted leaves no trace.
- Must not: save an unconfirmed suggestion; count a verse as aligned while a suggestion stands;
  make the translator wait for training after a save; clear a verse without the translator's
  confirmation.
- Differs from tC4: across a verse edit, each link moves with its own word. Clear alignments
  is new (#758). The gateway lens's switch and the heading over its text name the project's
  literal Bible by the abbreviation in its metadata (`ULT`, `TPL`), with no "Gateway ·"
  (#1045, `docs/DIFFERENCES.md`). The reference in the heading has the interface language's
  quotation marks (#1075, `docs/DIFFERENCES.md`). "← All checking tools" is a bordered button,
  and the Check tab inside Align saves the verse's links and returns to the tools list (#854,
  `docs/DIFFERENCES.md`). A verse's reference names the book in the interface language (#1043,
  `docs/DIFFERENCES.md`). The gateway lens's verse and the gateway words over its cards read in
  the literal Bible's direction and language, in its script's face (Noto Serif Devanagari for
  Hindi), where tC4 sets them left to right in Charis (#1137, #1147, `docs/DIFFERENCES.md`).

### J6 Edit a checked verse

- Actor: translator. Activity: Translate. Serves V1, V7.
- Steps: edit a verse that has check decisions · see the affected checks flagged.
- End state: the new verse text is saved; the affected decisions are marked invalid and kept.
  Nothing is deleted.

### J7 Export the book

- Actor: facilitator. Activity: Deliver (inside Check). Serves V6, V5.
- Steps: preview the typeset text · choose an export · save it outside the project.
- End state: files outside the project: a dated PDF, aligned USFM, plain USFM and a Scripture
  Burrito, each named as tC4 names it. The project is byte for byte the same, except a
  checkpoint.
- Must not: write anything else into the project.
- Differs from tC4: aligned USFM weaves a verse's alignment only when the verse needs no review
  and its words match; any other verse keeps its stored text, and the export names it. An export
  of a book with verses in conflict asks first. Beside a drop-cap chapter number, verse 1 (or a
  span from 1) shows no verse number in the preview or the PDF (#992). The heading of the
  preview and of the printed sheet is the book's name in the interface language; the file's name
  stays the book code (#1043, DIFFERENCES).

### J8 Resume work

- Actor: translator. Activity: Translate. Serves V1.
- Steps: leave Translate or the project · come back later · open another book.
- End state: leaving with changes since the last checkpoint makes exactly one checkpoint;
  leaving with none makes none; the last draft is what opens again. A quit within the two seconds after an
  aligner change saves the change first, then checkpoints.
- Differs from tC4: a mode switch checkpoints at most once every two minutes after one that
  committed. Home's book tiles and its Resume line name a book in the interface language
  (#1043, DIFFERENCES).

### J9a, J9c, J9d Import as a new project

- Actor: facilitator. Activity: Exchange. Serves V6, V1.
- Sources: (a) a tC3 project · (c) raw USFM · (d) a Scripture Burrito.
- End state: one **new** project, a valid Scripture Burrito, whose text is byte for byte the
  source's text. The name on the review page is the project's name everywhere. Looking up resource
  versions on Door43 is an explicit step, and it asks before it turns the internet on. A project
  with no pins gets the installed sources at its first open.
- Must not: create a project from damaged or incomplete input; leave part of a project after a
  failed or stopped import.
- **J9a differs from tC4:** a damaged or failed import labels its code with "Support code:"
  (#833.3, `docs/DIFFERENCES.md`).
- J9c steps: New Bible · From USFM files · pick the files; each row says what its file is, and a
  damaged file (with its line) or a second file of one book is refused until it is removed · Next ·
  the New Bible fields, with the files' books and the versification their verse counts fit (H13;
  a tie gives `eng` and says the files did not decide) · Create, which makes the project and
  every book in one write · Add a book, as after a blank project. Aligned files keep their
  alignments.
- **Differs from tC4:** New Bible asks how to start (Blank, From USFM files, From a Scripture
  Burrito), and raw USFM starts there rather than in Import (#844, `docs/DIFFERENCES.md`).
- J9d steps: New Bible · From a Scripture Burrito · pick the `.zip`; it is opened and checked
  before anything is written (work for a project goes to Receive work; a tC4 project with a
  journal or another flavor is refused in words) · the New Bible fields, filled from its
  `metadata.json` (including abbreviation, copyright and carried license files, #951), with its
  books and other files listed and its own versification kept (no
  choice, H13; without `vrs.json` the one its books fit) · a name in use is flagged and Create
  stays off · Create, which makes the project, books, sidecars, metadata and files in one write ·
  Add a book, as after a blank project.
- **Differs from tC4:** a Burrito starts in New Bible rather than in Import (#845, #951,
  `docs/DIFFERENCES.md`). The books a file or a Burrito holds, and the import's review, are
  listed by their names in the interface language (#1043, `docs/DIFFERENCES.md`).

### J11 Share the project to Door43

- Actor: facilitator. Activity: Exchange. Serves V3.
- Steps: press Share on the project card · sign in, unless already signed in ("Stay signed in on
  this computer" keeps the token in the computer's password store, ruling H11) · read the author
  notice · choose the owner (your account or an organization) · check the repository name and the
  books · share · see the repository's address.
- End state: the repository exists on Door43 with `main` equal to the project's `main`; the card
  shows that the project is on Door43; the project is unchanged except a checkpoint. Nothing is
  sent to Door43 at start or when the account menu opens. Sign out forgets the token with no
  request.
- Refusals, each with nothing pushed: the name is taken; another computer pushed first; Door43
  cannot be reached; the sign-in failed; the server refused the create.
- Must not: force-push; put the token anywhere but the password store, or in a URL or a log;
  store the password.
- **Differs from tC4:** on a computer with no password store, the sign-in step has no "Stay
  signed in" box and no line about it (#496). The check step lists the project's books by
  their names in the interface language (#1043, `docs/DIFFERENCES.md`).

### J12 Upgrade the pinned resources

- Actor: facilitator. Activity: Start. Serves V4, V1.
- Before: J3. Check for updates asks to turn the internet on.
- Steps: open Project Settings · Manage source texts · check for updates · read the offer for each
  set and text · accept.
- End state: the set's pins name the new release; each affected decision is carried over or
  marked invalid and kept; the other set's pins are unchanged; the book text is unchanged. A
  failed or stopped download changes nothing. An original-language upgrade says how many verses
  it touches first, and marks their alignments invalid and keeps them.
- Must not: upgrade silently; move a pin before every resource of the release is installed and
  verified.
- Differs from tC4: the upgrade plan names each book in the interface language (#1043,
  DIFFERENCES).

### J13 Change the gateway-language resource set

- Actor: facilitator. Activity: Start. Serves V4.
- Before: two gateway-language sets are installed.
- Steps: open Project Settings · choose the other checking language · confirm.
- End state: the primary pins name the new set; the English fallback stays; decisions re-attach
  or are marked invalid and kept. Keep leaves everything as it was.
- Differs from tC4: Keep and Change stay side by side inside the dialog at one width, a label
  that does not fit cut with an ellipsis and given whole in its tooltip; between two packages of
  one language they also name each package's owner; the language in use is never asked (#855).
  A package may name its literal and simplified Bibles (`ar_avd` and `ar_arst` for BSOJ,
  `ru_rlob` and `ru_rsob` for `ru_gl`); choosing the package pins them in the source panes
  and the primary set's simplified-text slot, and a project already on the package moves an
  English pane to the package's Bible when it is installed on download or open (#1048). The
  books a change of package touches are named in the interface language (#1043, DIFFERENCES).

### J16 Read a passage with helps and write a user comment

- Actor: translator. Activity: Understand. Serves V7.
- Before: J3.
- Steps: open the passage · open a source text · open a translation note · open an Academy
  article · write a user comment.
- End state: one comment bound to the passage; the book text is unchanged. Reading without a
  comment is not this journey.
- Differs from tC4: a note's or an article's `<br>`, `<sup>` and `<u>` are drawn as a line
  break, superscript and underlined, where tC4 shows the tags as text (#910); notes sit under a
  heading for each verse, a note's link names its article, and a key word shows its article's
  first paragraph and lights every instance of its article in the section (owner, 2026-11-05);
  a note on one verse of a gateway verse span lights and titles only the gateway words whose
  `x-ref` names that verse, where tC4 reads the whole span (#409, DIFFERENCES); the helps stay
  filtered to the unit clicked, also after a comment is saved (#991, DIFFERENCES). The helps
  tabs stay in one row: when their names do not fit, every tab shows an icon and the current
  tab its name too (#1052, DIFFERENCES).
  A note card's phrase has the interface language's quotation marks, at its two ends whichever
  way it reads (#1075, DIFFERENCES). The heading and each unit's reference name the book in the
  interface language (#1043, DIFFERENCES). When the open source pane marks no `\ts\*` sections in
  a chapter and the translation marks none either, Section view falls back to the pinned English
  ULT's `\ts\*` starts for that chapter when English ULT is installed and the versification
  matches (#1050, DIFFERENCES). `Ctrl+1`, `Ctrl+2` and `Ctrl+3` (`Cmd` on macOS) switch
  between Understand, Translate and Check (#569, DIFFERENCES). The passage reads in its Bible's
  own direction and language, in its script's face (Amiri for Arabic, Noto Serif Devanagari for
  Hindi), where tC4 sets it left to right in Charis (#1137, #1147, DIFFERENCES). The helps
  panel's simplified Bible is in its language and face too, where tC4 sets it in Charis (#1139,
  DIFFERENCES). The notes, words and questions cards and the translationWords and
  translationAcademy articles read in the direction and language of their helps package (its
  metadata's, else its gateway's), where tC4 takes the registry's direction and sets no language
  (#1145, DIFFERENCES).

### J17 Open a shared project on another computer

- Actor: translator. Activity: Exchange. Serves V3.
- Before: a teammate shared the project (J11). This computer does not have it.
- Steps: on Home, "+ Add a project" · "Open a project from Door43" · type `owner/repository` or
  paste its link · "Open project" (it asks to turn the internet on first; Not now sends nothing).
  While the open downloads a version the project pins, the dialog names the version and how
  many are left, and Cancel stops the open (#1013).
- End state: one new project whose files equal Door43's `main`, with its `origin` set and its
  own author id; its card offers "Sync with Door43"; the first sync needs no other step. Every
  source text and helps version the project pins is on this computer: the open downloaded the
  ones this computer lacked, with no question, before it added the project (#1013).
- Must not: add a project after a refusal (a damaged file on Door43, a repository with no
  translationCore project, an unsupported project); add a project when a pinned version could
  not be downloaded, or after Cancel; install a file of another release than the pin (J3);
  leave half a copy after a stop or a Cancel; make a second copy of a project this computer
  already has.
- Differs from tC4: the open downloads the versions the project pins and this computer lacks,
  and adds no project when one of them cannot be had (#1013, `docs/DIFFERENCES.md`); a private
  repository opens after a sign-in (Q3); the open asks no name, and
  the project keeps its one name (H14); when the project is already here, the app says so and
  offers to open it (H14); a refusal labels its code with "Support code:" (#833.3,
  `docs/DIFFERENCES.md`); the project can also arrive as a file (J27).

### J18 Keep one version of a verse in conflict

- Actor: translator. Activity: Translate. Serves V3, V1.
- Before: two people changed the same verse (or story frame) from the same version, and a sync
  or a file brought both versions together.
- Steps: on Home, click "N conflicts · Review" (or the marker on a verse in Translate, or Review
  on a story screen) · see
  "Conflict n of m" with each version, newest first, its owner and its date · click one version ·
  "Keep this version" (or click the pencil "Edit this version" on a version card to edit its text
  before keeping it, or Cancel · or open History · click "Restore this version" · confirm in the
  dialog) · Previous and Next · "Back to …" at any time.
- End state: the kept text is the verse; the other versions stay in History; Home, Translate and
  the story screen count only the conflicts still open; the next sync sends the choice to the
  team.
- Must not: start a sync; write anything when the translator only leaves the review, cancels an
  edit or cancels a restore.
- Differs from tC4: only verse and frame text conflict (H5). Check, alignment, comment and
  setting differences never ask; see J28. A passage conflict (verses joined, renumbered or moved
  on one side) is shown too. Each version card of a verse conflict or story frame conflict has a
  pencil ("Edit this version") to edit that version before keeping it, asking before leaving an
  unkept edit (#1014, DIFFERENCES). Each place in Review names its book in the interface language
  (#1043, DIFFERENCES).

### J19 Record findings (Phase 2)

- Actor: consultant. Activity: Check. The end state is defined when Phase 2 starts.

### J20 Create an OBS project

- Actor: facilitator. Activity: Start. Serves V6.
- Steps: choose Open Bible Stories · choose the language, the name and the gateway set.
- End state: a valid OBS Scripture Burrito with fifty stories; each frame holds its picture line
  and an empty paragraph; Home shows the project at 0%.
- Must not: offer a subset of stories; copy source text into a frame; change a picture line.
- **Differs from tC4:** New Open Bible Stories asks how to start (Blank or From Markdown files,
  #967, `docs/DIFFERENCES.md`). New Open Bible Stories also lets the translator pick the gateway
  (checking) language from the gateway list (#1119), downloading it when needed or asking to go
  online first when offline (#1120); this reverses #766's rule of no new source-text choice at
  creation.

### J21 Translate a story frame by frame

- Actor: translator. Activity: Translate. Serves V7.
- Before: J20, with the gateway OBS and its pictures installed.
- Steps: open a story · read the gateway frame and its picture · write the frame · write the
  title and the reference line.
- End state: the story file changes only inside the written frame, title or reference line.
- Must not: touch another frame; write two paragraphs into one frame; save a picture line.
- Differs from tC4: a frame's editor fills the row its picture and text set (#915). A note
  card's phrase has the interface language's quotation marks, as in J16 (#1075, DIFFERENCES).

### J22 Check an OBS story

- Actor: translator. Activity: Check. Serves V7.
- Before: J21, with the OBS notes and word links installed.
- Steps: open a frame's note or word link · see the source phrase · mark the target words ·
  write a check comment or set a bookmark · preview the drafted stories.
- End state: decisions stored under their story and frame; a later frame edit marks them invalid
  and keeps them; the story file is unchanged.
- Must not: offer an Align tool; write a PDF (that is J23).
- Translation Words group headings and order follow their gateway articles, as in J4 (#1044).
- Differs from tC4: the quotation marks around a check's phrase are the interface language's,
  as in J4 (#1075, DIFFERENCES). The tool picker's "Next:" line uses the phrase's direction,
  also as in J4 (#1086, DIFFERENCES).

### J23 Export an OBS project as Markdown and PDF

- Actor: facilitator. Activity: Deliver. Serves V6.
- End state: outside the project, the stories as Markdown, a dated PDF and a Scripture Burrito.
  The project is unchanged except a checkpoint.

### J24 Share an OBS project to Door43

- Actor: facilitator. Activity: Exchange. Serves V3. The same as J11, with an OBS project.
- Differs from tC4: an OBS project also syncs, like a Bible; its card reads "Sync with Door43"
  (Q2). A frame two teammates changed is counted on the sync result, the card and the story
  screen, as a verse conflict is (J18, #761).

### J25 Read a story with helps and write a user comment

- Actor: translator. Activity: Understand. Serves V7.
- Before: J20, with the OBS helps installed.
- Steps: open a story · read the frames with their pictures · read a frame's notes, word links
  and questions · write a user comment.
- End state: one comment per frame commented; the story file is unchanged; Resume returns to the
  same story in Understand.
- Must not: change progress.
- Differs from tC4: the helps list only the frame in focus, also after Save (#991,
  DIFFERENCES). A note card's phrase has the interface language's quotation marks, as in J16
  (#1075, DIFFERENCES).

### J26 Sync one project with two teammates through Door43

- Actor: translator. Activity: Exchange. Serves V3, V1. Three translators, A, B and C, each on
  their own computer, all with write access.
- Steps:
  1. A drafts and checks, then shares the project (J11).
  2. B and C open it (J17) and work offline. Both change one verse in different ways, and one
     check decision in different ways. Each syncs.
  3. A syncs. The result names B's and C's changes and their Door43 usernames. A reviews the verse
     conflict and keeps one version (J18). The check decision needs no review: the newest wins,
     and the Received sheet says what it replaced (J28). A syncs again.
  4. B and C sync, and get A's choice with no conflict.
- End state: the three projects hold the same project files; each one's text equals Door43's
  `main`; no verse conflict stays open; every change any translator made is on Door43 or in
  History. Every source text and helps version the project pins is on each computer: once a
  sync is done, it downloads the ones that computer lacks, with no question; its card names
  each version with a bar and Cancel, and the result says which versions it could not get and
  why (#1013).
- Must not: lose any translator's change; show a check, alignment or setting difference as a
  conflict; leave a verse conflict open after A keeps a version; hold back or undo a sync because
  a download was cancelled or failed; install a file of another release than the pin (J3).
- Differs from tC4: saves continue while a sync runs, and a save made during a sync is sent by the
  next one; any default branch works; a dropped connection keeps what was received and says so;
  the sync downloads the versions the project pins and the computer lacks (#1013,
  `docs/DIFFERENCES.md`). The sync's result names a book in the interface language (#1043,
  `docs/DIFFERENCES.md`).

### J27 Exchange a project by file, with no internet

- Actor: translator. Activity: Exchange. Serves V3, V2. Three computers, A, B and C, none online.
- Steps: A saves the project to a file for a teammate · B, who has no copy, receives the file and
  gets a new project · B writes a verse and saves a file back · A receives B's file into the same
  project · C receives B's file as a new project.
- End state: every computer holds every change it received; A's project has B's verse; each file
  is verified from the device when it is made, or deleted; where the drive refuses that read
  the file is kept and the person is told it was not checked there. A receive is whole or not at all.
- Must not: lose a change on either side; take in anything the file does not hold; run while a
  sync of the same project runs (the receive waits).
- Book names: the Received sheet names a book in the interface language (#1043).

### J28 See what a newer version replaced, and restore the older one

- Actor: translator. Activity: Exchange. Serves V1, V3.
- Before: a sync or a file brought a teammate's newer check decision, alignment, comment or
  setting.
- Steps: read the Received sheet ("Juan's alignment of Titus 1:1 replaced yours. Your version is
  in History.") · open History under the check's marks, the aligner's verse reference or the
  comment · click "Restore this version" · confirm in the dialog.
- End state: the newest version is in place with no question asked; the older one is in History,
  and confirming Restore brings it back and saves it as a new change; canceling writes nothing. A
  replaced setting names its older value, and Project settings can set it again. Two versions of
  an audio file are both kept, the older under its author's name.
- Must not: drop the older version; ask a question for a difference that is not verse or frame
  text (H5).
- Book names: the Received sheet and History name a book in the interface language (#1043).

### J29 Take in a book another program changed

- Actor: translator. Activity: Translate. Serves V1.
- Before: another program changed a book or story file of the project.
- Steps: open the project · answer the one question that lists every changed file · choose Not now
  or Import · later, Import from the review's notices.
- End state: Not now keeps the project's text and keeps each outside file as a copy, listed with
  Import, also after a reload. Import takes the file's text in and reports each book. A refused
  Import says why.
- Must not: overwrite the project's text, or drop the outside file, without the translator's
  choice.
- Book names: the question and Update book name a book in the interface language (#1043).

### J30 Read helps from Aquifer

- Actor: translator. Activity: Understand. Serves V4.
- Steps: as J16, with a help set from Aquifer.
- End state: the same helps screens show Aquifer's notes and articles, pinned and offline.
- Must not: need the internet once the set is installed.
- Work: epic #711 (the pilot is #716). No end-to-end test yet; `coverage.json` marks it pending
  on the retired card AQ1, which the coverage check can read offline.

### J31 Update translationCore itself

- Actor: translator. Activity: Start. Serves V2 (the app reaches out only when the person asks
  and answers Yes) and V1 (closing for the install saves everything first, or refuses).
- Before: an installed translationCore; the internet switch off.
- Steps:
  1. Account menu → "Check for a new version of translationCore" (on a Mac also the app menu's
     "Check for Updates…").
  2. The internet question for GitHub; Yes.
  3. Either "This is the newest version", or the offer with "Read what is new".
  4. "Download and install": progress, with Cancel. (In a browser, without the app's shell, the
     offer shows "Open the download page" instead, and nothing is downloaded.)
  5. Windows, macOS: "Close and install"; the work is saved, the installer starts and the app
     closes. Linux: "Save to Downloads"; the zip is copied to Downloads, shown in the file
     manager, with the steps to finish.
- End state: the new version's installer is running (Windows, macOS) or saved (Linux); every
  project is as it was; nothing was installed that did not match GitHub's size and digest.
- Must not: ask GitHub before the person chose the row and answered Yes; install or save
  without the person's "Close and install" or "Save to Downloads"; run or save a file whose size
  or SHA-256 differ from the listing; close while work is unsaved; offer a draft, a withdrawn
  release, or a preview to a stable build; touch a project.
- Not the source texts' "Check for updates" (J12), which is about resources, not the app.

### J32 Create an OBS project from Markdown files

- Actor: facilitator. Activity: Start. Serves V6, V1.
- Steps: New Open Bible Stories · From Markdown files · pick `.md` files, a folder, or a `.zip`
  archive of `NN.md` story files; each row shows its story numbers, and a damaged file (with
  its line number) or a duplicate story is refused until removed · Next · New Open Bible Stories
  fields · Create, which makes the fifty-story project in one write (unprovided stories start
  blank from the template).
- End state: one **new**, valid 50-story OBS Scripture Burrito whose imported stories hold the
  files' title, frames and reference text and record `Import(Markdown { fileName })` in the
  journal.
- Must not: create a project from damaged input; leave part of a project after a failed create.
- **Differs from tC4:** tC4 4.0 has no Markdown import (`docs/DIFFERENCES.md`).
### J33 Ask BT Servant about the verse or frame in front of you

- Actor: translator. Activity: Understand. Serves V4 (BT Servant is the same helps, asked in
  chat; `docs/rulings/2026-12-10-bt-servant.md`), V7 and V2 (nothing is sent until the person
  says yes).
- Before: J3, in a Bible project or a story project (J20); a build that holds a BT Servant key.
- Steps:
  1. Open the helps panel's BT Servant tab, in Understand or Translate.
  2. Type a question about the verse (or story frame) in focus, and send it.
  3. Say yes to what is sent: in the internet question for BT Servant if the internet is off;
     in a notice shown once for each installation if it is already on.
  4. Read the answer as it arrives, under the heading of that verse or frame.
- End state: the question and its answer are in this book's conversation (a story project has
  one conversation) on this computer, and are still there after a restart. The project is
  unchanged, byte for byte.
- Must not: send anything before the person has seen what is sent and said yes; send the verse's
  source text, the translator's draft or the Door43 name; write to the project; lose the typed
  question; show a cut-off answer as a whole one; need BT Servant for any other part of the app.
- Work: epic #651. No end-to-end test yet; `coverage.json` marks it pending on #1116, which
  builds the tab and adds the test.

### J34 Add books from a Scripture Burrito to an existing project

- Actor: facilitator. Activity: Exchange. Serves V6, V1. Issue #952.
- Steps: Add a book · From a Scripture Burrito · pick the ZIP · review its language, name and
  identity, versification and affected references, source versions, books and other metadata ·
  explicitly select missing books (none are selected at first) · Add.
- End state: the selected books and their alignments and check decisions are in the existing
  project, one whole batch per book. The project keeps its metadata, versification, pins and
  settings. Existing or removed books are refused, never replaced. The result is a valid
  Scripture Burrito.
- The review starts with book choices and a brief comparison. Full metadata, source stamps and
  reference details remain available in an expandable comparison, with readable resource names,
  versions and preferences rather than JSON fields or revision hashes. Add shows the selected count.
- Must not: select a book on the person’s behalf; write before Add; omit a meaningful difference; add against a context the person
  did not review; leave half a book or its sidecars after a failure or stop. Back during review
  writes nothing. A request already sent finishes its per-book writes even if the dialog closes.
- Differs from tC4: Add a book gains the Scripture Burrito path; Import explains both Burrito
  entry points instead of showing a disabled importer card.
