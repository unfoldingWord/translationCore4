#!/bin/sh
# Says whether a commit can be tagged as a release: docs/RELEASE.md "Release readiness
# (`ready.sh`)". Reads GitHub with the `gh` login; changes nothing there.
#
#   scripts/release/ready.sh v<version> [<sha>]
exec node "$(dirname "$0")/ready.mjs" "$@"
