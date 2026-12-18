# Vendored resource fixtures (derive-at-full-strength — OPEN-QUESTIONS #15)

Real one-book slices of published Door43 resources, cut from the DCS **sb-zip
export** of each pinned release (the pin path decided in OPEN-QUESTIONS #24).
Fetched 2026-08-03. Do not edit these files — refetch to update, and record the
new provenance here.

Each directory is `<repo>@<tag>/` and contains the slice plus the export's own
`metadata.json` **unmodified**. The metadata is the authoritative provenance:
`identification.primary.dcs[...].revision` is the tag's commit SHA, verified
against the project pins by the test suite. This README adds only what the
metadata cannot say: the fetch date, the pin slot each fixture serves, and the
fact that these are one-book slices of the full export.

| Directory | Source (sb-zip) | Tag commit SHA (from export metadata) | Pin slot served |
|---|---|---|---|
| `en_tn@v86/` | `git.door43.org/unfoldingWord/en_tn/sb/v86.zip` | `c354b8ae66a23c485bf6f38fd35bd8f7ef81e4e5` | fallback `translationNotes` |
| `en_twl@v86/` | `git.door43.org/unfoldingWord/en_twl/sb/v86.zip` | `570e76d0024c847689e48a20e2ac1a1d2c6eb6e3` | fallback `translationWordsLinks` |
| `en_twl@v91/` | `git.door43.org/unfoldingWord/en_twl/sb/v91.zip` (fetched 2026-10-12 through `dev-env/scripts/cache-resource.zsh`; `metadata.json` only, no slice — its `ingredients` list the 59 book TSVs the release contains; issue #644, D96) | `7cbb3419f79780ce84b92ad7d42bd476cc5d8a64` | fallback `translationWordsLinks` (the shipped pin) |
| `es-419_tn@v66/` | `git.door43.org/Es-419_gl/es-419_tn/sb/v66.zip` | `22f3d0c61e2ab4701cb869547de9c3c43da07208` | primary `translationNotes` |
| `en_ta@v86/` | `git.door43.org/unfoldingWord/en_ta/sb/v86.zip` | `c7caddfb474efd713f36b35a3ffc927866c7b180` | fallback `translationAcademy` |
| `en_obs-tn@v13/` | `git.door43.org/unfoldingWord/en_obs-tn/sb/v13.zip` (fetched 2026-09-17 through `dev-env/scripts/cache-resource.zsh`) | `e86138ea13f619f09f7a6dcaa60592716d407fe4` | fallback `obs-tn` (§10.6) |
| `en_obs-twl@v3/` | `git.door43.org/unfoldingWord/en_obs-twl/sb/v3.zip` (fetched 2026-09-17, same path) | `44ebc9fafe8101665f985007d566f5036a2be85b` | fallback `obs-twl` (§10.6) |
| `en_obs-tq@v10/` | `git.door43.org/unfoldingWord/en_obs-tq/sb/v10.zip` (fetched 2026-09-18, same path; the whole `OBS.tsv`, 672 rows) | `01b92fe8793d62cff3a2221f5174c768cbad3dc1` | fallback `obs-tq` (§10.6, R-10.6.3) |
| `en_tw@v91/` | `git.door43.org/unfoldingWord/en_tw/sb/v91.zip` (copied 2026-10-12 from the rig cache `dev-env/resources-cache/en_tw-v91-unwrapped.zip`; the whole `2SA.tsv`, 3316 rows, and `TIT.tsv`, 182 rows, plus the export's `metadata.json`, 1021 ingredients) | `ff5b3852c27c3a0d01b109e482eb26047dcd20e2` | the shipped `translationWords` and `translationWordsLinks` pin (installedSuite.js); the §4.2 tw article gate (issue #643): `2SA.tsv` row `vwrw` links `kt/arcofthecovenant.md`, which the export does not carry |
| `id_gst@v16/` | `git.door43.org/bahtraku/id_gst/sb/v16.zip` (fetched 2026-11-11 with `curl`, 270,448 bytes, sha256 `9c5ced071f253f756f6c1e806a1ca9b07be208bfaf21277b98d67ff78a09700a`; the whole `TIT.usfm` and the export's `metadata.json`, 10 ingredients; © BAHTRAKU 2025, CC BY-SA 4.0; issue #996) | `70003541b063cc647beb6708767e07eae9ba8dcb` | the Indonesian package's `simplifiedText` |
| `id_glt@v105/` | `git.door43.org/bahtraku/id_glt/sb/v105.zip` (fetched 2026-11-11, same way, 209,491 bytes, sha256 `71672e23d5df5c0bfe013aeeba188a6ac019cc8e053d05396e24f3429d6790ba`; the whole `TIT.usfm` and the export's `metadata.json`; © BAHTRAKU 2025, CC BY-SA 4.0; issue #996) | `1cf26ea1b15f2a24da71d4a517145f3ccab7c0bc` | the Indonesian package's literal Bible pane (`glt`) |
| `ar_avd@v6.9/` | `git.door43.org/BSOJ/ar_avd/sb/v6.9.zip` (fetched 2026-12-07 with `curl`, 9,954,095 bytes, sha256 `3e9b4afccead417cd29912307b5edf420698e97483c9491129d76d15742096d4`; the whole `TIT.usfm`, 132,692 bytes, and the export's `metadata.json`, 67 ingredients; © BSOJ 2024, CC BY-SA 4.0, and unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07); issue #1139) | `3ba2e7f1d2fb3c5b9c9682dcc20d09b6f3770c06` | the Arabic package's literal Bible pane (`glt`) |
| `ar_arst@v4.9/` | `git.door43.org/BSOJ/ar_arst/sb/v4.9.zip` (fetched 2026-12-07, same way, 11,322,443 bytes, sha256 `826ac4646542eb81dc09a5942ce249124c1afe0d61d4300d498ea1ffc5b66c15`; the whole `TIT.usfm`, 178,942 bytes, and the export's `metadata.json`, 67 ingredients; © BSOJ 2024, CC BY-SA 4.0, same permission; issue #1139) | `4ca61e76462b4ce5b86116306f7bcdf1d25447f9` | the Arabic package's `simplifiedText` |
| `ar_tn@v6.1/` | `git.door43.org/BSOJ/ar_tn/sb/v6.1.zip` (fetched 2026-12-08 with `curl`, 7,829,269 bytes, sha256 `69bfefacb659f65aefd0f1af638bd85ca581eb4a5e3fb745129f8031d0790f52`; the whole `TIT.tsv`, 209 rows, every one in Arabic, and the export's `metadata.json`, 67 ingredients; © BSOJ 2024, CC BY-SA 4.0; unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07), and as translations of unfoldingWord's CC BY-SA 4.0 helps they carry that license (Birch, 2026-12-08); issue #1145) | `14400d4155ddd066d4335fbea602f00d9243b666` | the Arabic package's `translationNotes` (the registry's `seen` release) |
| `ar_twl@v6/` | `git.door43.org/BSOJ/ar_twl/sb/v6.zip` (fetched 2026-12-08 with `curl`, 1,256,214 bytes, sha256 `bd99cee2bb3f67521c6ae31ea01e324ddd355e5c22d6c6582a863424c12917bb`; the whole `TIT.tsv`, 188 rows, and the export's `metadata.json`, 990 ingredients; © BSOJ 2026, CC BY-SA 4.0; unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07), and as translations of unfoldingWord's CC BY-SA 4.0 helps they carry that license (Birch, 2026-12-08); issue #1145) | `21e79eb306d94e044bd025ad5b0fb9794f914d1b` | the Arabic package's `translationWordsLinks` (its latest release, which a download with no pin fetches) |
| `ar_tq@v4/` | `git.door43.org/BSOJ/ar_tq/sb/v4.zip` (fetched 2026-12-08 with `curl`, 80,335 bytes, sha256 `636a16e46615b26b8f4fde92579f3a987d4729987991cb8932bcc7a7900e90bf`; the whole `1TI.tsv`, 68 rows, every one in Arabic, and the export's `metadata.json`, 18 ingredients; © BSOJ 2026, CC BY-SA 4.0; unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07), and as translations of unfoldingWord's CC BY-SA 4.0 helps they carry that license (Birch, 2026-12-08); issue #1145. BSOJ has not translated Titus's questions: v4, its latest release, holds no `TIT.tsv`, and v3 and v3.1 hold Titus's English rows. So this slice is 1 Timothy, where the questions card is proved (Birch, 2026-12-08)) | `5ef3dfee029f6ea23fc450be43ccd7dfa6481b24` | the Arabic package's `translationQuestions` (its latest release, which a download with no pin fetches) |
| `ar_tw@v5/` | `git.door43.org/BSOJ/ar_tw/sb/v5.zip` (fetched 2026-12-08 with `curl`, 2,473,518 bytes, sha256 `28e70e8baa621f16cc1bd5a3e7843031834fc3df6b4f990fbbec85bd7f5d2ea3`; the whole `TIT.tsv` (the same bytes as `ar_twl@v6`'s) and the 93 articles its links name, 80 of them in Arabic, and the export's `metadata.json`, 1030 ingredients; © BSOJ 2024, CC BY-SA 4.0; unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07), and as translations of unfoldingWord's CC BY-SA 4.0 helps they carry that license (Birch, 2026-12-08); issue #1145) | `7c233628947dee9ad1da0b1d6deddac663e66574` | the Arabic package's `translationWords` (the registry's `seen` release) |
| `ar_ta@v3/` | `git.door43.org/BSOJ/ar_ta/sb/v3.zip` (fetched 2026-12-08 with `curl`, 735,467 bytes, sha256 `b4e25f65a65b2187a11cbfcc75d7084ebb3538ef2345c2760bd7f3ca88b6fb79`; `translate/toc.yaml` and the 29 translate articles the Titus notes of `ar_tn@v6.1` cite (`01.md`, `title.md`, `sub-title.md`), all in Arabic, and the export's `metadata.json`, 729 ingredients; © BSOJ 2025, CC BY-SA 4.0; unfoldingWord has BSOJ's full permission to use the text (Birch, 2026-12-07), and as translations of unfoldingWord's CC BY-SA 4.0 helps they carry that license (Birch, 2026-12-08); issue #1145) | `a25e9ac3d19bdef1923a758cbcf86154e809d28e` | the Arabic package's `translationAcademy` (the registry's `seen` release; v2 is the same commit) |
| `hi_glt@v8/` | `git.door43.org/translationCore-Create-BCS/hi_glt/sb/v8.zip` (fetched 2026-12-08 with `curl`, 3,317,180 bytes, sha256 `0e2c9186943e58714df296fce39935c5ca9549af154a0ea88326d37d135ce203`; the whole `TIT.usfm`, 160,690 bytes, sha256 `38a7f95cf25cdbb2636d7e0ab1cc03b1aa4b1f57dfda32d2a99df0a27fb9c93b`, and the export's `metadata.json`, 34 ingredients; © BCS 2025, CC BY-SA 4.0, by the export's `LICENSE.md` and its `metadata.json`; issue #1147) | `dc667b73062633734efbda6919fb48fa4433def2` | a Hindi gateway package's literal Bible pane (`glt`) |
| `hi_gst@v8/` | `git.door43.org/translationCore-Create-BCS/hi_gst/sb/v8.zip` (fetched 2026-12-08, same way, 4,462,012 bytes, sha256 `663ec418ae91cba92b2242c189c6bf0e8433445e4ab6d470363c9721b8c543cd`; the whole `TIT.usfm`, 226,909 bytes, sha256 `0d8601f13462c7360229c575adb459ee6f06d2074ac7d08db425a9887ae8be2d`, and the export's `metadata.json`, 34 ingredients; © BCS 2025, CC BY-SA 4.0, same way; issue #1147) | `a7a594d463312c31a7f8822d1178e2df17552747` | a Hindi gateway package's `simplifiedText` |
| `hi_tn@v9/` | `git.door43.org/translationCore-Create-BCS/hi_tn/sb/v9.zip` (fetched 2026-12-17 with `curl`, 459,476 bytes, sha256 `cbd4ba44eea18cc8dc1eb58e905801572961fe5847597cac38937b7cd84403ac`; the whole `ACT.tsv`, 2,571,760 bytes, sha256 `557d44e08d4f4d53b3a7b0d2b928cc18b2d41bc638ad5e0242c7cf5a9cbbd92e`, 3522 data rows, line 13 malformed, and the export's `metadata.json`, 2 ingredients; © BCS 2025, CC BY-SA 4.0, by its `metadata.json`; issue #1211) | `65f70656bc3a68ae736d8030de667c1dc36d5992` | a Hindi gateway package's `translationNotes` (Acts, broken at line 13) |

Slice contents (paths flattened, `ingredients/` prefix dropped, `/` → `-`):

- `*_tn/twl`: `TIT.tsv` — the whole Titus TSV, byte-identical to the export.
- `ar_tn`, `ar_twl`, `ar_tq`, `ar_tw`, `ar_ta`: the export's own tree under
  `ingredients/`, not flattened, so a test can install the folder as it is. Every file is
  byte-identical to the export (its `ingredients` entry's md5 and size match).
- `ar_avd`, `ar_arst`, `hi_glt`, `hi_gst`: `TIT.usfm` — the whole Titus book, byte-identical to the
  export (its `ingredients` entry's md5 and size match).
- `en_ta`: `translate-toc.yaml` (the translate manual's toc — the tN groupId
  target space) + one full article (`translate-figs-abstractnouns-01.md` +
  `title.md`) as the article-shape fixture.

Ground truth (counted at vendor time; the test suite asserts these):

- `en_tn@v86/TIT.tsv`: 206 data rows; 49 have no SupportReference (plain notes,
  never checks) → **157 derivable items**, 28 distinct groupIds, all 28 present
  in the tA v86 translate toc. Category distribution through the tC3 map:
  grammar 71, figures 53, culture 26, other 6, discourse 1.
- `en_twl@v86/TIT.tsv`: **188 derivable items**; TWLink categories kt 111,
  other 71, names 6.
- `es-419_tn@v66/TIT.tsv`: 216 data rows → **112 derivable items**; 89 of the
  157 en checkIds also exist in es (cross-language re-attach exercises both the
  checkId-match and the fallback-key paths on real data).
- `en_obs-tn@v13/OBS.tsv`: the WHOLE export — one file covers the fifty
  stories; `Reference` is `story:frame`, frame 0 the story title. 2325 data
  rows; 58 are title notes (`N:0`) and none of those carries a SupportReference,
  so for OBS every row is a check (**2325 items**; issue #291). `Occurrence` is
  1 in every row.
- `en_obs-twl@v3/OBS.tsv`: the whole export, **2381 items**; `Occurrence` is 1
  in every row (D74 §8, R-10.5.1); no frame-0 rows; story 1 has 35.

Adding a book: create the same files for the new book in each directory (same
export, same tag) and extend the suite's per-book expectations — the layout is
per-book by design (multiple books are the declared next step).
