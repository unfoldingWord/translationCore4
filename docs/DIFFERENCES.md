# Differences from tC4 4.0

**Answers:** where the app differs from tC4 4.0 on purpose, and why. **Wins over:** nothing;
rulings and `docs/VISION.md` decide, and this file records the result. **Does not cover:** new
features, which tC4 never had (`docs/JOURNEYS.md`).

tC4 4.0 is history (ruling `docs/rulings/2026-10-29-tc4-is-history.md`). The journeys J1 to J26
and the screens came from it, and for 4.1.0 the app's screens were compared with tC4's at the
reference version (`docs/rulings/2026-10-27-p7-review.md`). That comparison is retired. Each entry
below is a place where the app chose otherwise than tC4, so a person who knows tC4 can find what
changed and why.

This file is a record. A change adds no entry here (owner, 2026-12-01, #1091).

## The reference version

The owner chose tC4 4.0 rc.2 (H7, 2026-10-24): the reference is tC4 `release/4.0` at commit
`d25b7871` (2026-10-22, version 4.0.0-rc.2), the tag `v4.0.0-rc.2` (`a5ce0307`) plus the fixes
picked onto `release/4.0` after it, among them the MIT licence (#838). When the v4.0.0 tag
exists on `release/4.0`, the reference moves to that tag. `parity/tc4-baseline/README.md`
records the commit that its screens show. `docs/TC4-DELTA-2026-10-16.md` lists every tC4 change
from `d494a9d` to `d310bf3`, and `docs/TC4-DELTA-2026-10-23.md` (SWEEP) the changes after it.

## Where the rebuild differs from tC4 4.0 on purpose

- Translation Words groups show the gateway article's title and sort with its language's
  CLDR collation, in Bible and OBS checks (#1044). The title reads in its own direction,
  without letter spacing. tC4 4.0 labels and sorts these groups by their English slugs.

- Add a book accepts the missing books of a Scripture Burrito after a review of language,
  identity, versification and sources. The receiving project keeps its own details and existing
  books; Import explains the New Bible and Add a book paths (#952, J34).

- Bible Translate's verse editor stays open until Save or Cancel (#1061, Birch's answer in
  #1060, 2026-11-18). Blur, Escape and idle preserve a draft without storing the verse; a reload
  reopens its card. tC4 4.0 (`d25b7871:src/views/Draft.jsx`) saves and closes on blur.

- Inside an open project, `Ctrl+1`, `Ctrl+2` and `Ctrl+3` (`Cmd+1`, `Cmd+2` and `Cmd+3` on macOS)
  switch between Understand, Translate and Check through the same navigation path as clicking the
  header tabs (honoring the editing lock and the Check unsaved-words prompt, returning to All
  checking tools on `Ctrl+3` inside a tool, and doing nothing while a modal dialog is open). Each
  header tab declares its key with `aria-keyshortcuts`. tC4 4.0 has no view-switching shortcuts
  (#569).

- Desktop zoom shortcuts use the character from the active keyboard layout. Unshifted
  plus and numeric keypad signs work alongside the existing menu commands (#976).

- When a source Bible marks no translator's sections (`\ts\*`) in a chapter and the
  translation marks none either, Translate and Understand fall back to the pinned English
  ULT's `\ts\*` section starts for that chapter when English ULT is installed and the project
  uses the same versification. tC4 4.0 keeps the whole chapter as one section (#1050).

- A gateway package can name its simplified Bible as well as its literal Bible. BSOJ names
  `ar_arst` beside `ar_avd`, and `ru_gl` names `ru_rlob` and `ru_rsob`, chosen before `_ult`/
  `_glt` or `_ust`/`_gst` when installed. A project already on a package moves a source pane
  that still names the English ULT or UST to the package's own Bible after a download or on
  open, and a gateway source pane whose Bible lacks the open book shows the pinned English
  ULT or UST (labelled `ULT` or `UST`) without changing the pane's pin. tC4 4.0 matches only
  `ar_avd` and the `_ult`/`_glt` and `_ust`/`_gst` suffixes, never moves an existing pane on
  download or open, and has no per-book fallback on source panes (#1048).
- A book is named in the interface language wherever the app's own labels name one: Home's
  tiles and Resume line, the book rail, the Understand and Translate headings, the Check
  picker and a check's header, Align, the book lists of Add a book and New Bible, Review,
  History, the comment box, the Received sheet, the question about a file changed outside
  the app, Share, Update book, the guided fix, the upgrade plan and the heading of the
  printed Community checking sheet. The 66 names are keys of the interface catalog
  (`book.*`), so a book reads the same on every screen whatever the project and its gateway
  hold, and a name not translated yet shows in English. Chapter and verse numbers stay
  Western digits, an export's file name stays the book code, and no file's content changes.
  tC4 4.0 shows one fixed English name in every language (`src/data/bookNames.ts`) (#1043).
- A source Bible is named by the abbreviation in its metadata (`identification.abbreviation`)
  wherever tC4 4.0 shows GLT or GST: Translate's tabs and the name under them, Understand's
  chips and passage name, the helps' simplified tab, the Check cards and Align's lens. The
  Spanish package reads TPL and GST, the Arabic AVD; the English package still reads ULT and
  UST. A label that names a Bible no longer starts with "Gateway ·": the Check cards and
  Align read "ULT" or "TPL" where tC4 reads "Gateway · unfoldingWord Literal Text",
  "Gateway · GLT" or "Gateway · ULT". A Bible whose metadata gives no abbreviation keeps the
  name tC4 gives it. Under Translate's tabs and over Understand's passage, where the English
  ULT reads "unfoldingWord Literal Text", another Bible reads the full name in its metadata
  (`identification.name`, such as "Texto Puente Literal"), where tC4 reads GLT. Only the labels
  change: pane ids and project files stay as they were (#1045).

The project owner ruled on these points on 2026-10-16 (`docs/TC4-DELTA-2026-10-16.md` §5).

- OBS projects sync like Bible projects. The card reads "Sync with Door43", and the Share
  dialog shows the line about team access. tC4 4.0 syncs Bible projects only (Q2).
- A story frame that two teammates changed is counted where a verse conflict is: the sync
  result reads "1 frame conflict to review" and offers Review, a received file says "1 frame
  now has two versions", the story card on Home shows "1 conflict · Review", and the story
  screen's Review button counts it. tC4 4.0 draws no conflict chip on a story project (#761).
- The Share dialog asks Door43 about a person's organizations at most 4 requests at a time, so
  its wait no longer grows one request per organization. It shows them in Door43's order, as
  tC4 4.0 does; tC4 4.0 asks one after another (#897).
- A private repository opens and syncs through sign-in. The app fetches without
  credentials first. When Door43 answers 401 or 404 and nobody is signed in, the app
  shows the sign-in step and tries again with the token. tC4 4.0 opens public repositories
  only (Q3).
- An open from Door43 downloads the source text and helps versions that the project pins and
  this computer lacks, before it adds the project. It asks no question about them. When a
  version cannot be downloaded, no project is added, and the refusal names the version and
  the reason. While it downloads, the dialog names the version and how many are left, and
  Cancel stops the open with no project added; tC4 4.0's dialog has no Cancel while it opens.
  tC4 4.0 adds the project and shows those versions as missing (#1013; the owner's answers of
  2026-11-12 are in that issue).
- Once a sync is done, it downloads the source text and helps versions that the project pins
  and this computer lacks, with no question. While it downloads, the project's card names the
  version, says how many are left, draws a bar and offers Cancel. A cancelled or failed
  download leaves the sync done: the result names each version it could not get and why, says
  when the download was cancelled or the internet was turned off, and keeps the count of what
  is missing and Download. A version Door43 cannot give does not keep the others from being
  downloaded; when Door43 does not answer, the download stops at that version. The next sync
  tries again. tC4 4.0's sync counts the missing versions and
  offers Download only (D88 point 6; #1013).
- A source pane whose pinned version is missing in Translate, Understand, Check or OBS Story
  Draft names the resource and its pinned version and offers Download in the pane, installing
  exactly the pinned commit without changing any pin or reloading the project. While the
  internet is off it asks first; while a download runs, its progress line and Cancel stay
  visible across panes and Get source texts, and Download is withheld on other panes, Get
  source texts, and Guided Fix. tC4 4.0 shows
  "This source text is not on this computer." with no version or button (and OBS Story Draft
  only opens Get source texts) (#1024).
- A sync checks write access before it fetches. One API call reads `permissions.push`.
  Without write access the sync refuses, and nothing changes, as in tC4. Other refusals
  after the received work arrived keep that work and say so (Q8).
- Only verse text and story frame text conflict (owner ruling H5, 2026-10-24). A check,
  alignment, comment, setting, resource pin or book keeps the newest version with no question, as
  in tC4, and the older one stays in History, where *Restore this version* brings it back. tC4
  keeps the older one in its journal where no screen reaches it.
- One damaged incoming file is salvaged. It does not stop the whole sync or open (Q4).
- Every other question in that §5 follows its recommendation.

Under AGENTS.md "Matching tC4" (2026-10-19):

- The help pages name this app's projects folder, `~/translationCore4/projects`, and its
  download page, https://translationcore.com/desktop/ (#1031), where tC4's pages name
  `~/pankosmia/tc4-projects` and tC4's GitHub releases (H16 parts 2 and 3). The vendored pages
  stay the bytes `help-pages.txt` lists; `tc4 serve` makes the change as it serves them (tc-server
  `HELP_OVERLAY`, REF1).
- Help and guides shows translationcore.com's help, vendored from translationCore-Suite-website's
  build, where tC4 4.0 shows tc-website's `tc-help/`, which is retired (#1031). The
  pages' links to translationcore.com (the top bar's and the footer's) open in the browser after
  the internet question, and their logo opens the help home in the panel.
- Help and guides opens in the app's language: Spanish, French, Hindi, Portuguese, Indonesian,
  Russian, Vietnamese and Arabic each show translationcore.com's help in that language, and
  Ukrainian, which has none there, shows the English help. tC4 4.0's help is English only. The
  help follows the app's language alone: the pages are served without the site's language menu
  and without its redirect to the computer's language (tc-server `HELP_CUT`, #1036).

- A footnote, cross reference, figure or any other marker the shown text leaves out (`\va`,
  `\vp`, `\ca`, `\rq`, `\cat`, `\ts\*` …) between two words keeps the space after it, so the
  words never join and can be checked, aligned and exported. tC4 PR #800 (merged, in rc.2) does
  this for notes, cross references and figures only (C46). Where the marker is followed by a letter
  with no space (`siervo\f + \ft o esclavo\f*de`), the shown text puts a space between the
  two words, as the export splits them; tC4 shows "siervode". So it does where a letter
  follows the start or end of a character span or a paragraph marker directly:
  `the \add Lord\add*s house` shows "the Lord s house", `Yahweh\q2 que` "Yahweh que" and
  adjacent ruby `\rb 神|かみ\rb*\rb 愛|あい\rb*` "神 愛", where tC4 joins "Lords",
  "Yahwehque" and "神愛", which the export cannot weave.
- The words of a character span after a span nested in it show in Translate, Check, Align and
  print: `\wj Worship the \+nd Lord\+nd* your God\wj*` shows "Worship the Lord your God",
  where tC4 shows "Worship the " and hides from Check and the Align bank words the export
  counts (#796).
- The words after a character span that holds a footnote, cross reference or figure show:
  `\wj Blessed are the poor\f + \ft Or humble\f* in spirit\wj* and he went on` shows "… in
  spirit and he went on", where tC4 hides "and he went on" (usfm-js keeps it as the `content`
  of the span's end marker), so Check and the Align bank miss it, a woven alignment for the
  verse cannot be made, and the store's verse save drops the links to it. So does the text
  after a stray end marker (`a\nd* b`). The note's own words stay hidden.
- Align, across a verse edit, moves each link with its own word, by position: deleting or
  adding an earlier copy of a repeated word leaves the link on the word it was on. A link
  whose word cannot be followed for sure goes back to the word bank and is listed, and the
  verse is not marked for review (#789, Q30 (a)); so when one copy of a repeated linked word
  is replaced, both links go back (#820). The reference d310bf3 moves the link to another copy
  of the word, unannounced. Since #815 (D106, in rc.2) tC4 also follows a link by position, but
  where an edit before a linked repeated word is not clear it marks the verse for review
  instead of listing the link (#789, #820).
- Align opens a verse with a card for every word of the pinned original-language verse,
  comparing words in NFC; a link to a word the pin lacks goes back to the word bank and is
  listed, and the verse needs review on the rail and when it opens (#790). The reference
  d310bf3 shows the stored cards as they are, so the sample's TIT 1:1 offers 11 of UGNT's 17
  Greek words. Since #816 (D107, in rc.2) tC4 also repairs the cards from the pinned verse; it
  also marks for review a done alignment that only gains empty cards, which the rebuild does not. Suggestions compare original-language words in NFC (#793), so
  Hebrew alignments imported from tC4 4.0, which stores them in NFC, train suggestions for
  the pinned UHB.
- Align's "The draft changed" notice and the rail's Invalid follow one rule: the text, the
  words, the span or the original-language text changed, or the alignment is marked for
  re-review (#787, #796). The alignment files' `invalid` follows the same rule, so a teammate
  on tC4 reads such an alignment as needing re-review too. The reference d310bf3 shows the
  notice only for a changed text or changed words, its rail calls an alignment valid when only
  its words are wrong, and its files write `invalid: false` there. Since #814 (D105, in rc.2)
  tC4 uses one rule too. Only Mark valid clears "needs review", in tC4 and, by the owner's
  ruling of 2026-10-23 (Q37), in the rebuild (FIX-R).
- A note's quote is marked in the original-language text as well as in the gateway text: in
  Draft's Greek or Hebrew tab and in the original row of the check card, at the note's
  occurrence; a quote that does not match in full marks nothing. tC4 4.0 marks only the
  gateway text (#840; owner ruling Q39, 2026-10-23). Understand shows no original-language
  text, in tC4 or the rebuild, so it has nothing to mark.
- A carry-over that loses no link is saved when the translator leaves the verse
  (APP-DESIGN AD19); tC4 writes nothing at open (#787).
- Align's cards are a Tab stop while words are chosen, and Enter or Space places them, so a
  person who cannot drag or point can align (#568); tC4 4.0 has no key for it. Every card also
  shows the pinned verse's words (#790, above).
- Align has Clear alignments next to Mark valid (#758). After a confirmation that names the
  verse and its placed words, every placed word goes back to the bank in verse order, phrases
  split into one card per original word, standing suggestions go, and the verse is no longer
  done; a "needs review" mark stays until Mark valid. tC4 4.0 has no way to start a verse over;
  tC3 had Clear, with no confirmation.
- A verse that still holds the alignment markup of the file it was added from does not
  open in Align, and no verse save writes an alignment over it (#794). This is tC4 PR #799
  (merged, in rc.2); the rebuild still shows its own words for it until REF1 takes tC4's.
- A verse whose text starts on the line after its verse number opens in Align and can be
  aligned. Since #800 (in rc.2) tC4 refuses it with "tC4 cannot save an alignment for this
  verse" and asks the translator to move the text onto the verse number's line.
- The items of a `\li1` list, a `\qm1` line, a table cell and the text of a marker usfm-js
  does not know (a typo such as `\pp`, a custom `\zx`) show, where tC4 hides them (usfm-js
  keeps their text as `content`) while the export counts their words: UST EXO 15:21
  keeps the 28 words the import placed at open and at the next verse save, where tC4's text
  drops 11.

Under the same rule, for checkpoints and files changed outside the app (D1, owner ruling OE 3
of 2026-10-21, `docs/STORAGE-DELTA-2026-10-21.md` §2.11, §2.17):

- A book file another program changed is kept and asked about, at open, when the watcher finds
  it and when the window gets focus: "This book has been changed externally. Would you like to
  import it into this project?" with *Import* and *Not now*. tC4 takes an out-of-band USFM edit
  in on its own at the next open (`reconcileDivergence`), has no watcher or focus check, and
  refuses its checkpoint while the project is open ("A file changed outside the app…").
- A story file another program changed is asked about the same way. tC4 refuses to open the
  project (`open.story-divergence`); a story must not lock the project.
- *Not now* writes the file again from the project and keeps the outside file as a copy in
  `.tc/external`, listed in the conflict review's notices with *Import* and *Dismiss* until one
  is chosen; the toolbar's conflicts button counts these copies too, where tC4's counts verse
  conflicts only. No *Undo* follows an import (delta Q7).
- A mode switch checkpoints at most once every two minutes after one that committed; leaving
  the project always checks. tC4 checkpoints at every mode switch (Q-5's fallback, A-11, until
  P reports R9).
- The checkpoint commit message, visible in Door43's history, ends with the books:
  "Checkpoint, leaving Translate: TIT (tC)", where tC4's reads "…: TIT text (tC4)".
- Work found only in a book or story file the app wrote (a save missing from the project's
  records) is asked about once: "Some recent work was missing from this project's records.
  Bring it back?" with *Bring it back* and *Not now*; after *Not now* the review lists it with
  *Bring it back* only, never *Dismiss*. tC4 takes it in on its own at the next open
  (`reconcileDivergence`) (H22 part 1).

Under the same rule, in the conflict review (B11 and C7a, 2026-10-23):

- The Text tab's conflict says when one set of changes made other conflicts ("Changed together
  with 2 other conflicts"), when some earlier changes of a teammate have not arrived, and when
  a version cannot be read on this computer yet. tC4's review has none of these lines; each
  names a reason a choice should wait.
- A passage conflict (one person joined, renumbered or moved verses while another changed one
  of them) is one conflict over every verse of the passage, with *Keep <person>'s passage* for
  each side: every verse of the passage as that person left it, written in one batch over one
  token per verse, so no verse of the passage is written over a version the screen did not
  show. A conflict of verses joined or split differently offers *Keep the joined verses* and
  *Keep the verses separate*, with the version clicked as the pick where a verse holds several.
  tC4 reviews verse text only and keeps the newest structure unasked.
- History has *Restore this version* on every version but the one shown: the old version is
  kept over every version of the record, as a choice on the conflict, so the conflict is
  settled on it and every other version stays in History. tC4 has no History (#78).
- Each version card of a verse conflict and of a story frame conflict has a pencil button
  (*Edit this version*) that opens the verse editor's text field in that card with *Cancel* and
  *Keep this version*. Keeping changed text saves one new version by this translator while
  keeping every earlier version unchanged in History (unchanged text keeps the candidate with no
  extra version); leaving with an unkept edit asks first. tC4 4.0 has no edit in the conflict
  review (#1014).
- A version of a passage conflict names its verse when it is not the conflict's ("Titus 1:5"
  on the card). *Keep this version* is also offered on a book header, a chapter opening and
  a story's text, frame and reference line, which tC4 does not review; the line over the
  versions names the kind ("Passage · 3 versions") where tC4 always counts "versions of this
  verse"; and a passage's version cards cannot be clicked, since a passage is kept by side.
- *Keep all of <person>'s* keeps one person's version over every conflict of the tab where
  that person's computers hold exactly one of its versions; a conflict where they hold two, or
  none, is left for a choice of its own, and the result says how many. There is no "keep the
  newest" bulk choice: it would hand the decision to the clock.
- A refused choice says why in words ("Another version of this verse is kept.", the store's
  reason), never as an error code.

Under the same rule, tC4 4.0 bugs the rebuild fixes on purpose (FIX-R, 2026-10-23):

- A project's text direction has one source, the metadata's `scriptDirection`, else the
  settings file's `textDirection` (tC4's own `projectPresentation` rule). Project settings
  writes both, so a direction changed there shows on Home, in the open project and in Align,
  also after a restart. tC4 writes only the settings file, so the change shows nowhere
  (#832.1). As in tC4, a metadata value other than `ltr` or `rtl` does not count. Settings names the language from the metadata when the settings file names none,
  where tC4 shows an empty field for a tC4 project (#832.2).
- The words placed on an aligner card read in the translation's direction, even on an Old
  Testament verse; tC4 lays them out in the original's direction, so a Hebrew verse's
  placed words read backwards (#830).
- Each note, word and question text reads in its own direction under its pane's layout, so
  an English question in an Arabic set is not laid out right to left (#836).
- A gateway Bible reads in its own direction and language wherever its verses are shown:
  Understand's passage, Translate's source column, Align's gateway lens and the gateway words
  over its cards, the helps panel's simplified Bible, and Check's literal and simplified cards
  and the check's heading (#1139). A heading that shows the original quote is in the
  original's language and face (Greek or Hebrew). The direction is the one its metadata
  states, else its package's (the helps' rule); a book that falls back to the English Bible
  reads as English. Its text is set in the design system's face for the script it is written
  in (Amiri for Arabic, `--font-arabic`). tC4 sets the passage, the source column and Align's
  lens left to right in Charis SIL, which has no Arabic (`d25b7871:src/views/Draft.jsx`,
  `src/views/Understand.jsx`, `src/views/Align.jsx`), so an Arabic Bible starts each line at
  the left and ends a verse's full stop at the right (#1137). It gives the helps' simplified
  Bible the package's direction and Check's literal card `dir="auto"`, but sets both, and the
  heading, in Charis SIL with no language of their own (`src/views/HelpsPanel.jsx`,
  `src/views/Check.jsx`), so the browser draws their Arabic in a face of the computer's
  (#1139). A gateway Bible in an Indic script reads in its script's Noto Serif face, which the
  app bundles: Devanagari (`hi`, `mr`, `ne`, `ur-deva`), Bengali, Gujarati, Oriya, Telugu,
  Kannada and Malayalam, each in a `--font-<script>` token, at the step's own size, with no
  `font-size-adjust` (Birch, 2026-12-08). tC4 sets it in Charis SIL, which has no Indic letters,
  so the browser draws it in a face of the computer's, or in none (#1147).
  The helps read by the same rule (#1145): the helps panel's notes, words and questions cards,
  its translationWords and translationAcademy articles, and Check's note and Academy drawer each
  take the direction and language of the package whose text they show: its metadata's, else
  its gateway's in the registry, else left to right; a card with neither takes the page's, as
  an Aquifer card does. They keep the interface's face (`--font-ui`); only `dir` and `lang`
  change, so the browser shapes and selects Arabic helps as Arabic. tC4 takes the helps'
  direction from its registry alone and gives them no language (`src/views/scriptStyle.js`
  `helpsDir`, `src/data/gateways.ts` `languageSetDir`), so a package the registry does not list
  reads left to right whatever its metadata says.
- The quotation marks around a check's phrase (in its heading and on its row of the Check
  list), around the phrase of a note card and around the reference on Align are the interface
  language's, as its catalog has them in `check.next`: «…» in Arabic, « … » in French, “…” in
  English. A mark is before the first word of the phrase and the other after its last word,
  on one line and on two, whichever way the phrase and the interface read; a French mark stays
  with its word. Around a right-to-left phrase, “…” keeps “ at the left end and ” at the right
  end. The tool picker's "Next:" line also isolates the phrase and its marks in the phrase's
  direction. tC4 inserts the phrase into `check.next` without isolation
  (`d25b7871:src/views/Check.jsx`); the surrounding translated sentence stays the same (#1086).
  tC4 types “ and ” in the four places for every language
  (`d25b7871:src/views/Check.jsx`, `src/views/Align.jsx`,
  `src/ds/components/surfaces/HelpCard.jsx`), so an Arabic interface shows them at the wrong
  ends (#1075).
- A helps article or note draws its `<br>` as a line break, its `<sup>` as superscript and its
  `<u>` as underlined, in Understand, in the note cards and in Check. tC4 shows the tags as
  text. A tag with no end tag still shows as written (#910).
- A dialog or drawer closes on its backdrop only for a press that starts and ends there. A
  press that starts inside it, such as selecting text in a field, and ends on the backdrop
  leaves it open with what was typed, and so does a press from the backdrop that ends inside
  it. tC4 closes it on either, because the browser sends the click to the backdrop (#852).
- A save refused for a reason no retry in this open can fix (a bad token, a newer change)
  keeps its text, or the aligner's links, for the next open's offer and does not block going
  Home; tC4 keeps Home blocked (#801, #807). A text refused for its content still shows why
  beside the field, and a full disk still holds the person where they are.
- Home with an aligner click the server has not taken waits up to 3 s while the click is on its
  way or sent again, and leaves once it saves; a click refused for good, or still unsaved then,
  asks Stay or Leave without it. tC4 neither waits nor asks (owner ruling ALIGN-LEAVE,
  2026-10-26).
- A failed check for updates says one plain sentence by cause; tC4 shows the browser's
  "Failed to fetch" (#833.1).
- Get source texts names under each package the notes, words and academy releases installed
  on this computer (for the project's package, the installed release it pins), and tC4's
  registry release for one not installed; tC4 always names its
  registry's, so English said v89 while v91 was installed and pinned (#833.5).
- Get source texts opened in another project than last time starts at the language list, so
  one project's package rows never show in another's dialog. tC4 keeps the chosen language, its
  rows and what was left out when the dialog opens in another project; it sets them again only
  for a story project with a pinned gateway language (`git show d25b7871:src/state.jsx`,
  `openSources`) (#982).
- A download in Get source texts keeps its progress line and its Cancel until it ends,
  whatever the person chooses meanwhile: another book, another row, step 1 (which then has a
  footer, kept for the finished line until the next choice), or another project. Download is not offered while one runs, and the finished line
  names the book and language that were downloaded. tC4 drops the download's line when the book,
  a row or the language changes, offers Download again while the first still runs, and names
  the book on screen when it ends (`git show d25b7871:src/state.jsx`, `setSourceBook`,
  `toggleSourceRow`, `changeGateway`; #982).
- Dropbox's own settings folder (`~/.dropbox`) never marks a project as synced, so having
  Dropbox installed on Linux or macOS no longer makes every project read-only.
- Align lists the links its open sent back to the word bank (owner answer Q30 (a)), and
  Translate lists the links a verse or section save sent back, with the verse, until the person
  dismisses them (LINK-DROP, tC4 #825 and #820); tC4 changes the alignment after a save and says
  nothing. The Translate list lives in the page: a crash between a save's write and its reply
  loses the notice, while the old link stays in History.
- The change of checking language keeps Keep and Change side by side, at one width, inside the
  dialog: a label that does not fit is cut with an ellipsis and its tooltip gives it whole; tC4
  lets the pair run past the dialog's start edge, where the first button is cut off. Between two
  packages of one language (French from Xenizo and from MVHS), the buttons also name each
  package's owner; tC4 reads "Keep Français" and "Change to Français". The language in use is
  never asked, also from a Get source texts step left open after the change (#855).
- In Check, changing the selected words takes the check's mark away. Mark valid stores the words
  on screen, as a save does. A change of them afterwards puts the check back to no decision at
  once: it is counted as not done, and the words stay on screen until the next mark stores
  them. The earlier mark stays in History. tC4 keeps the mark with the words it was made with
  and drops the new words on Next without a word (#853).
- In Check, the compare card shows the simplified Bible of the project's checking package (the
  UST, or a package's GST such as `id_gst`) as a source text of its own, after the original
  language and the literal Bible, whenever that Bible is on the computer and holds the verse,
  by itself or inside a verse span. A check on a verse range (`9-10`) gets the card only when that
  Bible holds the range inside one verse span, and a check on a list of verses (`3,5`) gets none.
  It needs no `ust` or `gst` source pane. Another package's simplified Bible is not shown: when
  the package's own has no text for the book, the card is the original language and the literal
  Bible, as in tC4, which shows those two only (#996).
- In Check, words selected on a check with no decision hold the translator on the check.
  Previous and Next are off until the check is marked or the words are unselected. A row of the rail,
  All checking tools, a mode tab and the project switch ask first: Stay, or Leave
  without them. Closing the app drops the words; the stored check has no decision, so
  nothing untrue is kept. In a read-only project nothing can be saved, so nothing is held and
  nothing is asked. tC4 drops the words on any of these without a word (#853).
- In Check, after a mark the screen shows the words the check has stored. Only Mark valid
  stores the selected words. Mark invalid takes them off the screen at the click: Invalid
  means the translation fails the check, so no words translate it. Mark To do changes only
  the status: it keeps the words a Mark valid stored before it, and takes off the screen any
  word that was never stored. tC4 leaves the words highlighted and drops them on Next (#853,
  ruling of 2026-11-09, "What Invalid means" and "Only Mark valid saves the selected
  words").
- In Check, *Restore this version* from a check's History shows the restored words. Before, the
  words tapped before the restore stayed on screen (#853).
- In Check, while a mark is being saved the words, the three marks, Previous and Next are
  off, and every other way out waits for its answer; after *Restore this version* they stay
  off until the restored check is on screen. A mark that is not saved finds the translator
  still on the check, with the notice and their words. tC4 lets the translator tap, mark and
  move on while a save is on its way, and a save that fails after Next shows nothing (#853,
  #995, ruling of 2026-11-09, "Nothing crosses a save").
- In Check, the line shows the words the check has stored and follows them: a teammate's
  mark that arrives by sync shows its words on the open check. Words the translator selected
  and no mark has saved are theirs: no read and no reply changes them. A mark or a restore
  that was not saved gives them back. tC4 keeps the words on screen until the check or its
  verse text changes, whatever is stored (#853).

Owner rulings in the issues, made before 4.1.0:

- On a computer with no keychain that keeps a sign-in, the sign-in step has no "Stay signed in
  on this computer" box and no line in its place, and the Share dialog has no line about it
  either (#496, owner ruling 2026-09-30). tC4 shows "Stay signed in is not available on this
  computer, so your sign-in lasts for this app session." (`signIn.notKept`), which no screen of
  the rebuild shows. The key stays in the vendored tC4 catalogs, which are tC4's bytes.
- The Report a problem dialog says under the attachment, in the app's language, that the
  attachment is in English so the help desk can read it (`feedback.attachmentEnglish`, #731).
  The attachment stays English in every language, as in tC4, which shows it with no word why.

These differences follow the owner's rule in AGENTS.md ("Matching tC4", 2026-10-17), and the
owner is told of each:

- Urdu in Devanagari script (`ur-deva`) reads left to right and is named उर्दू (#701). tC4 4.0's
  registry says right to left and names it اردو in Arabic script, so its helps would read
  backwards. The Source texts screen draws that row in Devanagari; B9a explains it with a residual
  of `source-texts` that cites `#701` (APP-DESIGN §7.5): the row lies below the dialog's visible
  part, where no mask can cover it.
- With no app language saved, the app starts in the computer's language when a catalog has it
  (the first of `navigator.languages` whose language matches: any Spanish reads `es-419`, any
  Portuguese `pt-BR`), else in English, and saves nothing until the person applies a language.
  While nothing is saved, Apply in the App language dialog is on at the shown language too, so
  one step makes it the person's choice. tC4 4.0 always starts in English, with Apply off at it
  (#525).
- A story project's own pictures are found by their path below `ingredients/`, outside
  `checking/`, `tc/` and `content/` (#549). tC4 4.0 takes only an ingredient with the role
  `x-obsimages`, which the rebuild's `metadata.json` does not write for a carried file and
  Pankosmia's rescan drops, so a project's own pictures would never show.
- A Select that turns disabled while its list is open closes the list, and a choice made then
  changes nothing (#552). tC4 4.0 keeps the list open, and a row click still changes the value.
  `parity/app/journeys/dropdown.test.mjs` proves it on Report a problem.
- A press on the label of an open Select keeps the list open with its search text (#552). tC4
  4.0 closes the list, opens it again and clears the search. `dropdown.test.mjs` proves it on Add
  a blank book.

The owner's answers of 2026-10-19 (`docs/TC4-DELTA-2026-10-19.md` §5) and the rebuild's own
rule that no one's work disappears without a word add these (unit B2):

- Home lists every folder that holds a project's files but cannot be opened, with its name
  and the reason, and offers nothing to press. tC4 4.0 leaves such a folder off Home.
- Choosing a language whose Door43 code a Scripture Burrito cannot hold (such as
  `acm-x-lebarabic`) fills the Code box with a code it can hold that keeps every letter
  (`acm-x-lebarabi-c`), and one sentence says so. tC4 4.0 stores "Undetermined" (#582, Q35).
- A verse counts as drafted when it has words, whatever line they are on, on Home's book
  tiles, in Check and in Align alike, so a Psalm verse written on `\q` lines can be checked
  and aligned and its decision is saved (owner ruling H12). tC4 4.0 reads a verse only up to
  its first paragraph marker, so such a verse counts as not drafted there: Check shows it with
  no words to tap and Align gives it no text (#572).

And these (unit B10):

- After a sync, the result names the verses that teammates aligned differently ("1 verse has
  two alignments to review."), and Review opens them. The reference d310bf3 keeps the newest
  alignment and counts it among the conflicts that kept the newest version, so a teammate's
  alignment can disappear unannounced (#791). Since #806 (D108, in rc.2) tC4 names each such
  verse in its own row ("{book} {ref}: {name}'s alignment replaced yours."), but still keeps
  only the newest alignment; the rebuild keeps both. Owner ruling H5 (2026-10-24) changes this:
  the newest alignment wins, the older stays in History, and the Received sheet says what was
  replaced (unit C7b); until C7b lands the toast still counts such a verse.
- A section draft not yet saved survives a reload, and its card opens again with the typed
  text when Translate shows its chapter, ready for Save or Cancel. tC4 4.0 keeps the draft only
  in the open card, so a reload or crash loses it (FIX-HIDE2).
- The section editor in Translate and a story frame's editor fill the row their source sets: the
  field takes the height the source's text (and a frame's picture) leaves, and text longer than
  that scrolls inside the field, so the draft and the source line up. The resize handle still
  makes the field taller or shorter. tC4 4.0 opens them six and four lines tall (#915).
- When Door43 no longer has a project's branch (its owner deleted it), the next sync puts this
  computer's copy back and says so: "The project was missing from Door43, so tC4 put your copy
  back. Ask your teammates to sync." tC4 4.0 pushes the branch again and says nothing (owner
  ruling of 2026-10-24; evidence/2026-10-21/gap-tc4-straggler-sync-safety.md state 3b).
- A sync that stops for a reason no sentence names says so in one fixed sentence. Door43's
  words and the reason, which can name a file on the translator's computer, stay in the
  problem report. tC4 4.0 shows "The sync stopped: {reason}" (#724, Q36).

And these (unit C6):

- A book is added from a USFM file in one batch, whole or not at all, and the alignments of an
  aligned file are kept (#767, #553). tC4 4.0 writes the stub book first and the verses after, so a
  stop between leaves a stub book that every retry refuses, and the app never refuses a book for
  its size.
- Add a book does not warn that creating a book the project holds again "will replace the
  existing book and its drafts". Adding never replaces a book, in tC4 as here.
- A new project's language is named by what the person typed, else by the shipped Door43 list,
  else by its code. tC4 4.0 took the name from the platform's own table. The Door43 code a
  person was offered another for is kept in the project's settings (`door43Language`), since a
  Scripture Burrito has no field for it (Q35).
- A project whose projects folder cannot keep a copy safe is copied to this computer's local
  projects folder, and Home lists it there (Q-30). tC4 has no such copy.

And these (unit B4b):

- While a section card holds text it has not saved, the save indicator reads "Unsaved
  changes". tC4 4.0's indicator follows only its verse saves and reads "Saved" then, even
  when every word of the section has just been deleted and nothing is stored. The M18 case
  `section-empty-confirm` shows it, with a residual.
- A paragraph or poetry line before a verse with no words stays before that verse when the
  section is saved: the format typed on that verse's line, or the line it had when the text
  gives it none. tC4 4.0 gives that line to the next verse with words, so a section save that
  left a seeded book's verses undrafted moved or removed the lines the book took from its
  source. An explicitly typed number-only line keeps its requested format through Place
  mode and pin moves too; omitting that line keeps the stored format, while an explicitly
  unindented line removes it. tC4's serializer omits number-only lines.
- When a section's first verse has no words, the text a Place session writes keeps the format
  of its first line, so a save from Place keeps it. tC4 4.0's `serializeDraft` drops it (its
  own Save reads the session, not the text).
- A typed span followed by an empty pin inside it keeps every other pin through Place and
  back to Type. For `1-4 0` followed by bare `2`, pins 1, 3 and 4 stay on the word and pin 2
  stays in the bank. tC4's serializer drops pin 1. The rebuild writes the covering span and
  then its empty interior override, preserving verse boundaries as well as words and formats.

And this (unit C2):

- Section Cancel waits until the server durably removes that card's current draft. A failed
  Cancel keeps the card and text and offers Retry, so a cancelled draft cannot return as a
  recovery offer after a crash. tC4 4.0 closes the local card immediately and has no equivalent
  durable draft removal.

And this (unit C3):

- A story text the story file cannot hold, once tC4's own clean-up has run (blank frame lines,
  carriage returns and a title's or reference's outer spaces go, as in tC4), is not saved, and
  the save indicator says why beside Retry while the card keeps the text: an emptied reference
  line ("The reference needs text."), or a frame line that would read back as the picture,
  title or reference line. tC4 4.0 puts the saved reference back into an emptied box without
  a word, and shows only "Save failed — retry" for the others, whose retry can never succeed.

And this (unit B11):

- The conflict review lists, besides tC4's verses whose text two people changed, the records
  that lost their place and the notices, each in a tab of its own; under H5 the Alignments,
  Checks and Settings tabs hold only an edit made outside the app with no known base. The tabs
  show only while one of them holds something, so a project with verse conflicts alone shows
  tC4's review.
- The Received sheet says what a newer version replaced: "Juan's alignment of Titus 1:1 replaced
  yours. Your version is in History.", one line per record a newer version replaced, of every
  kind. tC4's sync result counts "{n} conflicts kept the newest version" and lists only the
  replaced alignments of the person's own (#791) (H5).
- History with *Restore this version* sits under a check's marks, under the aligner's verse
  reference and under a verse or frame comment (HIST-1). A project setting (the text font or
  direction) or a resource pin has no History list: its Received row names the older value
  ("Juan's text font replaced yours (was Noto Sans). Project settings can set it back."), and Project
  settings sets it again, because those dialogs already offer the older value as a choice
  (orchestrator, 2026-10-25). The Home card's "Last sync: n versions replaced" shows the last
  sync's rows again after the toast and after a reload, until the app quits. tC4 shows them
  only in the toast.
- Two versions of an audio or other carried file are both kept. The newest keeps the name, the
  other is saved beside it under its author's name, `jon_01-Juan.wav` (`-2`, `-3` while the name
  is taken). tC4 does not journal `audio/` and keeps one copy (H5 rule 3).
- A check that moved (a carry-over) keeps the move at its old place even when a teammate's
  decision there is newer; that decision is listed in the History of the check it moved to.
  Newest-wins there would show the check twice. tC4 keys decisions without moves.
- A file whose name differs only in letter case from another keeps one name by byte order, never
  by which is newer; the other is placed beside it. A newer recording that took the name would,
  on Windows and macOS, read the other file's bytes. tC4 leaves this to git.
- An edit made to a project file outside the app with no known base never wins by date alone: it
  stays a question in the outside edit's review, so nothing the person wrote is dropped unasked.
- A newer removal of a book removes it, and its edits stay in History; a newer edit keeps it; the
  last book of a project is never removed by a sync (H5 rules 4 and 5).
- A version dated more than a day after this computer's clock says the clock it was made on
  may be wrong, and the review has a History of the verse (#78). tC4 4.0 has neither.

And these (unit D2):

- Aligned USFM weaves a verse's alignment only when the verse needs no review and its words
  match. Any other verse keeps its stored text and markup, and the export names it (at most
  20, then the total). This is tC4's rule from e2bfd8c3 (#796), which v4.0.0-rc.2 also has
  through #814 (7baa1257: `cc.exportSkipped` and the `export-skipped` callout). Both are newer
  than the reference d310bf3, which leaves such an alignment out of the file without a word.
- An aligned word inside a character span such as `\add` keeps the span in aligned USFM
  (#420). tC4 4.0 moves the word out of the span, so the file loses its style; its v4.0.0
  notes list this as a known limit (tC4 D89 point 11).
- Plain USFM is the aligned book with its alignment markup taken out. tC4 exports the stored
  book file byte for byte. The two differ only for a verse imported with inline `\zaln`
  (#794) whose markup strips, which plain USFM writes without that markup. A verse whose
  markup will not strip (an unclosed `\zaln-s`, a `\w` with another attribute) is written as
  stored, as tC4 writes it, and named under the toast.
- The PDF's print page is titled with the export's file name without `.pdf`, because the
  shell names the saved PDF from the title (`tc4Shell.printPdf`). tC4's print document is
  titled with the book's or the project's name. The printed heading is the same.
- When chapters open with a drop cap, verse 1, or a span that starts at 1 such as `1-2`, shows
  no verse number beside it, in the Community Checking preview and in the PDF, drafted or not:
  the drop cap already marks where the chapter starts. Later verses keep their numbers, and
  under a "Chapter N" heading verse 1 keeps its number. tC4 prints a superscript 1 beside the
  drop cap (#992).
- An export of a book or the stories with verses in conflict first asks, under the menu,
  whether to review them, with Review and Export anyway (STORAGE §8.5). tC4 exports the
  version shown without a word, so the person cannot know the file holds only one of two
  versions. The question is inline, never modal. For the stories it counts frames, titles
  included, as the sync result does: "1 frame has two versions" (#935).
- A verse whose cards stand on a source word the pinned verse lacks keeps its stored text,
  and the export names it. tC4 #816 (D107, newer than d310bf3) fits the cards to the pin and
  weaves the rest, so a link leaves the file without a word to the person; the rebuild weaves
  none of that verse until it is aligned again
  (`the_export_weaves_no_link_to_a_source_word_the_pin_lacks`).
- In a verse span such as `\v 1-3`, aligned USFM counts each original-language word within
  its own verse and names that verse in `x-ref="C:V"`, right after `x-content`, as
  word-aligner-rcl and uw-content-validation expect. tC4 counts across the whole span and
  writes no `x-ref`, so a lookup for one verse of the span cannot find its English words. A
  span exported without its pinned original-language text keeps tC4's counts
  (`a_span_names_each_source_words_verse_and_counts_it_there`) (#409).
- A help on one verse of a gateway verse span (en_ust 3JN `\v 6-7`, a note on 1:7) lights and
  titles only the gateway words whose original word's `x-ref` names a verse the help is on.
  tC4 reads the whole span for a help on any of its verses (`keyCarries`; `sourceHighlight.ts`
  keeps only `x-content` and `x-occurrence`), so 1:6's τοῦ, rendered "God", lit with 1:7's
  τοῦ ὀνόματος, rendered "Jesus". A span with any source word lacking `x-ref`, or naming a
  verse outside the span, is read whole, as in tC4
  (`a_help_on_one_verse_of_a_gateway_span_lights_only_that_verses_words`) (#409).
- On Linux the window has no native title bar and no menu row, as on Windows and macOS: the
  app's header is the top, it moves the window, and the minimize, maximize and close buttons
  draw over its right end. The menu's keys (zoom, reload) still work. tC4 4.0 kept the native
  frame and menu row on Linux; the owner ruled on 2026-10-29 that this is fixed before 4.1.0
  (`linux_window_has_no_native_bar_and_keeps_zoom_and_reload`) (#642).
- About translationCore has a Third-party licenses button below Read the license. It opens the
  installed app's THIRD-PARTY-NOTICES.txt (every crate, font and bundled resource) in a
  scrollable region, offline, and closing it returns to About with the focus on the button. tC4
  4.0's About has no such button; translationCore 3's About listed its third-party software
  (`third_party_licenses_show_every_notice_by_keyboard_and_ask_only_the_app`) (#606).
- The helps panel's Notes tab heads each verse's notes with the verse ("Verse 1", "Frame 3",
  "Introduction"), and a card carries no "Note" or "Key word" badge and no verse label: the tab
  names the kind. A note's link names its Translation Academy article ("Abstract Nouns →"),
  where tC4's reads "Translation Academy →" on every note. A key word's card shows the first
  paragraph of its article, where tC4 shows the article's slug. A key word's card lights every
  instance of its article in its section of the source text, where tC4 lights only the card's
  own occurrence (owner, 2026-11-05).

And this (#613):

- The app ships a Devanagari interface face, Noto Sans Devanagari, after Mulish and Noto Sans
  Arabic in `--font-ui`, so Hindi shows its letters on a computer with no Devanagari font. tC4
  4.0 ships none, and Hindi falls back to the computer's fonts. The face and its `--font-ui`
  live in `crates/tc-ui/assets/ds-rebuild/`, beside tC4's design system, which stays byte for
  byte (app-language case l).

And this (#1120, reversing #766):

- New Bible and New Open Bible Stories let the translator choose the checking (gateway) language
  from the gateway list (#1119), with English selected by default and downloaded packages marked.
  Choosing a language that is not downloaded downloads it as part of creating the project while
  online, or asks to go online first when offline; a cancelled or failed download leaves no
  project created. This reverses #766's rule of no new source-text choice at creation; tC4 4.0
  fixes the row to English (`d25b7871:src/views/modals/NewBible.jsx`, `NewObs.jsx`).

And this (#844):

- New Bible first asks how to start: Blank, From USFM files, or From a Scripture Burrito (greyed
  out until its importer arrives, #845). Blank opens tC4's New Bible fields. From USFM files
  takes the files first, and each row says what its file is: a damaged file is refused with the
  reason and its line, and a second file of one book is refused naming the book; Next waits
  until every row is a book. The fields then open with the versification the files' verse counts
  fit and a note saying how (ruling H13), and Create makes the project and every book in one
  write, or nothing. Add a book follows as after a blank Create. tC4 4.0 makes a project from
  USFM files only through Import, whose USFM kind 4.1.0 left out (J9c, owner 2026-11-06).

And this (#845):

- New Bible's From a Scripture Burrito takes the Burrito's `.zip` first and checks it before
  anything is written: work for a project is sent to Receive work from a file, a translationCore
  4 project with a journal and a Burrito that is not a Bible translation are refused in words,
  and a damaged or invalid Burrito says why. The New Bible fields then open filled from its
  `metadata.json` (name, abbreviation, language, code, direction, copyright and license, plus
  any carried UTF-8 license file); a Burrito with its own `vrs.json` keeps it
  and shows no versification choice (ruling H13), one without gets the versification its books
  fit. The books and the other files it keeps are listed, and a name already in use is flagged
  with Create off (#436). Create makes the project with its books, alignments, decisions, its
  other files and every metadata field as written, in one write; a field the translator changes
  is remade whole from the fields, as for USFM files (ruling H23; #951 adds abbreviation,
  copyright and license file editing, preserving multi-statement and license-list metadata
  until changed). tC4 4.0 imports a Burrito only through Import, whose Burrito kind 4.1.0 left out (J9d,
  owner 2026-11-06).

And this (#965):

- About's copyright line carries the translationCore® trademark statement: "Copyright (c) 2017-2026
  unfoldingWord. translationCore® is a registered trademark of unfoldingWord. Use of the
  translationCore name or logo requires the written permission of unfoldingWord." tC4 shows the
  copyright alone and states the trademark in a paragraph of its own in `LICENSE`. The rebuild's
  `LICENSE` keeps every word but puts the statement on the copyright line, because GitHub's
  license detector drops that line and reads the rest as MIT; a paragraph anywhere else makes
  the repository read "Other". About and the License dialog show the repository's own `LICENSE`,
  not a copy of tC4's, and `crates/tc-ui/tests/license.rs` keeps the file in that shape (#965).

The helps tabs show icons when their names do not fit one row; the current tab shows its icon
and its name, cut with "…" when even that does not fit (owner, 2026-12-11), and each icon
has its tab's name for screen readers and as a tooltip. The
reference's `HelpsPanel` always shows the names in a single row
(`d25b7871:src/views/HelpsPanel.jsx`), which went off the edge of a narrow panel. The row
stays one row at every panel width, in every app language (#993, #1052).

And this (#991, owner 2026-11-10):

- The helps stay filtered to the section or verse the translator picked. On Translate a click on
  a section's translation filters them without opening its card. A click on its source does the
  same in Section mode, and in Verse mode filters them to the verse clicked (#1057, owner
  2026-11-18). A click on the source while a card is open leaves them on the card's section or
  verse, also when the press closes a verse card (owner in #1060, 2026-11-18). After Save,
  Cancel or a held save the helps stay on that section, or on that verse in Verse mode. tC4's
  source cell takes no click, and its `editingFocus` follows only an open card, so the helps go
  back to the whole chapter when it closes. A join keeps them on the section that now holds the
  verses.
- A story's helps list only the frame in focus: Notes, Words, Questions and, on Translate,
  Comments. tC4 lists the whole story and marks the frame in focus (#331's ruling of
  2026-09-18).

The rebuild does not port tC4's sync mechanism: the scratch copy, the apply marker, the
ops log, `recoverySettled`, `unreadableSettings` and the sync generation. STORAGE §6 and §9
give the same outcomes, and STORAGE §9.9 keeps saves flowing while a sync runs. tC4 can
leave a torn `metadata.json` (tC4 RISKS #13). The rebuild cannot, because it writes every
file atomically (STORAGE L18).

In Check, Clear selection beside the hint under Your translation unselects every word at once
(#757). It takes the mark away like any change of the selected words; the earlier mark stays
in History. It is off with no selected words and whenever the words are off. tC4 has no such
button (`d25b7871:src/views/Check.jsx`).

- In Import, Update a book from USFM and Open a project from Door43, any refusal or damaged
  panel that prints a support code labels it "Support code: {code}" (#833.3). tC4 4.0 prints
  the raw code unlabelled (`d25b7871:src/views/modals/Import.jsx`, `OpenFromDoor43.jsx`).
- The desktop shell's Save dialog for `<a download>` exports sets the title "Save file" so
  Windows does not show the loopback download URL, and the text-field right-click menu
  includes Select all (#833.2, #833.4). tC4 4.0 leaves the download dialog untitled and its
  text menu without Select all (`d25b7871:scripts/desktop-main.cjs`).

In translationNotes, Translation Words, Align and Community Checking, "← All checking tools"
is a bordered small button (`ButtonVariant::Secondary`, `Size::Sm`, 30 px high) at the top of
the rail, and asking for Check while Check already shows translationNotes, Translation Words
or Align closes the tool through that button's path — asking Stay or Leave without them when
words are unsaved (#853), or saving the verse's links in Align — and shows the tools list;
switching to Check from Understand or Translate still shows the tool left open (#854). tC4
4.0 draws "← All checking tools" as a 0-padded ghost link in the check and align rails and as
a ghost button in Community Checking (`d25b7871:src/views/Check.jsx`, `CommunityChecking.jsx`),
and clicking the Check tab inside an open checking tool leaves the tool open
(`d25b7871:src/App.jsx`, `src/state.jsx`).

In translationNotes and Translation Words, the check detail declutters the screen: Bookmark and
Comment are icon controls in the inline-end header of Your translation (a speech-bubble icon
for Comment rather than a pencil), a saved comment shows a one-line clickable preview at the
bottom of Your translation where the inline comment editor also opens without shifting the
target words, and one split action bar holds the three decision buttons and History on
inline-start with Previous and Next grouped together on inline-end. The rail omits the footer
"← Back to translating" link; instead, "Edit in Translate" beside the check's place opens Translate at
that chapter or story frame (when the check sits in a numbered chapter or story frame) while
keeping the checking tool session open. tC4 4.0 keeps
Previous and Next flanking the decision buttons, draws Bookmark and Comment in a separate row
below them, places History on its own row, and ends the rail with "← Back to translating"
(`d25b7871:src/views/Check.jsx`).

New Open Bible Stories first asks how to start (Blank or From Markdown files) and can create a
new 50-story OBS project from individual `NN.md` files, a folder, or a `.zip` archive (#967).
tC4 4.0 has no Markdown import (`d25b7871:src/views/modals/NewObs.jsx`).
