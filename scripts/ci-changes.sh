#!/usr/bin/env bash
# Prose skips code checks; help also skips checks that cannot read vendored help (#1097).
# Unknown changes (no base, failed compare, dispatch, empty list) run all checks.
# --classify keeps the legacy code boolean; --classify-help prints the help boolean.
set -uo pipefail

classify() {
  local path kind=prose any=false
  while IFS= read -r path || [[ -n "$path" ]]; do
    [[ -z "$path" ]] && continue
    any=true
    case "$path" in
      crates/tc-ui/help/*|crates/tc-ui/help-pages.txt|crates/tc-ui/vendor-help.sh|crates/tc-ui/tests/help_pages.rs) kind=help ;;
      docs/contracts/*) echo code; return ;;
      docs/*) ;;
      */*) echo code; return ;;
      *.md) ;;
      *) echo code; return ;;
    esac
  done
  if [[ $any == true ]]; then echo "$kind"; else echo code; fi
}

case "${1:-}" in
  --classify) [[ $(classify) == prose ]] && echo false || echo true; exit 0 ;;
  --classify-help) [[ $(classify) == help ]] && echo true || echo false; exit 0 ;;
esac

kind=code
if [[ -n "${BASE:-}" && -n "${HEAD:-}" && ! "$BASE" =~ ^0+$ ]]; then
  # The compare lists at most 3000 files across its pages; a change that large is code anyway.
  if files=$(gh api --paginate "repos/$GITHUB_REPOSITORY/compare/$BASE...$HEAD" --jq '.files[].filename'); then
    kind=$(classify <<< "$files")
  fi
fi

code=true help=false
[[ $kind == prose ]] && code=false
[[ $kind == help ]] && help=true
printf 'code=%s\nhelp=%s\n' "$code" "$help"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  printf 'code=%s\nhelp=%s\n' "$code" "$help" >> "$GITHUB_OUTPUT"
fi
