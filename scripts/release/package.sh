#!/usr/bin/env bash
# Makes the installer for one platform from the staged folder (card G3), beside a copy of its
# BUILD-MANIFEST.json named for the platform.
#
#   scripts/release/package.sh <platform> <stage dir> <dist dir>
#
# Windows: an Inno Setup installer, signed when SIGN=yes (sign-windows.ps1 as Inno's tc4sign).
# macOS: an unsigned pkg. Linux: a zip of the folder.
set -euo pipefail
platform=$1 stage=$2 dist=$3
repo=$(cd "$(dirname "$0")/../.." && pwd)
# A tag run names the build by its tag less the `v` (TC4_BUILD_TAG, release.yml), so a preview of
# 4.2.0 is 4.2.0-preview2 (#1127); any other run by Cargo.toml's version.
tag=${TC4_BUILD_TAG:-} version=${tag#v}
[ -n "$version" ] || version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$repo/Cargo.toml")
mkdir -p "$dist"
# Absolute, since ISCC reads a relative path against the .iss file's folder.
stage=$(cd "$stage" && pwd) dist=$(cd "$dist" && pwd)
np() { if command -v cygpath > /dev/null; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
# Only a verified stage is packaged (#969): the manifest is the record of the files as they are
# now, after any signing, and on macOS the bundle's seal is still valid.
case "$platform" in
  macos-arm64) root="$stage/translationCore 4.app" manifest="$stage/translationCore 4.app/Contents/Resources/BUILD-MANIFEST.json" ;;
  *) root="$stage/translationCore 4" manifest="$stage/translationCore 4/BUILD-MANIFEST.json" ;;
esac
node "$(np "$repo/scripts/release/manifest.mjs")" --check "$(np "$manifest")" --root "$(np "$root")"
[ "$platform" != macos-arm64 ] || codesign --verify --deep --strict "$root"
case "$platform" in
  linux-x64)
    cp "$stage/translationCore 4/BUILD-MANIFEST.json" "$dist/BUILD-MANIFEST-$platform.json"
    # -y keeps Electronite's symbolic links; unzip keeps the modes (tC4 docs/PACKAGING.md).
    (cd "$stage" && zip -qry "$dist/translationCore4-$version-linux-x64.zip" "translationCore 4")
    ;;
  windows-x64)
    cp "$stage/translationCore 4/BUILD-MANIFEST.json" "$dist/BUILD-MANIFEST-$platform.json"
    iscc="${TC4_ISCC:-/c/Program Files (x86)/Inno Setup 6/ISCC.exe}"
    [ -f "$iscc" ] || { echo "package.sh: Inno Setup 6 not found at $iscc" >&2; exit 1; }
    sign=()
    if [ "${SIGN:-}" = yes ]; then
      sign=(/DSign "/Stc4sign=powershell.exe -NoProfile -ExecutionPolicy Bypass -File \$q$(cygpath -w "$repo/scripts/release/sign-windows.ps1")\$q -ToolDir \$q$(cygpath -w "$RUNNER_TEMP/sign")\$q -Sign \$f")
    fi
    MSYS2_ARG_CONV_EXCL='*' "$iscc" "${sign[@]}" "/DPayload=$(cygpath -w "$stage/translationCore 4")" \
      "/DOutput=$(cygpath -w "$dist")" "/DVersion=$version" "$(cygpath -w "$repo/scripts/release/tc4.iss")"
    ;;
  macos-arm64)
    cp "$stage/translationCore 4.app/Contents/Resources/BUILD-MANIFEST.json" "$dist/BUILD-MANIFEST-$platform.json"
    "$repo/scripts/release/macos-pkg.sh" "$stage/translationCore 4.app" "$version" \
      "$dist/translationCore4-$version-macos-arm64-unsigned.pkg"
    ;;
  *) echo "package.sh: no platform $platform" >&2; exit 2 ;;
esac
ls -l "$dist"
