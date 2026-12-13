#!/usr/bin/env bash
# Sync `skills/` from the upstream checkout and re-stamp upstream.json.
#
#   bash tools/sync.sh                  # sync from ../../../pstack/plugins/pstack
#   bash tools/sync.sh --dry-run        # say what a sync would change
#   PSTACK_UPSTREAM=/path bash tools/sync.sh
#
# It refuses when `skills/` no longer matches the stamp: that is a hand edit, and replacing it
# silently would lose the edit. Every file of ours lives outside `skills/`, so the copy has no delta
# to re-apply — see `.scratch/pstack/issues/12-how-a-pstack-bump-lands.md`.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
exec bun "$HERE/sync.ts" "$@"
