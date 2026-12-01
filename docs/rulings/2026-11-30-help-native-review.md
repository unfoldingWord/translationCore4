# Help: a native review of the help translations does not hold a refresh or a release

- Asked: 2026-11-30, while preparing v4.1.1 (#1055). The help in the app still shows the Align
  labels that 4.1.1 changes (#1045, #1056). `docs/RELEASE.md` said to move the help pin to the
  commit that holds reviewed translations, and the release issue had a box for that review.
  translationCore-Suite-website's `docs/native-review.md` lists no reviewed language, so the help
  shipped in v4.1.0 had no review either.
- Answer: 2026-11-30, the owner: "We need to drop the restriction for native checking on the help
  so we can update the help", then "Fix the docs/issues by dropping the native review. We'll do
  it as we can."

## The rule

1. The help pin moves when the site's help changes. It does not wait for a native review of the
   help translations.
2. Native readers review the help translations in translationCore-Suite-website when readers can
   be found. Its `docs/native-review.md` lists the languages that have had a review. A review
   that lands comes in with the next refresh.
3. The release issue has no box for that review.

## Changes

`docs/RELEASE.md` "Refreshing the help", `docs/APP-DESIGN.md` Q-19, and the Release issue
template (`.github/ISSUE_TEMPLATE/release.md`).

## Effect for translators

Nothing changes at once: no help language has had a native review, before or after this ruling.
The help can now follow the app when a screen changes, such as the Align pages naming the gateway
Bible by its abbreviation, as the screen does since #1045.
