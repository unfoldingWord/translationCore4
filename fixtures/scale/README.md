# Scale fixtures

The real data behind `docs/PERFORMANCE.md`. Psalms is the largest book, so every budget is
measured on it. The project owner supplied the unfoldingWord files on 2026-10-15.

## Releases

The unfoldingWord releases the corpus uses (UHB 3.0.0, UGNT 0.34; ULT, UST, tN, TWL, tW and
tA v92) ship with the app, so they live in `bundle/en/` at the repository root, byte for byte, with their
pins and checksums. The v92 ULT, tN and TWL releases do not contain 1CH, 2CH, ISA, JER or EZK.
For those five books the corpus generator uses the v89 row counts in
`../tc4/conformance-fixtures/check-density.json` and labels the rows as generated.

## `psa/`: Psalms

| Path | What it is | Source | sha256 |
|---|---|---|---|
| `en_ult/19-PSA.usfm` | unfoldingWord Literal Text v92, Psalms, aligned to the Hebrew: 2,461 verses, 21,600 `\zaln-s` groups, 42,293 words | `en_ult/ingredients/PSA.usfm` in `bundle/en/en_ult_v92.sb.zip`, unchanged; its `\id` line says translationCore exported it on 2023-10-09. Its alignments were made against an older UHB than 3.0.0, so some Hebrew words differ, as in a real project after a resource upgrade | `49d5321ddb98dc3ff32119f6167aa6f24a2b93b6dcb99195d0a7ef78057efd6c` |
| `hbo_uhb/19-PSA.usfm` | UHB 3.0.0 Psalms: 2,461 verses, 19,587 words | `hbo_uhb/ingredients/PSA.usfm` in `bundle/en/hbo_uhb_v3.0.0.sb.zip`, unchanged | `65ee8cad3b1f5a51f3b1def641720aceb2dfa24e167cca3bf7a69ba611c378de` |
| `en_tn/tn_PSA.tsv` | translationNotes v92, Psalms: 8,212 rows, 8,052 with a Hebrew quote | `en_tn/ingredients/PSA.tsv` in `bundle/en/en_tn_v92.sb.zip`, unchanged | `13d2aeb1903e21a0275ea6df7a10e47cd6cf69eee8f5961c75180995ce3f7a15` |
| `en_twl/twl_PSA.tsv` | translationWords Links v92, Psalms: 7,683 rows | `en_twl/twl_PSA.tsv` of the Door43 repository at the v92 commit `68117105d1c155d97e648ccdcdd8a70e9280bf11`, unchanged (the same bytes as at v91); `en_twl/ingredients/PSA.tsv` in `bundle/en/en_twl_v92.sb.zip` holds the same rows with each `TWLink` written `./payload/<category>/<slug>.md` (`bundle/en/README.md`) | `cb254eeaa6d9f442eccd642aa6cda862ec0f238ee330b1a5576269870fc8ccd4` |
| `web/web_psa.usx` | World English Bible British Edition, Psalms, USX 3.0: 2,461 verses | `test/test_data/usx/web_psa.usx` in https://github.com/Proskomma/proskomma-core at commit `0204ad3` | `a80457f92ac663a2d43777ac94f82ddfb8d4ff8b5bb0acf5e9659f138f029514` |

Licenses: the unfoldingWord resources are CC BY-SA 4.0,
© unfoldingWord. The World English Bible is in the public domain.
