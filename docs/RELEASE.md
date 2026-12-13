# Releasing translationCore 4

How the app is built, tested and released for Windows, macOS and Linux (card G3; owner rulings
H3, H4, H10 and H16). The pipeline is `.github/workflows/release.yml`; its scripts are in
`scripts/release/`.

## What a release is

- **Version:** semver, from `[workspace.package] version` in `Cargo.toml`; a preview tag adds
  its `-previewN` to it ("Cutting a release"). The first public
  release is 4.1.0 (H16 part 1). Before it, `4.1.0-preview` (tag `v4.1.0-preview`) goes to named testers only: About says "preview". `4.1.0-preview2` (tag `v4.1.0-preview2`) is the build at the format 1.0 freeze, for the same testers; CI's `format-older-reader` job drives that build on every merge-queue run (H9, `rulings/2026-10-27-H9.md` and `rulings/2026-11-09-H9-freeze.md`; STORAGE §12.3). A patch fixes, a minor adds, a major breaks an older
  project or sync peer.
- **Names (H16 part 3):** the app shows itself as **translationCore**; it is installed as
  **translationCore 4** (install folder, Start menu, Applications). The download page is
  https://translationcore.com/desktop/ (#1031); its first address, /tc4, redirects there.
- **Platforms (H3):** Windows 10 x64 and later, macOS 13 and later on Apple silicon, Ubuntu 22.04
  x64 and later. The runners that build and test them are windows-2025, macos-15 and ubuntu-24.04.
- **Files:** `translationCore4-<version>-windows-x64.exe` (`-unsigned` when not signed), a per-user
  installer that needs no administrator; `translationCore4-<version>-macos-arm64-unsigned.pkg`;
  `translationCore4-<version>-linux-x64.zip`; and one `BUILD-MANIFEST-<platform>.json` each.
