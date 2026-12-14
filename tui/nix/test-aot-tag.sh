#!/usr/bin/env bash
# Run with bash nix/test-aot-tag.sh. No build or GitHub credentials needed.
set -euo pipefail

cd "$(dirname "$0")/.."
PI_TUI_SRC="$(mktemp -d)"
export PI_TUI_SRC
trap 'rm -rf "$PI_TUI_SRC"' EXIT
mkdir "$PI_TUI_SRC/nix"
pin="$PI_TUI_SRC/nix/aot-revisions.json"

echo '{}' > "$pin"
[ "$(nix/aot-release.sh --tag-for 1.10.0)" = pi-v1.10.0 ]
echo '{"1.10.0": 0}' > "$pin"
[ "$(nix/aot-release.sh --tag-for 1.10.0)" = pi-v1.10.0 ]
echo '{"1.10.0": 1}' > "$pin"
[ "$(nix/aot-release.sh --tag-for 1.10.0)" = pi-v1.10.0-r1 ]
[ "$(nix/aot-release.sh --tag-for 1.11.0)" = pi-v1.11.0 ]
echo '{"1.10.0": 2}' > "$pin"
[ "$(nix/aot-release.sh --tag-for 1.10.0)" = pi-v1.10.0-r2 ]
for invalid in -1 1.5 null false '"1"'; do
	printf '{"1.10.0": %s}\n' "$invalid" > "$pin"
	if nix/aot-release.sh --tag-for 1.10.0 2>/dev/null; then
		echo "accepted invalid revision $invalid" >&2
		exit 1
	fi
done
