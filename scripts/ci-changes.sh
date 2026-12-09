#!/usr/bin/env bash
# Prose skips code checks; help also skips checks that cannot read vendored help (#1097).
# A version bump's pull request (Cargo.toml's [workspace.package] version and the matching
# Cargo.lock lines, nothing else) runs only the lints and `unit`; the lints' `--locked` builds catch
# a lock that does not match. Its push run after the merge runs everything: ready.sh needs each
# required check passed, not skipped, on the release commit.
# Unknown changes (no base, failed compare, dispatch, empty list) run all checks.
# --classify keeps the legacy code boolean; --classify-help prints the help boolean;
# --classify-version prints the version boolean for the patches in TOML_PATCH and LOCK_PATCH.
set -uo pipefail

classify() {
  local path kind=prose any=false help=false cargo=false toml=false lock=false prose=false
  while IFS= read -r path || [[ -n "$path" ]]; do
    [[ -z "$path" ]] && continue
    any=true
    case "$path" in
      crates/tc-ui/help/*|crates/tc-ui/help-pages.txt|crates/tc-ui/vendor-help.sh|crates/tc-ui/tests/help_pages.rs) help=true ;;
      Cargo.toml) cargo=true toml=true ;;
      Cargo.lock) cargo=true lock=true ;;
      docs/contracts/*) echo code; return ;;
      docs/*) prose=true ;;
      */*) echo code; return ;;
      *.md) prose=true ;;
      *) echo code; return ;;
    esac
  done
  [[ $any == true ]] || { echo code; return; }
  # A version bump carries nothing else, so the prose checks a skipped job would hold still run.
  [[ $cargo == true && ( $help == true || $prose == true ) ]] && { echo code; return; }
  [[ $help == true ]] && kind=help
  # A version bump changes both files: the version is set in Cargo.toml and every workspace
  # crate's entry in Cargo.lock moves with it.
  [[ $cargo == true ]] && { [[ $toml == true && $lock == true ]] && kind=cargo || kind=code; }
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

# The Cargo.toml patch changes one version line, the one right under [workspace.package]: a
# dependency written as a table has `version =` lines of its own.
workspace_version() {
  awk '
    /^-/ { minus++; if (prev != " [workspace.package]") bad = 1 }
    { prev = $0 }
    END { exit !(!bad && minus == 1) }'
}

# version_bump <Cargo.toml patch> <Cargo.lock patch>
# The lock patch alone must move the version too: a file absent from the compare gives no patch.
version_bump() {
  workspace_version <<< "$1" && version_only <<< "$2" && version_only <<< "$1"$'\n'"$2"
}

case "${1:-}" in
  --classify) [[ $(classify) == prose ]] && echo false || echo true; exit 0 ;;
  --classify-help) [[ $(classify) == help ]] && echo true || echo false; exit 0 ;;
  --classify-version) version_bump "${TOML_PATCH:-}" "${LOCK_PATCH:-}" && echo true || echo false; exit 0 ;;
esac

kind=code
if [[ -n "${BASE:-}" && -n "${HEAD:-}" && ! "$BASE" =~ ^0+$ ]]; then
  # The compare lists at most 3000 files across its pages; a change that large is code anyway.
  if files=$(gh api --paginate "repos/$GITHUB_REPOSITORY/compare/$BASE...$HEAD" --jq '.files[].filename'); then
    kind=$(classify <<< "$files")
  fi
  if [[ $kind == cargo ]]; then
    kind=code
    patch() { # the file's patch; a file GitHub gives no patch for fails version_only
      gh api --paginate "repos/$GITHUB_REPOSITORY/compare/$BASE...$HEAD" \
        --jq ".files[] | select(.filename == \"$1\") | .patch // \"+no patch\""
    }
    if [[ ${GITHUB_EVENT_NAME:-} == pull_request ]] && toml=$(patch Cargo.toml) && lock=$(patch Cargo.lock); then
      version_bump "$toml" "$lock" && kind=version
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
