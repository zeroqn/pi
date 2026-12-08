#!/usr/bin/env bash
# Makes the archive nix/bun-pin.nix names downloadable for as long as a build needs it.
#
# Usage: bun-pin-durable.sh [--platform SYSTEM] [--repo OWNER/REPO] [--tag TAG]
#
# The hash in the pin is the decision — a dev takes it with `bun-pin-update.sh`, and a workflow never changes
# it. The URL is staging, and this is the one step that settles it:
#
#   * the pin already names an asset of this repository's releases -> nothing to do;
#   * otherwise the archive is downloaded from the pin's URL, its hash must equal the pin's (upstream's
#     `canary` assets are replaced without notice, so a bump made minutes ago can already be stale — that is
#     a clear failure, not a silent build from other bytes), and then it is uploaded under a name derived
#     from its own bytes and the pin's `url` is rewritten to that asset.
#
# The rewrite is a working-tree edit: CI never commits, and the run's `records` artefact carries the pin the
# dev commits (which is what makes the *next* build's URL durable without this step).
#
# Environment: BUN_PIN_REPO (default zeroqn/pi), BUN_PIN_TAG (default bun-pin), GH.
set -euo pipefail

ROOT="${PI_TUI_SRC:-$PWD}"
PIN="$ROOT/nix/bun-pin.nix"
PLATFORM=""
REPO="${BUN_PIN_REPO:-zeroqn/pi}"
TAG="${BUN_PIN_TAG:-bun-pin}"

while [ $# -gt 0 ]; do
	case "$1" in
	--platform) PLATFORM="$2"; shift ;;
	--repo) REPO="$2"; shift ;;
	--tag) TAG="$2"; shift ;;
	-h | --help) sed -n '2,18p' "$0"; exit 0 ;;
	*) echo "bun-pin-durable: unknown option $1" >&2; exit 2 ;;
	esac
	shift
done

die() { echo "bun-pin-durable: $*" >&2; exit 1; }
[ -f "$PIN" ] || die "no $PIN (run from extensions/tui, or set PI_TUI_SRC)"
if [ -z "$PLATFORM" ]; then
	case "$(uname -s)-$(uname -m)" in
	Linux-x86_64) PLATFORM=x86_64-linux ;;
	Linux-aarch64 | Linux-arm64) PLATFORM=aarch64-linux ;;
	Darwin-arm64 | Darwin-aarch64) PLATFORM=aarch64-darwin ;;
	*) die "no pinned archive for $(uname -s) $(uname -m)" ;;
	esac
fi

row="$(python3 - "$PIN" "$PLATFORM" <<'PY'
import re, sys
text = open(sys.argv[1]).read()
block = re.search(
    r"    %s = \{\n"
    r'      asset = "(.+)";\n'
    r'      url = "(.*)";\n'
    r'      hash = "(.+)";\n' % re.escape(sys.argv[2]),
    text,
)
if not block:
    raise SystemExit("bun-pin-durable: no archive for %s in %s" % (sys.argv[2], sys.argv[1]))
print("\t".join(block.groups()))
PY
)"
asset="$(printf '%s' "$row" | cut -f1)"
url="$(printf '%s' "$row" | cut -f2)"
hash="$(printf '%s' "$row" | cut -f3)"
[ -n "$hash" ] || die "no hash for $PLATFORM in $PIN"

durable="https://github.com/$REPO/releases/download/"
case "$url" in
"$durable"*)
	echo "==> $PLATFORM is already downloadable: $url"
	exit 0
	;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
body="$tmp/$asset"
echo "==> downloading $url"
curl -fsSL -o "$body" "$url" || die "cannot download $url"
actual="$(nix hash file --sri "$body")"
if [ "$actual" != "$hash" ]; then
	die "$PLATFORM: the pin names $hash and $url serves $actual — upstream replaced the archive since the bump; run nix/bun-pin-update.sh and push again"
fi

command -v gh >/dev/null 2>&1 || die "needs gh (gh release upload)"
hex="$(nix hash file --type sha256 --base16 "$body")"
stamp="$(date -u +%Y%m%d)"
name="bun-aot-$stamp-$PLATFORM-${hex:0:8}-$asset"
gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1 ||
	gh release create "$TAG" --repo "$REPO" --title "Bun pins" \
		--notes "The Bun archives that nix/bun-pin.nix names. Each asset is named after its own bytes, so an upload never replaces one an older pin points at. Written by bun-pin-durable.sh."
# The file is copied to its asset name first: `gh release upload FILE#NAME` was measured on 2026-12-08 to
# upload the raw basename instead, which left the pin's rewritten URL naming an asset that did not exist.
cp "$body" "$tmp/$name"
gh release upload "$TAG" "$tmp/$name" --repo "$REPO" --clobber
staged="https://github.com/$REPO/releases/download/$TAG/$name"
echo "==> $PLATFORM staged as $staged"

# The working tree only: CI commits nothing, and the run carries this file in `records` for the dev.
python3 - "$PIN" "$PLATFORM" "$staged" <<'PY'
import re, sys
path, platform, staged = sys.argv[1:]
text = open(path).read()
block = re.compile(
    r'    %s = \{\n'
    r'      asset = "(.+)";\n'
    r'      url = ".*";\n' % re.escape(platform)
)
if not block.search(text):
    raise SystemExit("bun-pin-durable: cannot rewrite %s in %s" % (platform, path))
open(path, "w").write(block.sub(lambda m: '    %s = {\n      asset = "%s";\n      url = "%s";\n' % (platform, m.group(1), staged), text, count=1))
print("==> %s now names %s (uncommitted)" % (path, staged), file=sys.stderr)
PY
