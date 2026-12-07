# Ruling: a release after every epic

- Asked: 2026-12-04 and 2026-12-05, in the session that wrote epic #1122. v4.1.1 took three days
  from its cut (1 December) to publication (4 December): seven pull requests to `release/4.1`,
  each with its own review, three `release` runs that failed on untranslated text already on
  `main`, and four questions to the owner on the tag's target day (#1055).
- Answered: 2026-12-05, the owner, in the session that rewrote epic #1122 to "release after
  every epic". The rules below are the epic's "Decided by the owner, 2026-12-05", rules 1 to 5.

## The rules

1. **An epic is a minor release.** When an epic's last child merges, `release/X.Y` is cut from
   the newest commit of `main` whose nightly `release` run passed. One pull request sets the
   branch's version to `X.Y.0`. `main` keeps its version until then.
2. **A patch release `X.Y.Z`** is for a `Priority/Critical` fix or for a content-only update
   (bundled resource pins, help). Other fixes ride the next minor and are not picked. A fix to
   the new minor's own work, found while its preview is out, is picked.
3. **A minor with no epic** is cut when 3 weeks pass with no tag while fixes wait on `main`.
4. **Previews.** A `vX.Y.0-preview` or `vX.Y.0-previewN` tag (the form of `v4.1.0-preview` and
   `v4.1.0-preview2`) builds from `version = "X.Y.0"` (#1127), so a preview and the public tag
   need no version pull request of their own.
5. **Standing answers** to the questions asked at every release: provisional translations ship,
   marked as provisional; the cut is from the newest nightly-green `main`; known limits carry
   over unless an issue closed them; a person checks the installed app on Windows every time,
   plus macOS or Linux, alternating. The release issue's "Waiting on the owner" holds only new
   questions.

These rules work inside `docs/rulings/2026-11-19-release-branches.md`, whose rules 1 to 8 stand.
Rule 1 replaces one line of that ruling's "What follows from the rules" ("The version of a
patch"), which was that session's reading and not one of the owner's rules: `main` is no longer
set to the next minor's version when `release/X.Y` is cut. In the session of 2026-12-05 the
owner was concerned that builds of `main` would name a version not yet released.

## Effect for translators

None directly. Releases come more often, each after an epic, and a fix that is neither critical
nor content waits for the next minor instead of a patch.

## Changes

`docs/RELEASE.md` ("Release branches", "Cutting a release", "Refreshing the help"),
`CONTRIBUTING.md` (steps 7 and 8), the Release issue template
(`.github/ISSUE_TEMPLATE/release.md`) and the new pull request template
(`.github/pull_request_template.md`) (#1102). The nightly run starts `release` on `main`
(`.github/workflows/ci.yml` `nightly-release`), so rule 1's "nightly `release` run" exists.
