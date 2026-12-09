# Rebuild-only design system additions

The design system in `../ds` is tC4's, byte for byte (`crates/tc-ui/vendored-from-tc4.txt`).
What only the rebuild adds to it lives here, and `crates/tc-ui/app/index.html` links it after
`ds/styles.css`, so a token set here replaces tC4's.

- `devanagari.css` registers Noto Sans Devanagari and puts it in `--font-ui` (#613).
- `indic-serif.css` registers the Noto Serif face of each of seven Indic scripts and names it
  in a `--font-<script>` token, the face a gateway Bible in that script is set in (#1147).
- `fonts/` holds these faces and their OFL texts. `scripts/release/notices.mjs` copies every
  `OFL-*.txt` here into `THIRD-PARTY-NOTICES.txt`.

`crates/tc-ui/tests/vendored_assets.rs` allows this folder beside the vendored files.
