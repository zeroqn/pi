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

# The pin names something that can move (upstream's canary, or a store copy). Under this repository's rule the
# pin always names a durable copy, so what it names is replaced by the newest release that carries this
# platform's `bun-aot-*.zip`. A new canary is adopted by a human (`bun-pin-update.sh --publish`), never by a
# workflow: the bytes upstream serves change several times a day, and a build must not depend on which minute
# it runs in.
command -v gh >/dev/null 2>&1 || die "needs gh (gh api) to find the released copy"
adopt="$(gh api "repos/$REPO/releases" --paginate --jq '
	[.[] | select(.draft == false)][]
	| .assets[]
	| select(.name | startswith("bun-aot-"))
	| select(.name | contains("'"$PLATFORM"'"))
	| .browser_download_url' | head -1)"

if [ -z "$adopt" ]; then
	# The first release ever: there is no copy of ours to adopt, so this once the pin's own URL must serve the
	# bytes it names, and a moved canary is a clear failure rather than a build from other bytes.
	tmp="$(mktemp -d)"
	trap 'rm -rf "$tmp"' EXIT
	body="$tmp/$asset"
	echo "==> no released copy to adopt; downloading the pin's own URL $url"
	curl -fsSL -o "$body" "$url" || die "cannot download $url"
	actual="$(nix hash file --sri "$body")"
	[ "$actual" = "$hash" ] ||
		die "$PLATFORM: the pin names $hash and $url serves $actual — upstream replaced the archive since the bump; run nix/bun-pin-update.sh --publish and push again"
	echo "==> $PLATFORM is the first copy; leaving the pin as it is"
	exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
body="$tmp/$asset"
echo "==> adopting the released copy $adopt"
curl -fsSL -o "$body" "$adopt" || die "cannot download $adopt"
hash="$(nix hash file --sri "$body")"
# `bun-aot-<version>-<platform>-<hex>-<asset>` or `bun-aot-<version>-<platform>-<asset>`: the version is the
# second field of the asset's own name.
version="$(basename "$adopt" | sed -nE 's/^bun-aot-(canary-[0-9]+)-.*/\1/p')"

python3 - "$PIN" "$PLATFORM" "$adopt" "$hash" "$version" <<'PY'
import re, sys
path, platform, url, digest, version = sys.argv[1:]
text = open(path).read()
head = re.compile(r'^\(  version = "\)(.*)(";)$', re.M)
block = re.compile(
    r'    %s = \{\n'
    r'      asset = "(.+)";\n'
    r'      url = ".*";\n'
    r'      hash = ".*";\n' % re.escape(platform)
)
if not block.search(text):
    raise SystemExit("bun-pin-durable: cannot rewrite %s in %s" % (platform, path))
if version:
    text = head.sub(lambda m: m.group(1) + version + m.group(3), text, count=1)
text = block.sub(
    lambda m: '    %s = {\n      asset = "%s";\n      url = "%s";\n      hash = "%s";\n'
    % (platform, m.group(1), url, digest),
    text,
    count=1,
)
open(path, "w").write(text)
print("==> %s now names %s (%s, uncommitted)" % (path, url, version or "the pin's version"), file=sys.stderr)
PY
