# The bundled English suite

English is always installed as the fallback language set, so the app ships these
unfoldingWord releases and works offline from the first run. `tc-resources` holds the same
pins in `suite::bundled_pins()`, ported from tC4's `src/data/installedSuite.js`. The
benchmarks and the scale corpus (`docs/PERFORMANCE.md`) also read these files.

## Shipped: the DCS Scripture Burrito export of each pinned tag

As in tC4, a pin with a version tag ships as the DCS burrito export of that tag. An export is
installed only when its `metadata.json` names the pinned commit as its DCS revision and every
ingredient matches its md5 and size. `SHA256SUMS` lists each file. The project owner
downloaded the UHB, UGNT and OBS exports on 2026-10-15 (the timestamp in each
`metadata.json`), and every one passed those checks against the pins below.

The seven v92 exports (ULT, UST, tN, TWL, tW, tA, tQ) replace tC4's v91 pins. Door43 released
v92 on 2026-11-18, the first release with Numbers and Ecclesiastes. The exports were
downloaded on 2026-12-02 from `https://git.door43.org/unfoldingWord/<repo>/sb/v92.zip`, the
address `tc_door43::Door43Client::download_sb_export` builds; their `metadata.json`
timestamps are the tag's time (2026-11-18), not the download's. Each commit below is the
answer of `GET /api/v1/repos/unfoldingWord/<repo>/tags/v92` (the call
`Door43Client::tag_commit` makes), and `GET /api/v1/repos/unfoldingWord/<repo>/releases/latest`
named v92 for all seven. Each export's `metadata.json` names that commit as its revision, and
every ingredient matched its md5 and size.

| Pin (tC4 `installedSuite.js`) | Repository | Version | Commit | File | Ingredients | sha256 |
|---|---|---|---|---|---:|---|
| `originalLanguage.ot` | `unfoldingWord/hbo_uhb` | v3.0.0 | `74022f0fed012a3ef169886f595dd98e7b200543` | `hbo_uhb_v3.0.0.sb.zip` | 40 | `7cc625318984213db671eab867ca115d1281e25c0a17b711ae155865d559af45` |
| `originalLanguage.nt` | `unfoldingWord/el-x-koine_ugnt` | v0.34 | `fc95b2b8aad08bb65ab54628ab685413a1139e97` | `el-x-koine_ugnt_v0.34.sb.zip` | 28 | `748b83459d8ffbb59fbc4cd6d956f37e0f4beab633031e37e21389c55859a549` |
| `extraScripture` `ult` | `unfoldingWord/en_ult` | v92 | `e26603a14749fc3c2c908c2aa08b4367658ccf6c` | `en_ult_v92.sb.zip` | 63 | `5a4246a046cd3f4eb7b502a61fcfca12662e8489059209aae1582f40011d6aed` |
| `extraScripture` `ust`, `simplifiedText` | `unfoldingWord/en_ust` | v92 | `4157b78952915199f044c3d670c2c16d6d4c7b6b` | `en_ust_v92.sb.zip` | 62 | `593f8ce3e190c8b5d65649bdcbb8d41eb013c4b4c2ecc6363183915d9cd7955b` |
| `translationNotes` | `unfoldingWord/en_tn` | v92 | `dbccdcb3c258d1aefa9ae0d12401e0d05dd9c0c5` | `en_tn_v92.sb.zip` | 62 | `6e6067fa6bce379137c2aa767c3565b7538eba73e7bc98999977d71d03530ab1` |
| `translationWordsLinks` | `unfoldingWord/en_twl` | v92 | `68117105d1c155d97e648ccdcdd8a70e9280bf11` | `en_twl_v92.sb.zip` | 1016 | `aa57acae50cfa3c6e2097a20fb57b8e81d5d9e0b12ab9bfbcc1550c049bff8d3` |
| `translationWords` | `unfoldingWord/en_tw` | v92 | `974d9efb41658da7682ca8590cba86f7567c771f` | `en_tw_v92.sb.zip` | 1016 | `221aeda574b8975ee3dfa5eb4f6c59e3c1cacd0466b06d0db91ea0ca346ae79c` |
| `translationAcademy` | `unfoldingWord/en_ta` | v92 | `f6f5c655b09a496b420eadea05bcfa10f5944c18` | `en_ta_v92.sb.zip` | 735 | `e83d876e0a934ce041e9ac8d68f3965220ced51da62a77687be6bf39ef6e3c4a` |
| `translationQuestions` | `unfoldingWord/en_tq` | v92 | `ee5d1b99ac4959416d42dd99484f000122f7c22c` | `en_tq_v92.sb.zip` | 62 | `c096cb19e56ee2c6f87550c36e7ab63d3522d590e2d9752a3333b39df8fc527b` |
| `obs` | `unfoldingWord/en_obs` | v9 | `d39a1dc7a7557ac54e4a8fecc3462147fe7eec3b` | `en_obs_v9.sb.zip` | 53 | `e447e239c1bfc0f7a915bbf69120f0ffcb290dd4ec44ac42d927e1ef328540dc` |
| `obs-tn` | `unfoldingWord/en_obs-tn` | v13 | `e86138ea13f619f09f7a6dcaa60592716d407fe4` | `en_obs-tn_v13.sb.zip` | 2 | `ccdb79cf2c4b9fd1c95460d182f82f3116ca29d5ae02b192b33dcc74dfd79f4c` |
| `obs-twl` | `unfoldingWord/en_obs-twl` | v3 | `44ebc9fafe8101665f985007d566f5036a2be85b` | `en_obs-twl_v3.sb.zip` | 2 | `fba8f254438f41ce775500343b3260f043749743c984460089abb84dc1fb375c` |
| `obs-tq` | `unfoldingWord/en_obs-tq` | v10 | `01b92fe8793d62cff3a2221f5174c768cbad3dc1` | `en_obs-tq_v10.sb.zip` | 2 | `c5a96d0b4c877954d55042f7b4b21ccad45edb174d32bfccc5f9584e4e99b6e5` |

