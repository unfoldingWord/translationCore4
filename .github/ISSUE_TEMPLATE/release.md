---
name: Release
about: One issue per release tag, from the first check to the download page, with every step a person or an AI agent can verify.
title: "Release v"
labels: epic
---

<!--
Title: "Release v<version>" (`Release v4.1.0`, `Release v4.1.0-preview`). One issue per tag; a
release candidate that is replaced gets a new issue that links this one.
How a release works is in `docs/RELEASE.md`; this issue is the checklist for one release of it.
Open it when its milestone gets its first issue, and do "When this issue opens" then
(`docs/RELEASE.md` "Cutting a release"). The other groups are done when they say, not in the
release's last days.
Never type live state into this issue (which jobs are green, how many strings are pending): link
the run, the file or the test that shows it. A box is ticked only with a link to its evidence.
The one exception is the output of `scripts/release/ready.sh`, pasted under "Readiness": it names
its commit and the time it was read, and it is run again for each new commit to tag.
Two kinds of tag:
- A `-preview` tag goes to named testers only. Its `translations` job skips the one test
  `release_has_no_pending_translation`, so testers see pending strings in English (#848); About
  says "preview"; the project format need not be frozen (ruling H9,
  docs/rulings/2026-10-27-H9.md).
- A public tag (`v4.1.0`, `v4.1.1`) needs every box below.
Strike the lines marked *(public only)* for a preview.
Which branch (`docs/RELEASE.md` "Release branches"): below, "the release's branch" is
`release/<major>.<minor>`. An `X.Y.0` release has no release branch before its cut: until then
its branch is `main`, and "The cut" makes `release/X.Y`. A patch (`X.Y.Z`) is on `release/X.Y`
from its first box.
Delete these comments when you file.
-->

## Waiting on the owner

<!-- The one place a question to the owner is kept: not in a later section, and not only in a
working session. Each entry: the question, a recommendation, and what it blocks. The standing
answers are not asked again (`docs/rulings/2026-12-05-release-per-epic.md`, rule 5):
provisional translations ship, marked as provisional; the cut is from the newest nightly-green
`main`; known limits carry over unless an issue closed them; a person checks the installed app
on Windows every time, plus macOS or Linux, alternating. -->

- **Question:** — **Recommendation:** — **Blocks:**

## When this issue opens

<!-- Two or three sentences: the version, whether it is a preview or public, what a translator
gets that the previous version did not, and the version it follows. Name the milestone. -->

- **Version:** v
- **Follows:** v
- **Milestone:**
- **Kind:** preview to named testers | public

<!-- As tC4's release issues did (#546): a cut, after which only a release blocker may enter
(data loss, a project that cannot open, an install that fails); the tag; the publication. A gate
that is not green moves the date; a feature that is not green leaves the release. -->

- **Cut:**
- **Tag:**
- **Published:**

<!-- Add every issue this release waits for to GitHub's "blocked by" list on this issue, so the
list is live. Below, only the gates: the issues that move the date rather than leave the
release. -->

- [ ] Every box of this issue was read once, and each question it raises for the owner is in
      "Waiting on the owner".
- [ ] The dates above are filled.
- [ ] Each known limit of the previous release is copied to "Known limits shipped on purpose",
      confirmed or struck (struck only when an issue closed it).

## As each fix merges

<!-- Each pull request fills its `## For the release` section (`.github/pull_request_template.md`):
the help change, a release note, the new interface text. Do these as those pull requests merge,
not at the tag. -->

### Localization

<!-- tC4's catalogs are in `crates/tc-ui/assets/i18n`; the rebuild's own strings are in
`crates/tc-ui/assets/i18n-rebuild` (its README says how). A key still in `<id>.pending.json`
shows in English in that language. The owner translates (ruling H10,
docs/rulings/2026-10-22-H10.md); the release workflow's `translations` job refuses to build a
public tag while any key is pending, and the nightly `release` run of `main` files an issue
listing the pending keys (`docs/RELEASE.md` "The nightly release run"). -->

- [ ] Every new or changed interface string is in `i18n-rebuild/en.json`, and listed as pending
      in every other language until translated.
- [ ] **Owner:** the pending keys are handed over, and the translated files are merged
      (key into `<id>.json`, out of `<id>.pending.json`).

### Help in the app

<!-- The help pages are the help of https://translationcore.com/tc-help/, in English and in
each other language an app language shows, as translationCore-Suite-website builds it at one
commit. `crates/tc-ui/vendor-help.sh [REV]` builds the site at that commit (`npm ci`,
`npm run build`: Node and Astro), copies the built help byte for byte, and lists each file with
its blob id in `crates/tc-ui/help-pages.txt` (APP-DESIGN AD29, #1031, #1036). `cargo test -p tc-ui`
(`tests/help_pages.rs`) checks every byte, and `cargo test -p tc-server --test help_links` checks
that every link resolves in the app. Order: change the pages in translationCore-Suite-website
first, then re-vendor, then test; a page cannot be edited in this repository. The steps are in
`docs/RELEASE.md` "Refreshing the help": refresh when a help change merges there, not once for
the release. tc-website's `tc-help/` is retired. -->

- [ ] Every screen or flow this release adds or changes has its help page in
      translationCore-Suite-website, and "What's new" (`section-whats-new`) describes this
      release's changes. Link the translationCore-Suite-website pull request.
- [ ] Each help change that merged in translationCore-Suite-website was refreshed here:
      `crates/tc-ui/vendor-help.sh <commit>` was run at that commit, on a computer with Node:
      it built the site at that commit and copied the built help. `help-pages.txt` records that
      commit; `HELP_PIN` in `crates/tc-ui/tests/help_pages.rs` and the default `REV` in
      `vendor-help.sh` are set to it; `cargo test -p tc-ui` and
      `cargo test -p tc-server --test help_links --test help_overlay` pass.

### Pins and third parties

<!-- These are checked by the release workflow (`docs/RELEASE.md` "The checks on every
release"); here, say what changed and link the run that checked it. -->

- [ ] Bundled resources: a resource upgrade (`bundle/en/fetched.lock`) merged to `main` when its
      upstream version was published, not at the release (`docs/RELEASE.md` "Release
      branches"). A patch carries it as a pick.
- [ ] `THIRD-PARTY-NOTICES.txt` names every crate in `Cargo.lock` and every bundled resource
      (`scripts/release/notices.test.mjs`); new crates and resources have their notice.

## Before the tag

### The cut

<!-- After this date only a release blocker enters: data loss, a project that cannot open, an
install that fails. If one enters, the tag below is replaced by the next candidate and this
list is redone for it. -->

- [ ] Every open issue in the milestone is moved to the next milestone, and its edge removed
      from this issue's "blocked by" list.
- [ ] An `X.Y.0` release: a release manager cut `release/X.Y` from the newest commit of `main`
      whose nightly `release` run passed, and one pull request set the branch's version to
      `X.Y.0`; `main` keeps its version (`docs/rulings/2026-12-05-release-per-epic.md`, rule 1).
      A patch: every fix in it is a `Priority/Critical` fix, a content-only update, or a fix to
      the new minor's own work while its preview is out (rule 2); it merged to `main` first and
      reached `release/X.Y` by a pull request that holds `git cherry-pick -x`, or its pull
      request says why it could not (`docs/RELEASE.md` "Release branches").
- [ ] The commit to tag is named here: `<sha>`. It is on `release/<major>.<minor>`.

### Readiness

<!-- `docs/RELEASE.md` "Release readiness (`ready.sh`)": run it with your own `gh` login (a
collaborator's: it lists the secrets' names), not in CI. Its rows are the version, the pending
translations, `HELP_PIN`, the required checks, the `release` run, the repository settings
(`windows-signing`, the rulesets, the `AZURE_*` variables, the help-desk secrets) and the open
`Priority/Critical` issues. -->

- [ ] `scripts/release/ready.sh v<version> <sha>` on the commit to tag shows every row green;
      its output is pasted below.

<!-- Paste the output here. -->

### Scope

- [ ] If this release raises the project format, its capsule set and `FROZEN` marker are merged
      before the commit to tag.
- [ ] *(public only)* The project format this release writes is frozen (H9,
      `docs/rulings/2026-11-09-H9-freeze.md`): `fixtures/capsules/<major>.<minor>/FROZEN`
      exists for `FORMAT_MAJOR`.`FORMAT_MINOR` in `crates/tc-journal/src/format.rs`, and the
      P10 pins pass (`every_kind_has_the_pinned_wire_form`, `the_encoding_is_pinned`,
      `tokens_have_the_pinned_byte_form_and_key`).

### Localization

- [ ] A preview: the release notes say which languages still show some English.
- [ ] The Arabic interface, and Hebrew and Arabic scripture text, were opened once on a built
      app after the string changes; the P8 journeys are green on the tip.

### Help in the app

What Help may say about its own version is still the owner's open question Q31
(`docs/TC4-DELTA-2026-10-19.md`); if it is answered for this release, link the answer.

- [ ] The licence record in the header of `help-pages.txt` still says CC BY-SA 4.0, as the owner
      decided (APP-DESIGN Q-19, #1031).

### Pins and third parties

- [ ] Electronite: the tag and archive sha256 agree in `.github/workflows/release.yml` and
      `scripts/release/stage.sh`. If the shell moved, link its issue and its evidence.
- [ ] Bundled resources: `bundle/en/fetched.lock` pins what the release ships; the `common`
      job's bundle step ends `, 0 skipped,` (`bundle_store` after `fetch-pinned.mjs`).
- [ ] Upgraded Door43 or Aquifer resources: the upgrade path from the previous release's pins
      was walked once on a built app (V4: the app announces, never installs silently).

### Version and notes

- [ ] The release notes draft names the previous version and the project format, so a
      translator who goes back knows which version to take and what it can open
      (`docs/RELEASE.md` "Rolling back").
- [ ] The notes, and the website's "What's new" page, are gathered from the `Release note` lines
      of the pull requests the release holds that the previous tag did not. This prints them,
      each with its merge commit `<m>`, and each pull request that has no such line:

      ```
      gh pr list -R unfoldingWord/translationCore4 --base main --state merged --limit 1000 --search "merged:>=$(git log -1 --format=%cs "$(git merge-base v<previous> <sha>)")" --json number,title,body,mergeCommit --jq '.[] | (first((.body // "") | capture("(?m)^- \\*\\*Release note:\\*\\* *(?<n>.+)$").n) // null) as $n | select(($n // "") | test("^none\\.?\\s*$"; "i") | not) | "#\(.number) \(.mergeCommit.oid) \($n // "(no Release note line) \(.title)")"'
      ```

      The date is that of the commit where the previous tag's line left `main`
      (`git merge-base v<previous> <sha>`), not of the previous tag: a fix merged to `main`
      before a patch tag, and not picked to it, first ships in the next minor (#1128).
      It prints candidates: every pull request merged to `main` since that date, including
      those this release does not hold (a fix that was not picked to a patch, or one merged
      after the cut). Keep a pull request's line only when its merge commit `<m>` is on the
      commit to tag and not on the previous tag: `git merge-base --is-ancestor <m> <sha>`
      succeeds and `git merge-base --is-ancestor <m> v<previous>` fails, or
      `git log -F --grep='cherry picked from commit <m>' v<previous>..<sha>` names its pick.
      Drop it again when its pick already shipped in the previous tag:
      `git log -F --grep='cherry picked from commit <m>' "$(git merge-base v<previous> <sha>)"..v<previous>`
      names a commit. Use the full `<m>` the command prints, not the pull request's head.

      They say, in a translator's words, what this version gives them, the previous version,
      the project format, and the known limits (macOS unsigned and not notarized; anything
      struck above).

### Signing and protections

<!-- `docs/RELEASE.md` "Signing" (ruling H4). Set up once by someone with admin rights. The
Repository settings row of `ready.sh` checks each release that the environment, the rulesets,
the variables and the secrets are there; check here what they hold, since a tag's Windows build
fails at signing without them and nothing is published. -->

- [ ] The `windows-signing` environment's required reviewers are the release managers.
- [ ] The `v*` tag ruleset holds the rules restrict creations, restrict updates and restrict
      deletions, and only release managers are on its bypass list (`docs/RELEASE.md` "Signing").
- [ ] The two `release/*` branch rulesets hold what `docs/RELEASE.md` "Signing" lists: a pull
      request with one approval, the checks `main` requires and `release-base`, and only release
      managers create a release branch.

- [ ] A manual run of `release` on the release's branch with **sign** ticked, approved by a
      release manager, produced a signed Windows installer, checked with
      `Get-AuthenticodeSignature` (command in `RELEASE.md`).

### The tip of the release's branch

- [ ] Each P1–P10 row of `docs/P-LEDGER.md` was read against the `ci`, `app-e2e` and `shell`
      runs of the commit to tag; any row skipped is named here with what it waits for.
- [ ] Each issue the Critical issues row of `ready.sh` lists is closed, or is named below as a
      known limit with the owner's yes.

## The tag

- [ ] **Owner** (or the person the owner names) pushes `v<version>` on the release branch.
      Nobody else pushes release tags. A release manager approves the Windows build's signing
      on the run's page.
- [ ] `translations`, `common`, `build` ×3 and `smoke` ×3 are green on the tag run. Link the
      run.
- [ ] The Windows installer is signed (no `-unsigned` in its name).
- [ ] The installed files are the build's (`installed_manifest_is_the_build_s` and
      `installed_files_are_the_manifest_s` on the smoke run), and on macOS the installed app's
      seal is valid (`installed_app_seal_is_valid`, #969). The installers themselves are not in
      the manifest.
- [ ] `publish` made a **draft** release holding the three installers and three manifests.
- [ ] By hand, on one platform (the tag run reinstalls this build over itself, not the previous
      release): `scripts/release/smoke-installed.sh <platform> <this dist> <previous release's
      dist>`, so a project the previous version wrote opens, and a project this version wrote
      is read-only or refused in the previous one, never written (#46).

### Installed check by a person

<!-- The smoke test is a machine on a fresh runner. One person installs each platform's file
from the draft as a translator would, before the owner publishes. -->

- [ ] Windows: install from the `.exe` as a standard user; About shows this version and the
      tag's commit; Help opens offline.
- [ ] macOS: open the `.pkg` by the README's steps (Privacy & Security, Open Anyway); the app
      starts; About and Help as above.
- [ ] Linux: unzip, start; About and Help as above.
- [ ] On one platform: open a project saved by the previous release; draft a verse; check one
      item; align one verse; sync or exchange once; send one Feedback; restart; the work is
      there.
- [ ] On one platform: uninstall, then install the previous release over the kept folders;
      the project opens as `docs/RELEASE.md` "What the previous version does" says.

### Publication

- [ ] **Owner** publishes the draft. A preview is published as a pre-release.

## After publication

### The website

<!-- The app never checks for new versions on its own; it looks only when a translator asks
(J31, `docs/RELEASE.md` "How the app updates itself"). So the download page and the notes are
still the main ways to reach translators. The page is https://translationcore.com/desktop/
(ruling H16 part 3; its first address, /tc4, redirects there, #1031), in
translationCore-Suite-website. -->

- [ ] *(public only)* The download page offers this version's three files; the links resolve
      to the published release's assets. It need not name the version (owner, 2026-12-10, #1154).
- [ ] *(public only)* The download page says how to open the unsigned macOS package.
- [ ] A preview: the named testers were sent the pre-release link and told what still shows in
      English and what is not promised across a preview (H9).

### The app update

<!-- `docs/RELEASE.md` "How the app updates itself". A draft is never offered, so this is done
after publication. A stable build is offered only stable releases, and a preview build also
newer previews. Skip it while the previous release has no "Check for a new version of
translationCore" in its account menu (it came with J31). -->

- [ ] On each platform, from the previous release installed as a translator has it: the account
      menu's "Check for a new version of translationCore" offers this version, downloads it with
      progress, and "Close and install" (Windows, macOS) installs it, or "Save to Downloads"
      (Linux) saves the zip; About then shows this version, and a project the previous version
      wrote opens as it was. Link what was seen.

### The record

- [ ] `docs/evidence/release-<version>-<date>.md` records the tag's commit, the runs, each
      P row's result or what it waits for, the installed checks, and the rollback target
      (shape: `docs/evidence/rel-1-2026-10-27.md`).
- [ ] The milestone is closed; the next milestone exists.
- [ ] The help desk (the app's Feedback, `docs/contracts/SHELL.md` item 11) is watched for the
      first week; a release blocker found becomes a patch issue linked here.
- [ ] If this release is withdrawn: the steps in `docs/RELEASE.md` "The owner: stop a bad
      release" were followed and linked here.

## Known limits shipped on purpose

<!-- Each with its issue and the owner's yes. The notes repeat this list. Those of the previous
release carry over unless an issue closed them (rule 5). -->

## Assumptions

<!-- Defaults chosen where the process was silent. A question for the owner goes in "Waiting on
the owner", not here. Standing ones:
- The help pages are not also published on translationcore.com with the commit the app
  vendored: no document in this repository says they are.
- A `-preview` tag goes on `release/X.Y` after the cut: it builds from its minor's version
  (rule 4, #1127), which `main` does not carry (rule 1). -->
