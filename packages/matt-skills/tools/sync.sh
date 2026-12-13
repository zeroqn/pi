#!/usr/bin/env bash
# Sync `skills/` from the upstream checkout and re-stamp upstream.json.
#
#   bash tools/sync.sh                               # sync from ../../../matt
#   bash tools/sync.sh --dry-run                     # say what a sync would change
#   bash tools/sync.sh --upstream /path/to/checkout  # an explicit checkout
#
# The checkout is a clone of https://github.com/mattpocock/skills at the released tag. It refuses
# when `skills/` no longer matches the stamp: that is a hand edit, and replacing it silently would
# lose the edit.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
exec bun "$HERE/sync.ts" "$@"
