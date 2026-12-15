#!/usr/bin/env bash
# Makes the archive nix/bun-pin.nix names downloadable for as long as a build needs it.
#
# Usage: bun-pin-durable.sh [--mode upstream|auto|release|adopt] [--no-upload] [--platform SYSTEM]
#        bun-pin-durable.sh [--repo OWNER/REPO] [--tag TAG]
#
# The pin's hash is the decision; the URL is staging. This step settles where the bytes live:
#
#   upstream  (default, and what a push to `release/aot` runs) download the pin's own URL, require its hash to
#             equal the pin's, upload it to the `bun-pin` release, and rewrite the pin to that asset. If upstream
#             is unreachable or no longer serves the pin's bytes, reuse a released asset whose sha256 equals
#             the pin; fail when neither exists.
#   auto      use an asset of this repository's releases whose bytes match the pin's hash first. If there is
#             none, fall through to the upstream path above.
#   release   use such a released asset only. No upload; fail when the pin's hash is not on the release page.
#   adopt     the previous behaviour: take the newest released `bun-aot-*.zip` for this platform, whatever
#             its hash; with none, verify the pin's URL and leave the pin as it is. Legacy: it can build
#             bytes the pin does not name.
#
# `--no-upload` (a report run) never publishes: it verifies the pin's own URL and leaves the pin as it is
# when no released copy matches, so the build uses the upstream URL for that run. A push to `release/aot`
# allows the upload unless the tag already carries assets; a `workflow_dispatch` only when `publish` is
# checked.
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
MODE=upstream
UPLOAD=1

while [ $# -gt 0 ]; do
	case "$1" in
	--mode) MODE="$2"; shift ;;
	--no-upload) UPLOAD=0 ;;
	--platform) PLATFORM="$2"; shift ;;
	--repo) REPO="$2"; shift ;;
	--tag) TAG="$2"; shift ;;
	-h | --help) sed -n '2,28p' "$0"; exit 0 ;;
	*) echo "bun-pin-durable: unknown option $1" >&2; exit 2 ;;
	esac
	shift
done

die() { echo "bun-pin-durable: $*" >&2; exit 1; }
case "$MODE" in
auto | release | upstream | adopt) ;;
*) die "unknown mode '$MODE': use auto, release, upstream or adopt" ;;
esac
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

command -v gh >/dev/null 2>&1 || die "needs gh (gh api and gh release upload)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
body="$tmp/$asset"

# Every released `bun-aot-*` archive for this platform, newest release first. The name carries the first
# eight hex digits of the archive's sha256 and the canary date, which is what lets a pin find its own bytes.
released_assets() {
	gh api "repos/$REPO/releases" --paginate --jq '
		[.[] | select(.draft == false)][] | .assets[]
		| select(.name | startswith("bun-aot-"))
		| select(.name | contains("'"$PLATFORM"'"))
		| .browser_download_url'
}

# The first eight hex digits of a sha256 SRI, as the released asset names spell it.
hex8() {
	python3 - "$1" <<'PY'
import base64, sys
print(base64.b64decode(sys.argv[1].split("-", 1)[1]).hex()[:8])
PY
}

# `bun-aot-<version>-<platform>-<hex>-<asset>` or `bun-aot-<version>-<platform>-<asset>`: the version is the
# second field of the asset's own name. Empty when the name carries none.
asset_version() {
	basename "$1" | sed -nE 's/^bun-aot-(canary-[0-9]+)-.*/\1/p'
}

