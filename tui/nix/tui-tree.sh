#!/usr/bin/env bash
# The working tree this dev shell belongs to: the `tui/` directory that holds this flake.
#
# `nix develop` keeps the caller's `$PWD`, and a nix evaluation cannot name the checkout (a flake's `self` is
# its store copy), so this is the one place the path is resolved — at shell entry, once, and printed as an
# absolute path. Every export and every command that needs the tree reads `PI_TUI_TREE` afterwards; nothing
# else consults `$PWD` again, so `rpi-dev` and `pi-dev` work from any directory in the shell.
#
# Candidates, first match wins. Each must be *this* tree, recognised by `extensions/tui/flake.nix`'s own
# contents (`flake.nix`, `Justfile`, `crates/pi-client`):
#
#   1. $PI_TUI_TREE            an override, or a nested shell inheriting one
#   2. $PWD                     the shell entered in `tui/`
#   3. $PWD up to six parents   `<parent>/tui` and `<parent>/extensions/tui`: the shell entered at the
#                              repository root, at `extensions/`, or inside any crate of the tree
#
# Usage: tui-tree            print the directory, exit 0
#        tui-tree --verbose  name each candidate and why it lost
set -uo pipefail

is_tree() { [ -n "${1:-}" ] && [ -f "$1/flake.nix" ] && [ -f "$1/Justfile" ] && [ -d "$1/crates/pi-client" ]; }

verbose=0
if [ "${1:-}" = "--verbose" ]; then
	verbose=1
fi

say() { if [ "$verbose" = 1 ]; then echo "tui-tree: $*" >&2; fi; }

try() { # try LABEL DIR
	local label="$1" dir="${2:-}"
	if is_tree "$dir"; then
		say "$label -> $dir"
		(cd "$dir" && pwd)
		exit 0
	fi
	say "$label -> ${dir:-<empty>} (not this tree)"
}

try "PI_TUI_TREE" "${PI_TUI_TREE:-}"

here="$(cd "$PWD" 2>/dev/null && pwd || true)"
try "PWD" "$here"

up="$here"
step=0
while [ -n "$up" ] && [ "$up" != "/" ] && [ "$step" -lt 6 ]; do
	try "PWD up $step /extensions/tui" "$up/extensions/tui"
	try "PWD up $step /tui" "$up/tui"
	up="$(dirname "$up")"
	step=$((step + 1))
done

echo "tui-tree: no tui tree here; looked at PI_TUI_TREE, $here and its six parents for tui/ and extensions/tui. Set PI_TUI_TREE to the checkout holding this flake." >&2
exit 1