Each export also holds a few files its metadata does not list (`README.md`, `LICENSE.md`,
`.gitignore`, `.github/…`, `.gitea/…`). Nothing verified them, so the installer leaves them
out (`tc_door43::VerifiedSbExport::unlisted`).

The tW and TWL exports each carry a copy of the other resource, and both copies are ignored
(owner ruling, as tC4 D96 ruling 5). Word-link rows come only from the `translationWordsLinks`
pin (`en_twl`), and articles come only from the `translationWords` pin (`en_tw`):

- The tW export carries TWL book files that DCS builds from `en_twl` master, not from the
  pinned release. In the v92 export they are 61 files, with the md5s of the 61 book files of
  `en_twl` v92 (the v91 export carried 66 against `en_twl` v91's 59). They are never read,
  and they do not make the tW pin cover any book: its articles serve every book.
- The TWL export carries 954 tW articles under `ingredients/payload/`. They are never read,
  and they do not make the TWL pin cover the whole Bible: its coverage is its book files.

Both copies are listed and checksummed in the export's `metadata.json`, so they stay installed
unchanged, and nothing reads them. In the TWL export DCS also rewrites each `TWLink` from
`rc://*/tw/dict/bible/<category>/<slug>` to `./payload/<category>/<slug>.md`; `tc-helps` reads
both forms as the same article id, which is then looked up in the `en_tw` articles. The other
TSV and USFM files are the same bytes in the export and in the repository.

## Read by the scale corpus

The scale corpus generator (`tc-corpus`, `docs/PERFORMANCE.md`) reads its real books from these
exports: the ULT, tN and TWL v92 book files and the UHB and UGNT books, each
`<repo>/ingredients/<BOOK>.<usfm|tsv>`. It reads a TWL link in either form, so the exported
`./payload/<category>/<slug>.md` gives the same article as the repository's `rc://` link, and
it skips the ULT's front matter (`FRT.usfm`) and everything under `ingredients/payload/`. The
Door43 git archives of the same commits, which it read before, are gone from this folder.

## The git archive of each commit-only pin

The two lexicons have no tag, so their source is the Door43 git archive of their commit, as in
tC4 (D71); the installer ships each one repackaged as one JSON file (below). Each zip comment
is the pinned commit. The `en_ugl` archive's `metadata.json` and
first entry are byte-identical to tC4's fixture of the same commit
(`fixtures/tc4/test-fixtures/resources/en_ugl@d9d29e2d5892`), which tC4 fetched and verified
on 2026-10-02. The project owner supplied both archives on 2026-10-15.

| Pin | Repository | Commit | File | Entries | sha256 |
|---|---|---|---|---:|---|
| `lexicon.nt` | `uW/en_ugl` | `d9d29e2d589258ce27f92b59f753a3af03ab7a72` | `en_ugl-d9d29e2d589258ce27f92b59f753a3af03ab7a72.zip` | 5,408 | `f2f9c3e8000ba1dce09b5e26e2f89ff0fff29056eadf66c9805ff57478f20f4f` |
| `lexicon.ot` | `uW/en_uhl` | `72df5ac25acf9d51e826b20e3ad883a5a657ef4e` | `en_uhl-72df5ac25acf9d51e826b20e3ad883a5a657ef4e.zip` | 8,674 | `bbb8e3c4538528d37c352cd8fa5078aeed5e83c6ca2e10b0b462b1d6b1d09cd3` |

These are Scripture Burritos (flavor `peripheral/x-lexicon`, made by Burrito Truck on
2025-11-24), but their metadata cannot vouch for them:

- The ingredient table lists only `README.md`, by an ingredient-relative path, and leaves
  out every entry (`ingredients/content/<Strong's number>.json`, `{brief, long}`).
- The metadata names revision `1` of `uWBurritos/TA`, not a DCS commit.
- The `en_uhl` metadata has an invalid timestamp, `2025-11-24T55:20:15.878Z`. Readers must
  accept the resource anyway.

So the archive's whole file tree is what gets checked: `tc_door43::verify_archive` compares
it with the commit's tree. Each commit's tree id was looked up on Door43 on 2026-10-17, through
its API and again with a shallow `git fetch` of the commit, and is recorded in `fetched.lock`
with the archive's sha256 and size. From then on everything checks offline: the test
`the_bundled_lexicons_match_the_trees_door43_reported` in
`crates/tc-resources/tests/fetched_lock.rs` checks both archives against the lock, and fails
when a commit archive in this directory has no entry.

Until `fetched.lock` has an entry for a lexicon's commit, that lexicon is unconfirmed: the
packaging step (`tc_resources::install_lexicon_zip`) installs nothing for it, and the app shows
it as unavailable. A release build then lacks a pinned file and fails (see "Fetched when the
app is packaged"). This folder has no `fetched.lock` yet, so both lexicons are unconfirmed
today. Their zips' files hash to the trees `4d24ed9c8ceb768df1069feed0cc375d32cd93ce`
(`en_ugl`) and `ad07f5e41f7052598d90eb8dc2b9ecad811b0b17` (`en_uhl`), which Door43 must confirm
(`tracker:tasks/door43-facts.md`); nothing records them as confirmed.

### Repackaged as one JSON file per lexicon

Thousands of tiny files are slow to install, copy and scan, so the lexicons are not installed
as archives (owner ruling, 2026-10-15). `tc-resources` repackages each verified archive into
one JSON file, and the app loads that file whole and looks entries up in memory. The same
function runs when the app is packaged and whenever a lexicon is installed later, so there is
one format and one code path. The installer ships only the JSON files; the archives above stay
here as their verified source.

An installed lexicon is one content file, `lexicon.json`, and its receipt names the packaging
`lexicon`. The file is UTF-8 JSON without spaces and with a final newline, its keys in the
order below, so that repackaging the same archive always gives the same bytes.
`fetched.lock` records each file's sha256 as `lexiconSha256` in its archive's entry, next to
the tree id, and the packaging step refuses a repackaged file with another sha256, or an entry
without one (it then names the sha256 it found). The repackaged files are:

| Lexicon | Entries | Bytes | sha256 of the repackaged file |
|---|---:|---:|---|
| `en_ugl` | 5,408 | 500,021 | `7798835a14559f03b3d3e4b804b6d88f6118923fd07ff39c44e14258a9f3f094` |
| `en_uhl` | 8,674 | 2,055,993 | `b3a002bbfe52720624b9e97a1130b138cfb4ecfc30a5d4111e7fa1f1581cc258` |

A test repackages both archives and checks these values (`crates/tc-resources/tests/lexicon.rs`),
and an independent writer in Python gave the same bytes.

```json
{
  "format": "tc-lexicon",
  "version": 1,
  "source": { "repo": "uW/en_uhl", "commit": "72df5ac2…", "archiveSha256": "bbb8e3c4…" },
  "metadata": { "…": "the archive's metadata.json, unchanged as a value (license and credits)" },
  "entries": { "1": { "brief": "father", "long": "…" }, "2": { "…": "…" } },
  "index": [ { "id": "H1", "name": "אָב" } ],
  "files": { "ingredients/README.md": "# unfoldingWord Hebrew Lexicon\n\n" }
}
```

- `source.archiveSha256` is the sha256 of the zip the files came from: the bundled zip, or
  the zip a later install downloaded.
- `metadata` must declare the flavor `x-lexicon` (`type.flavorType.flavor.name`, the test tC4
  `resourceArchive.mjs:20` makes); anything else is not repackaged as a lexicon.
- `entries` holds every `ingredients/content/<n>.json` value unchanged, keyed by `<n>`, in
  ascending numeric order. `<n>` is a decimal number without leading zeros that fits in 32
  bits; another file in that folder is one of `files`. An entry is a JSON object, and its
  `brief` and `long`, when present, are text; an entry with fields other than `brief` and
  `long` keeps them. An archive without entries is refused.
- `index` is `ingredients/index.json` unchanged, and is present only when the archive has
  one (`en_uhl`).
- `files` holds every other file of the archive (today only `ingredients/README.md`) as its
  text, byte for byte, keyed by its path below the archive's top folder, so the notes and
  attribution the publisher ships travel with the entries. A file that is not UTF-8 text
  makes the archive refused, in words. tC4 keeps every source file of a lexicon in its
  compact copy (#740); this is the same promise (the owner's ruling on Q26 in
  `docs/TC4-DELTA-2026-10-16.md`).
- A JSON file with a key twice has no single value, so it is refused, in words, as is a
  symbolic link.
- A reader refuses a `format` it does not know or a `version` newer than it reads, in words,
  and the app shows the lexicon as unavailable rather than guessing.

A lexicon installed later goes through the same function: `tc_resources::install_dcs`
downloads the commit's archive, whose tree Door43 reports at that moment, and repackages it.
A lexicon is always installed from its archive, even when its pin names a tag; a burrito export
of a lexicon is refused, because its ingredient table vouches for none of its entries.

The app reads a project's two lexicons once per session (`tc_resources::Lexicons`): `ugl` from
the `lexicon.nt` pin and `uhl` from the `lexicon.ot` pin. A lookup reads no file. A word's
`strong` attribute names its entries by tC4's rule, `lexiconHelpers` in word-aligner-lib 1.0.1
(tC4 4.0 adds no lexicon reader of its own: tC4 `docs/PACKAGING.md:996-997`): the attribute
splits at each `:`, a part that starts with `G` names `ugl` and any other part `uhl`, and the
entry number is JavaScript's `parseInt` of the part without its first ASCII word character
and, unless the part starts with `H`, without its last character (`G35880` is entry 3588 of
`ugl`, `c:H1254a` is entry 1254 of `uhl`). With these two lexicons every numbered part of the
UHB 3.0.0 finds its entry; in the UGNT 0.34, 54 words (18 attributes, such as `G40560`) name
an entry that `en_ugl` at `d9d29e2d` lacks (`fixtures/lexicon/README.md`). Loading `en_uhl`
and looking up every word of Psalms are measured in `docs/evidence/lexicon-2026-10-16.md`.

## Fetched when the app is packaged

The OBS image pack is too large to keep in git, so the packaging step downloads it. The
person who installs the app never downloads it: the installer carries it, and the first run
seeds it into the resource store like every file above.

| Pin | Repository | Commit |
|---|---|---|
| OBS images (`EN_OBS_IMAGES` in tC4) | `uW/obs_images_360` | `7146d5b504f6b63b9e11f7dc0b18c594d0ae179d` |

- The packaging step downloads the archive of exactly that commit. The release pipeline
  runs it, because this build environment cannot reach Door43.
- The first download, on 2026-10-17, recorded the archive's sha256 and size and the commit's
  tree id in `fetched.lock` in this directory (beside the lexicons' entries), and that file is
  committed. Every later download must match it, or the build fails. A changed pin means a new
  commit and a new lock entry, made on purpose.
- A build whose installer lacks a pinned file fails. The app never falls back to
  downloading a bundled file.

### The bundled store an installer ships

The packaging step builds the store the installer carries from this folder with
`cargo run -p tc-app --example bundle_store -- --from bundle/en --out <dir>`. Each export is
checked against `SHA256SUMS` and installed with tc-resources' own installer, each lexicon against
`fetched.lock`; a pin whose file is not here (the OBS pictures, until the packaging step has
downloaded them) is skipped and named, so a build here holds 15 of the 16 installs. The build
ends by writing `BUNDLE-MANIFEST.json` in the store, naming the installs it holds; a start
that finds one of them missing, or no manifest, stops with the name (`docs/APP-DESIGN.md` §4.6).
The packaging step therefore downloads the pictures first and builds the store once. At a first
launch `tc4 serve --bundle <dir>` copies that store into the machine's resource store as the
`Seed` job, with a count of content files, and a repeat launch reads none of them
(`docs/APP-DESIGN.md` §4.6, unit A9). Shipping the archives themselves instead of an expanded
store is still open (`docs/TC4-DELTA-2026-10-16.md` §3.6 item 3).

Licenses: the unfoldingWord resources are CC BY-SA 4.0, © unfoldingWord.