rewrite_pin() {
	local new_url="$1" new_hash="$2" new_version="${3:-}"
	python3 - "$PIN" "$PLATFORM" "$new_url" "$new_hash" "$new_version" <<'PY'
import re, sys
path, platform, url, digest, version = sys.argv[1:6]
text = open(path).read()
head = re.compile(r'^(  version = ")(.*)(";)$', re.M)
block = re.compile(
    r'    %s = {\n'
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
}

# Find a released archive whose bytes are exactly the pin's. The eight-hex filter is a candidate list; the
# full hash is what decides.
find_released() {
	local want found
	want="$(hex8 "$hash")"
	while IFS= read -r found; do
		[ -n "$found" ] || continue
		curl -fsSL -o "$body" "$found" 2>/dev/null || continue
		if [ "$(nix hash file --sri "$body")" = "$hash" ]; then
			found_url="$found"
			return 0
		fi
	done < <(released_assets | grep -F "$want" || true)
	return 1
}

# Upstream moved or is unreachable: the pin's bytes may still live on this repository's release page. A
# released copy is only used when its full sha256 equals the pin's, so the fallback cannot build other bytes.
try_release_fallback() {
	local reason="$1"
	echo "==> $reason; looking for a released copy with the pin's hash" >&2
	if find_released; then
		echo "==> falling back to the released copy $found_url" >&2
		rewrite_pin "$found_url" "$hash" "$(asset_version "$found_url")"
		exit 0
	fi
	die "$reason; no released copy with that hash exists either — run nix/bun-pin-update.sh --publish and push again"
}

case "$MODE" in
adopt)
	found_url="$(released_assets | head -1 || true)"
	if [ -z "$found_url" ]; then
		# The first release ever: there is no copy of ours to adopt, so this once the pin's own URL must serve
		# the bytes it names, and a moved canary is a clear failure rather than a build from other bytes.
		echo "==> no released copy to adopt; downloading the pin's own URL $url"
		curl -fsSL -o "$body" "$url" || die "cannot download $url"
		actual="$(nix hash file --sri "$body")"
		[ "$actual" = "$hash" ] ||
			die "$PLATFORM: the pin names $hash and $url serves $actual — upstream replaced the archive since the bump; run nix/bun-pin-update.sh --publish and push again"
		echo "==> $PLATFORM is the first copy; leaving the pin as it is"
		exit 0
	fi
	echo "==> adopting the newest released copy $found_url"
	curl -fsSL -o "$body" "$found_url" || die "cannot download $found_url"
	new_hash="$(nix hash file --sri "$body")"
	rewrite_pin "$found_url" "$new_hash" "$(asset_version "$found_url")"
	exit 0
	;;
auto | release)
	if find_released; then
		rewrite_pin "$found_url" "$hash" "$(asset_version "$found_url")"
		exit 0
	fi
	[ "$MODE" = auto ] ||
		die "$PLATFORM: the pin's hash $hash is not on https://github.com/$REPO/releases; release mode does not upload. Use --mode upstream, or run nix/bun-pin-update.sh --publish."
	;;
esac

# auto with no exact copy, or upstream: the pin's own URL must serve the bytes it names. A report run only
# verifies that; a publishing run uploads those bytes under a name derived from their hash, so a later upload
# can never replace an archive an older pin points at.
echo "==> downloading the pin's own URL $url"
if ! curl -fsSL -o "$body" "$url"; then
	try_release_fallback "$PLATFORM: cannot download $url"
fi
actual="$(nix hash file --sri "$body")"
if [ "$actual" != "$hash" ]; then
	try_release_fallback "$PLATFORM: the pin names $hash and $url serves $actual — upstream replaced the archive since the bump"
fi
if [ "$UPLOAD" = 0 ]; then
	echo "==> uploads are off; leaving the pin as it is for this run"
	exit 0
fi
hex="$(nix hash file --type sha256 --base16 "$body")"
stamp="$(date -u +%Y%m%d)"
name="bun-aot-$stamp-$PLATFORM-${hex:0:8}-$asset"
gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1 ||
	gh release create "$TAG" --repo "$REPO" --title "Bun pins" \
		--notes "The Bun archives that nix/bun-pin.nix names. Each asset is named after its own bytes, so an upload never replaces one an older pin points at. Written by bun-pin-update.sh --publish and bun-pin-durable.sh --mode auto|upstream."
cp "$body" "$tmp/$name"
gh release upload "$TAG" "$tmp/$name" --repo "$REPO" --clobber
published="https://github.com/$REPO/releases/download/$TAG/$name"
echo "==> published $name"
rewrite_pin "$published" "$hash" ""