- **THIRD-PARTY-NOTICES.txt** (beside `LICENSE` in the installed app; in
  `Contents/Resources` on macOS): the licence of every crate in `Cargo.lock`, tc-rst's NOTICE
  files, the fonts' OFL texts, Electronite's licence, and an attribution block (title, creator,
  rights, source, changes) for each bundled Door43 resource, as CC BY-SA asks. About
  translationCore shows it under Third-party licenses, read from this file with no network: the
  launcher passes its path to `tc4 serve --notices` (#606).
- **BUILD-MANIFEST.json** (also inside each installed app): the commit, the version, the platform,
  Electronite's tag and archive sha256, and the sha256 and size of every shipped file. About shows
  the same commit (`app/hello`'s `build.commit`), and the smoke test checks they match. The
  manifest records every shipped regular file as it ships, after signing (the symbolic links
  inside Electron's frameworks are not files and are not recorded), with two exceptions on macOS,
  named in its `unrecorded` list: `Contents/MacOS/Electron` and
  `Contents/_CodeSignature/CodeResources`. They hold the bundle's own signature, which seals the
  manifest in, so they are written after it and cover it rather than the other way round
  (`scripts/release/seal-macos.sh`; #969). On Windows and Linux `unrecorded` is empty.
  `node scripts/release/manifest.mjs --check <BUILD-MANIFEST.json> --root <app>` checks a
  staged or installed app against its manifest; packaging and the smoke test run it.

## Where things live on the translator's computer

| What | Where |
|---|---|
| The app | Windows `%LOCALAPPDATA%\Programs\translationCore 4`; macOS `/Applications/translationCore 4.app`; Linux the unzipped `translationCore 4` folder |
| Projects | `translationCore4/projects` in the home folder (H16 part 2) |
| App data: resources, settings, drafts, logs | `app-data` in the shell's user-data folder: Windows `%APPDATA%\translationCore4`, macOS `~/Library/Application Support/translationCore4`, Linux `~/.config/translationCore4` |

Uninstalling or updating replaces only the app. Projects and app data stay (tC4 #44); the smoke
test checks it.

A newer installer replaces the installed app (#1016). On Windows, Inno Setup finds the earlier
install by its `AppId` and installs into the same folder; once the install has succeeded, it
removes every file the installed build's `BUILD-MANIFEST.json` named that the newer build's does
not, so a file the newer build no longer has (the older UI folder, a library an older Electronite
had) does not stay, and a cancelled or failed Setup leaves the older app whole. On macOS the pkg writes only
`/Applications/translationCore 4.app`, so its scripts (`scripts/release/macos-preinstall.sh`,
run before and after the install) look for a translationCore 4 anywhere else: by bundle id
through Spotlight, in Applications and the home folder of the person at the screen, and, for a
Mac that does not index, in Applications and that person's Applications, Desktop and Downloads.
A copy on another disk or in another person's folder is not looked for, nor is one outside
those four folders on a Mac that does not index.

- When a translationCore 4 is found, at the install location or elsewhere, the installer asks
  before anything is replaced. *Replace* installs, then removes the copies elsewhere that it
  listed. *Cancel*, or no answer in five minutes, installs nothing and removes nothing; Installer
  then reports a failed installation, which is the only way a pkg script can stop.
- With nobody to ask (`installer -pkg` in a terminal, or nobody logged in), or when the question
  cannot be shown, it installs and removes nothing elsewhere: no copy is removed that a person
  was not shown.
- The tC4 4.0 beta (`translationCore4.app`, the same bundle id) is not a translationCore 4 and
  stays beside it (H16 part 3).

On Linux the translator deletes the old folder and unzips the new one. The app's own update
saves the zip to Downloads and says these steps ("How the app updates itself" below).

The installed bundle's `CFBundleShortVersionString` and the pkg receipt (`pkgutil --pkg-info
org.unfoldingword.translationcore4`) carry the app's whole version, such as `4.1.0-preview2`;
`CFBundleVersion` carries its numbers, `4.1.0`.

## Release branches

A release goes out from its release branch, so work keeps merging to `main` while a release is
prepared (ruling `docs/rulings/2026-11-19-release-branches.md`). Each epic is a minor release,
and a patch is only for a critical fix or new content (ruling
`docs/rulings/2026-12-05-release-per-epic.md`).

- **One branch for each minor release**, named `release/<major>.<minor>` (`release/4.1`). It
  gets fixes only, never a feature.
- **The cut.** When an epic's last child merges, or when 3 weeks pass with no tag while fixes
  wait on `main`, a release manager cuts `release/X.Y` from the newest commit of `main` whose
  nightly `release` run passed: `git push origin <sha>:refs/heads/release/X.Y`. The release
  managers are the people who may push `v*` tags; nobody else can create a `release/*` branch.
  One pull request then sets the branch's version to `X.Y.0`. `main` keeps its version, and
  takes the next minor's work.
- **A fix.** Merge the fix to `main` first, through the merge queue. Then open a pull request to
  the release branch that holds `git cherry-pick -x <commit>`; the `-x` line records the commit
  on `main`. If the fix cannot apply to `main` (the code there changed, or the change is the
  version of a patch), write it on the release branch and give the reason in the pull request.
- **What is picked.** A `Priority/Critical` fix, a content-only update (bundled resource pins,
  help), or a fix to the new minor's own work while its preview is out. Open the pick when the
  fix merges to `main`. Any other fix rides the next minor.
- **Content lands as it is published.** A bundled-resource upgrade (`bundle/en/fetched.lock`)
  merges to `main` when its upstream version is published, not at a release. A patch may carry
  it as a pick.
- **The checks.** A release branch has no merge queue. A pull request to it runs the checks a
  change to `main` must pass (`AGENTS.md` "How work lands") and needs one approving review. A
  repository admin may merge one without them (the owner, 2026-12-09, for #1155, which the
  review bench held only for its size); the checks on the merged commit still have to pass for
  `ready.sh`. It must be up to date with the release branch before it merges. Nobody can push to a release
  branch without a pull request, force-push it or delete it. The merge then runs `ci`,
  `app-e2e` and `shell` on the branch, so the commit to tag has runs of its own.
- **Open the pull request against the release branch.** GitHub runs nothing when the base of a
  pull request changes, and on a pull request to `main` the full checks are skipped, which
  GitHub counts as passed. So a pull request opened against `main` and then pointed at the
  release branch lacks the `release-base` check and cannot merge. Push a commit to it (an empty
  one will do): every check then runs for the release branch. Push a commit after any other
  change of base too, also from one release branch to another: `release-base` has passed there
  already, so nothing stops a merge whose checks ran for the old base.
- **The tag.** Each `vX.Y.Z` is tagged on its release branch ("Cutting a release" below).
- **The end.** Picks to a release branch stop when the next minor release ships.

4.1 is the one exception to the cut: `v4.1.0` was tagged on `main`, before `release/4.1`
existed. A release branch cut from a commit that lacks the change of #1039 has workflows that
do none of this. Its first pull request is the pick of that change, which runs the checks on
itself. Until it merges, a pull request that does not hold these workflows cannot merge,
because it does not report `release-base`.

## Cutting a release

Each release has one GitHub issue, opened from the **Release** issue template
(`.github/ISSUE_TEMPLATE/release.md`), titled `Release v<version>`. It is the checklist for the
steps below and for what the pipeline does not check: the translations handed to the owner, the
help pages re-vendored from translationCore-Suite-website, the download page, the installed check by a person, and
the evidence written afterwards. A box is ticked only with a link to its evidence.

The release issue is opened when its milestone gets its first issue, and its first group of
boxes ("When this issue opens") is done then; it does not wait for the fixes. Its "Waiting on
the owner" is the one place a question to the owner is kept, and it holds only questions that
the standing answers do not cover (`docs/rulings/2026-12-05-release-per-epic.md`, rule 5). Each
pull request carries its part of the release in its `## For the release` section
(`.github/pull_request_template.md`): the help change, a release note, the new interface text.

1. Set `[workspace.package] version` in `Cargo.toml` to the tag's, less its `v` and any
   `-preview` part, by pull request to the release branch (`Cargo.lock` changes with it). That
   pull request runs only the lints and `unit` when it changes nothing but that version
   (`scripts/ci-changes.sh` reads its patch; any other file runs every check). Its merge runs
   every check on the branch, which `ready.sh` needs. For an
   `X.Y.0` this is the one pull request after the cut. A preview tag, `vX.Y.Z-preview` or
   `vX.Y.Z-previewN` (N a whole number from 2), builds from version `X.Y.Z`, so
   `v4.2.0-preview`, `v4.2.0-preview2` and then `v4.2.0` need no version pull request between
   them (#1127). About, the feedback report, the installer names and `BUILD-MANIFEST.json` carry
   the tag less its `v`, such as `4.2.0-preview2`: `release.yml` passes the tag to every build as
   `TC4_BUILD_TAG`, and `Cargo.toml` never carries the `-preview` part. The release is titled
   from the tag. Then, on the release branch, the owner (or someone the owner names) pushes the
   tag: `git tag v4.1.0 && git push origin v4.1.0`. Nobody else pushes release tags.
2. The tag runs `release`. It builds nothing for a tag that is not `v` and that version, alone
   or followed by `-preview` or `-previewN` (INV-A-RELEASE-TAG-IS-ITS-VERSION-OR-ITS-PREVIEW;
   `v4.2.0-rc.1`, `v4.2.0-preview1` and `v4.2.1-preview` are refused on version `4.2.0`), or
   while any interface string is untranslated (job `translations`,
   `cargo test --release -p tc-api --test refusals`; rulings/2026-10-22-H10.md). A `-preview` tag
   skips the translation check only, so testers see any pending string in English (#848).
   Running a refused tag again changes nothing: it still names the same commit. Fix what the
   refusal names by pull request, then the owner deletes the tag and pushes it from the new
   commit.
3. Each platform is built, installed on a fresh runner of its own system and smoke-tested there.
   Only when every job passed does `publish` make a **draft** GitHub release with the installers
   and manifests.
4. The owner reads the draft, adds the release notes (what the translator gets, gathered from
   the `Release note` lines of the pull requests that the commit to tag holds and the previous
   tag did not, counted from where the previous tag's line left `main`; the Release template names the command that prints them and the check that
   drops the ones it does not hold), and publishes it. The notes name the
   previous version and the project format (`FORMAT_MAJOR`.`FORMAT_MINOR` in
   `crates/tc-journal/src/format.rs`), so a translator who has to go back knows which version
   to take and what it can open.

A tag run signs the Windows build inside the `windows-signing` environment (below), once a
release manager has approved that job on the run's page. Until signing is set up, the tag's
Windows build fails at signing and nothing is published; `publish` also refuses any Windows
installer named `-unsigned` (tC4 #456). So a release always carries a signed Windows installer.
To try signing without a tag, run the workflow by hand on the release branch or the default
branch with **sign** ticked.

## Refreshing the help

Help and guides shows translationcore.com's help in the app's language (#1036). The help is built
from translationCore-Suite-website at one commit, the pin, and copied into `crates/tc-ui/help`
(APP-DESIGN AD29). That repository holds the help pages as sources, so a refresh builds the site.
Refresh when a help change merges in translationCore-Suite-website, not once for each release:

1. Change the help in translationCore-Suite-website first. A page cannot be edited in this
   repository.
2. Run `crates/tc-ui/vendor-help.sh <commit>`. It needs the network, git, and Node at a version
   the site's `package.json` accepts. It fetches the site at that commit, runs `npm ci` and
   `npm run build` there (Astro, at the version the site's `package-lock.json` pins), and copies
   the built help: the English help, the help of each other language that an app language
   shows, and the site's own files that those pages load (a style sheet, a script, and the Noto
   fonts for Arabic and Hindi). It writes the commit and the git blob id of every copied file to
   `crates/tc-ui/help-pages.txt`.
3. Set the commit in `HELP_PIN` (`crates/tc-ui/tests/help_pages.rs`) and as the default `REV` in
   `vendor-help.sh`.
4. Run `cargo test -p tc-ui --test help_pages` and
   `cargo test -p tc-server --test help_links --test help_overlay`, then the help journey
   (`parity/app/journeys/help.test.mjs`). The tests say what else moved: the number of files, a
   translationcore.com address nobody checked, or words that a served page no longer holds.

An app language names its help language in `LOCALES` (`help`, `crates/tc-ui/src/i18n.rs`). A
language with no help on the site shows the English help. To add a help language with its app
language, add it to `LANGS` in `vendor-help.sh` and to that `Locale`, then refresh.

Native readers review the help translations in translationCore-Suite-website when readers can be
found. Its `docs/native-review.md` lists the languages that have had a review. A refresh does not
wait for a review, and a review that lands comes in with the next refresh (ruling
`docs/rulings/2026-11-30-help-native-review.md`).

## Signing (H4)

Yakob signs, as for tC4. Windows is signed with Azure Artifact Signing through GitHub's OIDC token,
exactly as tC4's `package-desktop.yml` (#456): no password or key is stored in this repository.
macOS stays unsigned and not notarized, as tC4 4.0 rc.2; the app is ad-hoc signed so Apple
silicon runs it, and the pkg's README says how to open it (System Settings, Privacy & Security,
Open Anyway). The ad-hoc seal must still be valid on the translator's Mac: `seal-macos.sh` signs
the staged bundle, writes the manifest inside it, re-signs the app over the manifest, and
verifies the result; nothing writes into the bundle after that (#969: every bundle shipped
before it had its manifest added after the seal, and failed verification). `package.sh` verifies
the seal and the manifest again before it packages, and the smoke test once more on the
installed app, so a release never carries an invalid seal. Check a bundle by hand:

```sh
codesign --verify --deep --strict "/Applications/translationCore 4.app"
```

What must be set up once in the GitHub repository, by someone with admin rights (owner action A4):

- An environment named **`windows-signing`**, with deployment rules (*Selected branches and
  tags*) that allow only the default branch, branches matching `release/*` and tags matching
  `v*`. Its **required reviewers** are the release managers. Each signed build waits until one of
  them approves it on the run's page, and a person may approve a build they started. So nothing
  is signed without a release manager's yes.
- A tag ruleset (Settings, Rules, Rulesets, *Tag*) for `v*` that only release managers may
  create, update or delete.
- A branch ruleset for `release/*` ("release branches"): a pull request with one approval; the
  checks `main` requires and `release-base`, reported by GitHub Actions, with the branch up to
  date, and not required when a branch is created (its first commit cannot carry
  `release-base`); no force push; no delete. Its bypass list holds only the repository admin
  role, for pull requests only, so an admin may merge a pull request without its checks or
  review but nobody pushes past the rules ("Release branches", "The checks").
- A second branch ruleset for `release/*` ("release branch creation") with one rule, restrict
  creation, and the release managers on its bypass list. It is a ruleset of its own because a
  bypass covers every rule of its ruleset.
- Five repository variables (Settings, Secrets and variables, Actions, **Variables**; they are not
  secret): `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`,
  `AZURE_TENANT_ID`, `AZURE_CLIENT_ID` — the same values tC4's repository uses.
- In Azure, on the app registration `AZURE_CLIENT_ID` names: a federated credential for GitHub
  Actions with organization and repository of **this** repository, entity type *Environment*,
  environment `windows-signing` (subject `repo:<owner>/<repo>:environment:windows-signing`).

A tag run, or a manual run with **sign** ticked on the default branch or a release branch, then
signs every `.exe`, `.dll` and `.node` file of the app, the installer and its uninstaller; files
Microsoft already signed keep their signature. Any other run builds unsigned and its file names
say `-unsigned`. Check a signature in PowerShell:

```powershell
Get-AuthenticodeSignature .\translationCore4-4.1.0-windows-x64.exe | Format-List Status,SignerCertificate,TimeStamperCertificate
```

## Secrets

- `TC_HELP_DESK_TOKEN` and `TC_HELP_DESK_EMAIL` (repository secrets, the same as tC4's): the
  help-desk key the shell uses to send feedback (docs/contracts/SHELL.md item 11; H15). A build
  without them still works but cannot send feedback.
- `TC_BTS_KEY_STAGING` and `TC_BTS_KEY` (repository secrets): BT Servant's partner keys for
  tC4, for its staging and production APIs (#1115, epic #651). `release.yml` passes the
  production key to the build of a final release tag only, and the staging key to every other
  build, previews included; `tc-bts` compiles the key in. A build without either still works,
  and its BT Servant tab says it is not available. To build with the staging key on your own
  computer, keep it in `~/.config/tc-bts.env` as `TC_BTS_KEY_STAGING=...` and run
  `set -a; . ~/.config/tc-bts.env; set +a` before `cargo build`. Never commit, print or paste
  a key.

## Testing the pipeline from a branch

A push that changes `.github/workflows/release.yml` or `scripts/release/` runs every build and
smoke test on that branch, unsigned, and publishes nothing. Once the workflow is on the default
branch, it can also be run by hand from the Actions tab on any branch.

## The nightly release run

Each night the nightly `ci` run starts `release` on `main` (job `nightly-release`, ruling
`docs/rulings/2026-10-24-test-process.md`): every job but `publish`, unsigned. A job that does
not pass becomes an issue through `scripts/nightly-issue.sh`, titled `Nightly release: <job>
fails on main`; while that issue is open, the next failure adds a comment to it. The issue for
`translations` lists the keys still pending. A cancelled run files nothing.

The night's installers of `main` are that run's artifacts `release-linux-x64`,
`release-windows-x64` and `release-macos-arm64`, kept 14 days: open the newest `release` run
on `main` started by `workflow_dispatch` in the Actions tab, or run
`gh run list -R unfoldingWord/translationCore4 -w release -b main -e workflow_dispatch -L 1`
and then `gh run download <run id> -R unfoldingWord/translationCore4 -n release-<platform>`.
So the installed check by a person can be done during the cycle, not only on a tag's draft.

## Release readiness (`ready.sh`)

`scripts/release/ready.sh v<version> [<sha>]` says whether a commit can be tagged (#1126). Run it
on your own computer, any day of the release's cycle. With no `<sha>` it checks the tip of
`release/<major>.<minor>`, or of `main` while that branch does not exist. It prints one row for
each check below, green or red, with its evidence, as Markdown to paste into the release issue,
and exits non-zero if any row is red. It reads every file at the commit through the GitHub API,
so the checkout it runs from does not matter.

It reads with your `gh` login and changes nothing on GitHub. Listing the repository's secrets
needs a collaborator's login; a workflow's `GITHUB_TOKEN` cannot list them, so the script does
not run in CI. A row it cannot read is red and says why.

| Row | Green when |
|---|---|
| Version | `[workspace.package] version` in `Cargo.toml` equals the tag less its `v`, and less any `-preview` or `-previewN` part when the commit's `release.yml` builds a preview from its minor's version (#1127). On `main` before the cut it is red: `main` keeps its version (`docs/rulings/2026-12-05-release-per-epic.md`, rule 1) |
| Translations | no `crates/tc-ui/assets/i18n-rebuild/<id>.pending.json` lists a key; the row names each listed key and its languages. Skipped for a `-preview` tag, as `release.yml` does |
| Help | `HELP_PIN` (`crates/tc-ui/tests/help_pages.rs`) is on translationCore-Suite-website's default branch, and no help source changed there after it: a path with `tc-help` under `src/` or `public/`, the language list `src/i18n/config.ts`, or a site file the help loads (`help-pages.txt` lists it under `site/`; the site keeps it under `public/`) |
| Required checks | each check `AGENTS.md` "How work lands" names has, on the commit, a newest completed run that passed. Skipped runs are left out, and a check with only skipped runs is red: on `main` the push run skips what the merge queue ran on the same commit |
| Release run | the newest `release` run on this exact commit passed: on `main`, the nightly run ("The nightly release run"); on a release branch, the run of the push that made the commit, or one started by hand ("Testing the pipeline from a branch") |
| Repository settings | the `windows-signing` environment allows exactly `main`, `release/*` and `v*`; an active `v*` tag ruleset and two active `release/*` branch rulesets exist; the five `AZURE_*` variables and the `TC_HELP_DESK_TOKEN`, `TC_HELP_DESK_EMAIL`, `TC_BTS_KEY_STAGING` and `TC_BTS_KEY` secrets exist (names only, never values; "Signing (H4)", "Secrets") |
| Critical issues | information, never red: the open issues labelled `Priority/Critical`, with their milestones. A person decides which are known limits |

## The checks on every release

| Check | Job | What it proves |
|---|---|---|
| `translations` | translations | no interface string ships untranslated (H10) |
| `release_has_no_test_hooks` | build | the shipped `tc4` has no test flag, route or text |
| `tc4_exe_imports_no_vcruntime` | build (Windows) | `tc4.exe` needs no Visual C++ runtime (tC4 #284) |
| Electronite sha256 | build | the shell is the pinned Electronite v44.9.3-graphite |
| `fetch-pinned.mjs`, then `bundle_store` ends `, 0 skipped,` | common | every archive `bundle/en/fetched.lock` pins (the OBS pictures) is downloaded, matches the lock's size and sha256, and is installed in the bundle |
| `notices.mjs` | build | the notices name every crate in `Cargo.lock` and every bundled resource |
| the Windows installer is signed | publish | no release carries an `-unsigned` Windows installer |
| `seal-macos.test.mjs`, `seal-macos.sh` | build (macOS) | the staged bundle passes `codesign --verify --deep --strict` with its manifest inside, and the manifest is the record of its files (#969) |
| `package.sh` | build | only a stage whose manifest matches its files, and on macOS whose seal is valid, is packaged; a failed build job skips `smoke` and `publish` |
| `macos-preinstall.test.mjs` | build (macOS) | the pkg's scripts find a translationCore 4 under another name or in another folder and leave the tC4 4.0 beta and other apps; Replace removes the other copies only after the install, Cancel stops it and removes nothing, and with nobody to ask nothing elsewhere is removed; the pkg records the whole version. The person's answer is a stub: the dialog itself is checked by hand (#1016) |
| `the_installed_app_and_receipt_show_the_app_s_version` | smoke (macOS) | Finder's version and the pkg receipt are the app's version, not Electronite's (#1016) |
| `installing_over_leaves_one_translationcore_4`, `installing_over_keeps_app_data_and_projects` | smoke (Windows, macOS) | the newest published release is installed and started, then this build is installed over it with no uninstall: one app is there, and every file the older build wrote in app data, and a file put in the projects folder, is still there; `installed_files_are_the_manifest_s` then holds for the app installed over the older one, so no file of the older build stays (#1016) |
| `installed_manifest_is_the_build_s` | smoke | the installed manifest is the build's |
| `installed_files_are_the_manifest_s` | smoke | every installed file has the size and sha256 the manifest records, and nothing else is there but Inno Setup's uninstaller |
| `installed_app_seal_is_valid` | smoke (macOS) | the installed bundle passes `codesign --verify --deep --strict` (#969) |
| `app_starts_and_starts_tc4` | smoke | the installed app starts with no arguments and brings up tc4 |
| `smoke.mjs` steps | smoke | address line, About's commit, resources offline, a project made, a verse saved and read back after a restart, one server per app-data folder |
| `uninstall_keeps_app_data`, `uninstall_keeps_the_projects_folder` | smoke | removing the app keeps the translator's work (tC4 #44) |
| `a_step_ends_within_its_limit` | smoke | each install (5 min), app start (2 min, #1201), `smoke.mjs` run (2 min) and the uninstall (3 min) ends in time; a stalled one prints the processes it waited for with their command lines and the last 50 lines of its logs, is stopped and fails the job with no retry, and the step's 28-minute limit, under the job's 33, lets the logs upload (#1046) |
| `smoke.mjs --reopen` steps | smoke | after an uninstall and a reinstall over the kept folders (the previous release's installer once there is one), the project and its verse are there; a project a newer version wrote opens read-only or is refused, and is never written (#46) |

## Rolling back a bad release

When a release breaks something, translators go back to the version before it, and the owner
stops anyone else from taking the bad one. Going back never costs a translator their work.

### The translator: go back to the previous version

The previous release stays on the [GitHub Releases page](https://github.com/unfoldingWord/translationCore4/releases)
as `translationCore4-<version>-<platform>` files. Only release managers can change or delete a
release tag (the `v*` tag ruleset above), so it stays there.

1. Close translationCore.
2. Remove the app. Windows: Settings, Apps, **translationCore 4**, Uninstall. macOS: move
   **translationCore 4** from Applications to the Trash. Linux: delete the `translationCore 4`
   folder.
3. Install the previous version as a new one: Windows, run its `.exe`; macOS, open its `.pkg`
   (its README says how to open an unsigned one); Linux, unzip its `.zip` where the old folder
   was.

Removing the app removes only the app. Projects (`translationCore4/projects`) and app data stay
(table above). The smoke test does these three steps on each system and opens the project again.

### The owner: stop a bad release

- **Before publishing** (the release is still a draft): delete the draft, fix the problem on
  `main`, pick the fix to the release branch ("Release branches" above), and tag a patch version
  there.
- **After publishing:** mark the release as a pre-release and start its notes with "Do not
  install this version", naming the version to use instead. Point the download page,
  https://translationcore.com/desktop/, back to the previous version's files. Publish a patch that
  fixes the problem as soon as it is ready.
- **Translators who installed it already** follow the steps above, or wait for the patch.
- **A bad preview** cannot be withdrawn this way: it is already a pre-release, and a preview
  build is offered newer pre-releases ("How the app updates itself" below). Delete the
  release, or publish a newer preview.

The app looks for a new version only when the translator asks (J31). It never offers a release
marked as a pre-release to a stable build, so marking a bad release a pre-release withdraws it
from the app as well as from the download page. Nothing tells a translator who does not ask: the
download page and the release notes are the only ways to reach every translator, so say there
what happened and what to do.

### What the previous version does with work the newer one saved

A project records its format in `ingredients/tc/format.json`: a `major`, a `minor` and
`minReaderMinor`, the oldest minor that can still save to it (`docs/STORAGE.md` §12). Every
version reads these three numbers the same way, whatever else a later version changes in the
file. What the older version does:

| The newer version saved | Open | Sync with a teammate | Receive a file |
|---|---|---|---|
| A newer major | Refused: "This project was saved by a newer translationCore (project format N). Update translationCore, then open the project again. Nothing was changed." | Stops: "A teammate uses a newer translationCore (project format N). Update translationCore, then sync again. Nothing changed." | Refused: "This file was saved by a newer translationCore (project format N). Update translationCore, then receive the file again. Nothing was changed." |
| A newer minor the older version cannot save to (`minReaderMinor` above its minor) | Read-only: "This project needs a newer version of translationCore to save changes. You can read and export it." | Stops, with the sync words above | Refused, with the receive words above |
| A newer minor it can save to | Opens and saves. Changes of a kind it does not know are kept and counted, never dropped | Syncs | Received |

Changes and pending saves a newer version wrote are carried unread and listed as "Made by a newer
translationCore", never as damaged. In every case nothing is lost: the older version writes
nothing it cannot read, and updating again opens the project as it was.

This holds from 4.1 on. Projects from the 4.0 preview (`4.1.0-preview` and earlier builds) were
for testing only, and going back across them promises nothing.

## How the app updates itself

The app never looks for a new version on its own (tC4 #259 asked for that; V2 rules it out). A
translator asks: the account menu's "Check for a new version of translationCore" on every
system, and on a Mac also the app menu's "Check for Updates…" (journey J31). The download page
stays the way to get the app the first time, and the way out when the app's update cannot help.

1. **Ask.** The internet question comes first when the switch is off; "Not now" sends nothing.
   The app then lists the releases of `unfoldingWord/translationCore4` on GitHub (the first 30,
   through `api.github.com`).
2. **Choose.** Only a tag that is `v` plus a strict SemVer version counts. Drafts are never
   offered. A release whose version has no pre-release part but that GitHub marks a pre-release
   is withdrawn ("Rolling back a bad release") and never offered. A stable build is offered only
   stable releases; a build whose own version has a pre-release part (`4.1.0-preview2`) is also
   offered newer pre-releases. The offer is the highest of these above the running version, by
   SemVer precedence, except that digits inside a text identifier compare as a number, so
   `-preview10` is newer than `-preview2` (`app_update_offer_follows_the_version_rule`). If that release has no
   installer for this computer, the app says so and names the download page; it never falls
   back to an older release.
3. **Pick the file** by the names under "What a release is", for this computer only:
   `translationCore4-<version>-windows-x64.exe` on Windows (never `-unsigned`),
   `translationCore4-<version>-macos-arm64.pkg` or `-macos-arm64-unsigned.pkg` on a Mac with
   Apple silicon, `translationCore4-<version>-linux-x64.zip` on Linux. The asset must be
   uploaded and carry GitHub's `digest` (`sha256:<hex>`); one without a digest is not
   downloaded at all.
4. **Download**, on "Download and install": a job with progress and Cancel. It lists the
   releases again, and refuses if the offer changed meanwhile. It streams the file into
   `<app-data>/updates/` (never a project folder), which each new download empties first, over
   HTTPS from `github.com`, following redirects only to GitHub's asset hosts
   (`tc_door43::github::ASSET_HOSTS`), at most 1 GiB. The file's size and SHA-256 must equal
   what GitHub lists for the asset; otherwise, or when the stream runs past the listed size, the
   file is removed and nothing is offered to install. A download cut short (a power cut) leaves
   its part file (`app-update-<n>-<n>.part`) there; tc4's next start removes it and keeps every
   finished installer, which the macOS Installer may still be reading. Without the shell (the
   app in a browser) nothing could install the file, so the offer and every retry name the
   download page instead and nothing is downloaded.
5. **Install**, only on a second press, after the download was checked:
   - **Windows:** "Close and install". The shell checks the file again (it must be the one tc4
     reports ready, directly in the updates folder, not a link, with this platform's name and the
     same size and SHA-256), then runs the close flow: everything is saved first, or the install
     is refused while anything is unsaved. It starts Inno Setup's own wizard and quits. The
     wizard replaces the installed app as above; it does not start the new version afterwards.
   - **macOS:** the same, but the shell opens the pkg in the system Installer, where the
     translator clicks through and gives an administrator's password if Installer asks.
   - **Linux:** "Save to Downloads". The shell checks the file the same way, copies the zip to
     Downloads under a name no file has, and shows it in the file manager. Nothing closes; the
     dialog says to quit, delete the old folder and unzip the new one.

The details are `docs/APP-DESIGN.md` §3.9 and §5.6 item 10, and `docs/contracts/SHELL.md`
items 5 and 12.

**What a release must carry for this to work:** it is published, not a draft; its tag is `v`
plus the version; its files have the names above (the pipeline's); and GitHub lists a
`sha256:` digest for each, which it computes at upload. A stable release is not marked a
pre-release unless it is withdrawn.

**A signed manifest is out of scope.** The app trusts HTTPS to GitHub and the SHA-256 digest
GitHub lists for each asset, so anyone who can publish a release on
`unfoldingWord/translationCore4` can publish an update. On every platform the listed digest is
the only check. The Windows Setup the pipeline publishes is Authenticode-signed, but the shell
starts the file tc4 downloaded itself directly: it carries no mark of the web and asks for no
administrator rights, so Windows does not check that signature on this path, and the app keeps
out an `-unsigned` file only by its name. The macOS pkg is unsigned today. A release manifest
signed with a key the release pipeline holds would close this gap; it needs a key the owner must
create, so it is left for later.

**What proves it.** The journey (`parity/app/journeys/app-update.test.mjs`) runs the Linux path
against a fake GitHub with a stub shell. The Windows and macOS install steps are proven by the
shell's unit tests (`shell/test/update.test.cjs`, `shell/test/lifecycle.test.cjs`) and, on real
computers, by the Release issue's check of the update from the previous release on each
platform. On a Mac the app assumes that Installer opens a pkg tc4 wrote itself without
Gatekeeper's quarantine question. If Installer cannot be started, the translator is told, sent to
the download page, and tc4 keeps running. Once Installer has started, tc4 has closed cleanly and
quit, so if Installer then refuses the pkg, only Installer's own message shows: nothing is lost,
and the translator opens tc4 again and installs from the release page by hand.
