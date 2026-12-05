#!/usr/bin/env bash
# A failed nightly job becomes a GitHub issue (rulings/2026-10-24-test-process.md):
#
#   scripts/nightly-issue.sh <job> <log> [--dry-run]
#
# A long-run job (nightly-windows, store-model-nightly, ...) opens a new issue each night, since
# each failure names its own seed. A job of the nightly release run is named `release:<job>`
# (`release:translations`, `release:build linux-x64`); it has one issue while that issue is open,
# and a later failure adds a comment to it (#1102). NIGHTLY_CHECK names the release check (the
# step) that failed. --dry-run prints the issue or the comment instead; it still reads which
# issues are open.
set -euo pipefail
job="${1:?usage: nightly-issue.sh <job> <log> [--dry-run]}"
log="${2:?usage: nightly-issue.sh <job> <log> [--dry-run]}"
dry="${3:-}"
date="$(date -u +%Y-%m-%d)"
run="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY:-local}/actions/runs/${GITHUB_RUN_ID:-none}"
repo=()
[[ -n "${GITHUB_REPOSITORY:-}" ]] && repo=(-R "$GITHUB_REPOSITORY")

if [[ "$job" != release:* ]]; then
  title="Nightly $job failed on $date"
  evidence="$(grep -E -i 'seed|panicked|FAILED|minimal failing|INV-' "$log" | head -12 || true)"
  body="A nightly long run found a history the push gates did not; it may be a way to lose work.

- The run: $run
- Lines of its log that name a seed or a failure:

\`\`\`
$evidence
\`\`\`

Done when the failure is reproduced from its seed and fixed, or handed to the issue that owns the code."
  if [[ "$dry" == --dry-run ]]; then printf '%s\n\n%s\n' "$title" "$body"; exit 0; fi
  gh issue create ${repo[@]+"${repo[@]}"} --title "$title" --body "$body"
  echo "INV-NIGHTLY-FAILURE-IS-AN-ISSUE: $title"
  exit 0
fi

name="${job#release:}"
ref="${GITHUB_REF_NAME:-main}"
title="Nightly release: $name fails on $ref"
# A job's log from the API starts each line with its time.
evidence="$(sed -E 's/^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z //' "$log" \
  | grep -E '##\[error\]|panicked at|\.\.\. FAILED|test result: FAILED|^error(\[E[0-9]+\])?:|INV-|^not ok ' | head -12 || true)"
[[ -n "$evidence" ]] || evidence="(no line of the log names the failure; a job that got no runner has no log)"
pending=""
if [[ "$name" == translations ]]; then
  dir="$(cd "$(dirname "$0")/.." && pwd)/crates/tc-ui/assets/i18n-rebuild"
  pending="$(node -e '
    const fs = require("fs"), path = require("path");
    for (const f of fs.readdirSync(process.argv[1]).filter((f) => f.endsWith(".pending.json")).sort()) {
      const keys = JSON.parse(fs.readFileSync(path.join(process.argv[1], f), "utf8"));
      if (keys.length) console.log(`- \`${f.replace(".pending.json", "")}\`: ${keys.map((k) => "`" + k + "`").join(", ")}`);
    }' "$dir")"
  [[ -n "$pending" ]] && pending="
Pending keys in \`crates/tc-ui/assets/i18n-rebuild/*.pending.json\` at this commit (the owner translates them, ruling H10):

$pending
"
fi
details="- The run: $run
- The job: \`$name\`
- The release check that failed: ${NIGHTLY_CHECK:-(the job failed before a step did; see the run)}
- Lines of its log that name the failure:

\`\`\`
$evidence
\`\`\`
$pending"
open="$(TITLE="$title" gh issue list ${repo[@]+"${repo[@]}"} --state open --search "\"$title\" in:title" --json number,title --jq 'map(select(.title == env.TITLE))[0].number // empty')"
if [[ -n "$open" ]]; then
  body="Failed again on $date.

$details"
  if [[ "$dry" == --dry-run ]]; then printf 'A comment on #%s\n\n%s\n' "$open" "$body"; exit 0; fi
  gh issue comment ${repo[@]+"${repo[@]}"} "$open" --body "$body"
  echo "INV-NIGHTLY-FAILURE-IS-AN-ISSUE: a comment on #$open"
  exit 0
fi
body="The nightly \`release\` run of \`$ref\` failed on $date: \`$ref\` does not pass this release check, so a tag cut from it now would fail too (docs/RELEASE.md \"Release branches\").

$details
While this issue is open, the next failure of this job adds a comment here. Done when the job passes on \`$ref\` again."
if [[ "$dry" == --dry-run ]]; then printf '%s\n\n%s\n' "$title" "$body"; exit 0; fi
gh issue create ${repo[@]+"${repo[@]}"} --title "$title" --body "$body"
echo "INV-NIGHTLY-FAILURE-IS-AN-ISSUE: $title"
