# The list of differences from tC4 4.0 is no longer kept

- Asked: 2026-12-01, during the v4.1.1 release (#1055). The pick of #1079 to `release/4.1`
  (#1090) carries two entries of `docs/DIFFERENCES.md`. That file lists where this app, the Rust
  build, differs from tC4 4.0, the JavaScript (React) build on branch `legacy-4.0`. Rule 3 of
  `docs/rulings/2026-10-29-tc4-is-history.md` asked every change to a screen or behavior that
  came from tC4 to add an entry there.
- Answer: 2026-12-01, the owner: "If differences is showing the differences between the old React
  build and the new Rust build, then we need to get rid of the differences requirement. That's an
  old requirement that was droped with the release of 4.1.0."

## The rule

1. A change to a screen or behavior that came from tC4 needs no entry in `docs/DIFFERENCES.md`
   and no "Differs from tC4" line in its journey. This replaces rule 3 of
   `docs/rulings/2026-10-29-tc4-is-history.md`. The rest of that ruling stands.
2. `docs/DIFFERENCES.md` stays as a record. Its entries, the journeys' "Differs from tC4" lines
   and the code comments that cite it are not rewritten.

## Changes

`AGENTS.md` "tC4 and its design system", `CONTRIBUTING.md` "Where knowledge goes",
`docs/PLAN.md` "How a new feature enters", `docs/VISION.md` V8, `docs/FUNNEL.md` §6,
`docs/JOURNEYS.md` "Rules", `docs/MAP.md` (the file moves to "Records"), the head of
`docs/DIFFERENCES.md`, and the Release issue template (`.github/ISSUE_TEMPLATE/release.md`)
(#1091).

## Effect for translators

None. The app does not change. Only the way a contributor documents a change does.
