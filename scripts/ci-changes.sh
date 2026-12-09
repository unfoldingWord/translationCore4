#!/usr/bin/env bash
# Prose skips code checks; help also skips checks that cannot read vendored help (#1097).
# A version bump's pull request (only the workspace version in Cargo.toml and Cargo.lock,
# optionally with prose) runs only the lints, whose `--locked` builds catch a lock that does not
# match. Its push run after the merge runs everything: ready.sh needs each required check passed,
# not skipped, on the release commit.
# Unknown changes (no base, failed compare, dispatch, empty list) run all checks.
# --classify keeps the legacy code boolean; --classify-help prints the help boolean;
# --classify-version reads the Cargo.toml and Cargo.lock patches and prints the version boolean.
set -uo pipefail

classify() {
  local path kind=prose any=false help=false cargo=false toml=false
  while IFS= read -r path || [[ -n "$path" ]]; do
    [[ -z "$path" ]] && continue
    any=true
    case "$path" in
      crates/tc-ui/help/*|crates/tc-ui/help-pages.txt|crates/tc-ui/vendor-help.sh|crates/tc-ui/tests/help_pages.rs) help=true ;;
      Cargo.toml) cargo=true toml=true ;;
      Cargo.lock) cargo=true ;;
      docs/contracts/*) echo code; return ;;
      docs/*) ;;
      */*) echo code; return ;;
      *.md) ;;
      *) echo code; return ;;
    esac
  done
  [[ $any == true ]] || { echo code; return; }
  [[ $help == true && $cargo == true ]] && { echo code; return; }
  [[ $help == true ]] && kind=help
  # A lock change alone is never a version bump: the version is set in Cargo.toml.
  [[ $cargo == true ]] && { [[ $toml == true ]] && kind=cargo || kind=code; }
  echo "$kind"
}

# The changed lines of the Cargo.toml and Cargo.lock patches are only `version = "OLD"` lines
# replaced by `version = "NEW"`, one OLD and one NEW. A dependency's version change also changes
# its checksum or source line, so it fails this.
version_only() {
  awk '
    /^[-+]/ {
      if ($0 ~ /^-version = "[^"]+"$/) { old[$0] = 1; minus++ }
      else if ($0 ~ /^\+version = "[^"]+"$/) { new[$0] = 1; plus++ }
      else bad = 1
    }
    END {
      for (k in old) nold++
      for (k in new) nnew++
      exit !(!bad && minus > 0 && minus == plus && nold == 1 && nnew == 1)
    }'
}

case "${1:-}" in
  --classify) [[ $(classify) == prose ]] && echo false || echo true; exit 0 ;;
  --classify-help) [[ $(classify) == help ]] && echo true || echo false; exit 0 ;;
  --classify-version) version_only && echo true || echo false; exit 0 ;;
esac

kind=code
if [[ -n "${BASE:-}" && -n "${HEAD:-}" && ! "$BASE" =~ ^0+$ ]]; then
  # The compare lists at most 3000 files across its pages; a change that large is code anyway.
  if files=$(gh api --paginate "repos/$GITHUB_REPOSITORY/compare/$BASE...$HEAD" --jq '.files[].filename'); then
    kind=$(classify <<< "$files")
  fi
  if [[ $kind == cargo ]]; then
    kind=code
    if [[ ${GITHUB_EVENT_NAME:-} == pull_request ]] && patches=$(gh api --paginate "repos/$GITHUB_REPOSITORY/compare/$BASE...$HEAD" \
        --jq '.files[] | select(.filename == "Cargo.toml" or .filename == "Cargo.lock") | .patch // "+no patch"'); then
      version_only <<< "$patches" && kind=version
    fi
  fi
fi

code=true help=false version=false
[[ $kind == prose ]] && code=false
[[ $kind == help ]] && help=true
[[ $kind == version ]] && version=true
printf 'code=%s\nhelp=%s\nversion=%s\n' "$code" "$help" "$version"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  printf 'code=%s\nhelp=%s\nversion=%s\n' "$code" "$help" "$version" >> "$GITHUB_OUTPUT"
fi
