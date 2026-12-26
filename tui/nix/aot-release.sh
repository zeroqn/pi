#!/usr/bin/env bash
# Builds this platform's AOT release artifacts: pi, compiled ahead of time, and the Bun that compiled it.
#
# Usage: aot-release.sh [--pi DIR] [--stage DIR] [--from DIR] [--no-plugins] [--no-patch]
#        aot-release.sh --tag-for VERSION   print the release tag without building
#   --pi DIR      the pi tree the host is built from (default: $PI_REPO, else ../pi)
#   --stage DIR   where the artifacts are written (default: $ROOT/results/release)
#   --from DIR    package this AOT build instead of compiling (a previous aot-host output)
#   --no-plugins  build a host without this checkout's extensions (the default compiles them in)
#   --no-patch    build a host without the behavioural patches (`nix/pi-channel.patch` and
#                 `nix/pi-tool-bridge.patch`; no extension-UI channel, no automatic tool-bridge hook). The
#                 default applies both, once, to whatever tree is built. The AOT type-check exclusion
#                 (`nix/pi-aot-tsconfig.patch`) is applied either way.
# Environment:
#   RELEASE_URL   where the assets will be served from (default: the OWNER/REPO placeholder)
#   MANIFEST_OUT  write this platform's entry for nix/manifest.nix to that file
#   PI_TUI_EXTENSIONS  the extensions checkout the host's plugins come from (default: this one)
#
# The revision belongs to the release tag, not to the filenames or the version pi reports:
#   pi-aot-<pi version>-<platform>.tar.gz    pi, its assets, and LICENSE. The compiled-in extensions are in
#                                            the executable; `packages/` extensions load from disk as usual
#   bun-aot-<pin version>-<platform>.zip      the Bun archive that host was compiled with, hash-checked
#
# The Rust client is its own stream: `tui-release.sh`, tag `tui-v<client version>`.
#
# On a NixOS host the tarball's interpreter is not there: install it through the flake (`packages.pi-prebuilt`),
# which patches it, rather than unpacking the tarball by hand.
set -euo pipefail

die() { echo "aot-release: $*" >&2; exit 1; }
# In nix develop this script runs from the store, not from the source tree.
ROOT="${PI_TUI_SRC:-$PWD}"

if [ "${1:-}" = --tag-for ]; then
	[ "$#" = 2 ] || die "--tag-for expects one pi version"
	[[ $2 =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]] || die "invalid pi version: $2"
	revision="$(jq -cs --arg version "$2" '
		if length != 1 or (.[0] | type) != "object" then error("expected a version map")
		elif (.[0] | has($version)) then .[0][$version] else 0 end
	' "$ROOT/nix/aot-revisions.json")"
	[[ $revision =~ ^(0|[1-9][0-9]*)$ ]] || die "invalid AOT revision for pi $2: $revision"
	tag="pi-v$2"
	if [ "$revision" != 0 ]; then tag+="-r$revision"; fi
	echo "$tag"
	exit 0
fi

PI_DIR="${PI_REPO:-}"
STAGE=""
FROM=""
PLUGINS=1
PATCH=1

while [ $# -gt 0 ]; do
	case "$1" in
	--pi) PI_DIR="$2"; shift ;;
	--stage) STAGE="$2"; shift ;;
	--from) FROM="$2"; shift ;;
	--no-plugins) PLUGINS=0 ;;
	--no-patch) PATCH=0 ;;
	-h | --help) sed -n '2,20p' "$0"; exit 0 ;;
	*) echo "aot-release: unknown option $1" >&2; exit 2 ;;
	esac
	shift
done

[ -f "$ROOT/Cargo.toml" ] || die "no flake tree at $ROOT (run from extensions/tui, or set PI_TUI_SRC)"
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) PLATFORM=x86_64-linux ;;
Linux-aarch64 | Linux-arm64) PLATFORM=aarch64-linux ;;
Darwin-arm64 | Darwin-aarch64) PLATFORM=aarch64-darwin ;;
*) die "no release artifact for $(uname -s) $(uname -m)" ;;
esac
STAGE="${STAGE:-$ROOT/results/release}"
mkdir -p "$STAGE"
echo "==> $PLATFORM, staging into $STAGE"

hash_of() {
	if command -v nix >/dev/null 2>&1; then
		nix hash file --sri "$1"
	else
		echo "sha256-$(openssl dgst -sha256 -binary "$1" | base64 | tr -d '\n')"
	fi
}

# --- pi, ahead of time --------------------------------------------------------------------------------
if [ -n "$FROM" ]; then
	HOST_DIR="$FROM"
else
	[ -f "$PI_DIR/packages/coding-agent/package.json" ] || die "no pi tree at '$PI_DIR' (pass --pi DIR)"

	# The channel patch: pi's rpc mode has no generic extension-UI request without it, and our client's
	# questionnaire (plus `ask-user-question`) rides it. One tracked file, applied here and by
	# `nix/pi-local.nix` for `.#pi`, so a released host and a built one cannot disagree. Applied once:
	# a tree that already carries the channel (the local checkout the patch was cut from) is left alone.
	RPC_MODE="$PI_DIR/packages/coding-agent/src/modes/rpc/rpc-mode.ts"
	CHANNEL_PATCH="$ROOT/nix/pi-channel.patch"
	if [ "$PATCH" = 1 ]; then
		[ -f "$CHANNEL_PATCH" ] || die "no channel patch at $CHANNEL_PATCH"
		if grep -q 'custom_request' "$RPC_MODE" 2>/dev/null; then
			echo "==> the extension-UI channel is already in $PI_DIR"
		else
			echo "==> applying $(basename "$CHANNEL_PATCH") to $PI_DIR"
			(cd "$PI_DIR" && patch -p1 --forward --batch <"$CHANNEL_PATCH") ||
				die "$(basename "$CHANNEL_PATCH") does not apply to $PI_DIR; rebase it (docs/packaging.md)"
		fi
		grep -q 'custom_request' "$RPC_MODE" 2>/dev/null ||
			die "the host tree still has no extension-UI channel; refusing to build a host that cannot ask"
	else
		echo "==> --no-patch: building a host without the extension-UI channel"
	fi

	# The tool-bridge hook: every extension's registerTool publishes into the pi-tool-bridge owners slot.
	# Applied once; a tree that already carries the hook (the local checkout the patch was cut from) is left alone.
	EXT_LOADER="$PI_DIR/packages/coding-agent/src/core/extensions/loader.ts"
	TOOL_BRIDGE_PATCH="$ROOT/nix/pi-tool-bridge.patch"
	if [ "$PATCH" = 1 ]; then
		[ -f "$TOOL_BRIDGE_PATCH" ] || die "no tool-bridge patch at $TOOL_BRIDGE_PATCH"
		if grep -q 'createAutoToolBridge' "$EXT_LOADER" 2>/dev/null; then
			echo "==> the automatic tool-bridge hook is already in $PI_DIR"
		else
			echo "==> applying $(basename "$TOOL_BRIDGE_PATCH") to $PI_DIR"
			(cd "$PI_DIR" && patch -p1 --forward --batch <"$TOOL_BRIDGE_PATCH") ||
				die "$(basename "$TOOL_BRIDGE_PATCH") does not apply to $PI_DIR; rebase it (docs/packaging.md)"
		fi
		grep -q 'createAutoToolBridge' "$EXT_LOADER" 2>/dev/null ||
			die "the host tree still has no automatic tool-bridge hook; refusing to build a host without it"
	fi

	# The AOT type-check exclusion: Bun 1.5.0's `--aot` implies `--check`, and that check reads pi's root
	# `tsconfig.json`. The wildcard `*.json` declaration in `packages/ai/src/providers/data-json.d.ts` then
	# makes every generated model catalog `unknown` and the `ModelGroups` constraint fails. Applied even with
	# `--no-patch`: it changes no runtime code, and the unpatched control host must still compile.
	AOT_TSCONFIG="$PI_DIR/tsconfig.json"
	AOT_TSCONFIG_PATCH="$ROOT/nix/pi-aot-tsconfig.patch"
	if [ -f "$AOT_TSCONFIG" ] && [ -f "$AOT_TSCONFIG_PATCH" ]; then
		if grep -q 'data-json.d.ts' "$AOT_TSCONFIG"; then
			echo "==> the AOT type-check exclusion is already in $PI_DIR"
		else
			echo "==> applying $(basename "$AOT_TSCONFIG_PATCH") to $PI_DIR"
			(cd "$PI_DIR" && patch -p1 --forward --batch <"$AOT_TSCONFIG_PATCH") ||
				die "$(basename "$AOT_TSCONFIG_PATCH") does not apply to $PI_DIR; rebase it (docs/packaging.md)"
		fi
	fi

	HOST_DIR="$STAGE/host"
	rm -rf "$HOST_DIR"
	AOT_HOST="$(command -v aot-host || echo "$ROOT/nix/aot-host.sh")"
	[ -x "$AOT_HOST" ] || die "no aot-host (run from nix develop)"
	if [ "$PLUGINS" = 1 ]; then
		# The list is named, not inferred. An `aot-host` from PATH is the dev shell's store copy, whose own
		# directory holds no `aot-plugins.txt`, so `--plugins` there dies "no plugin list" — measured here
		# 2026-12-07 while proving this script. The tree's list is the one a release must compile in.
		PI_DIR="$PI_DIR" PI_TUI_OUT="$HOST_DIR" "$AOT_HOST" --pi "$PI_DIR" --out "$HOST_DIR" --plugins \
			--plugins-list "$ROOT/nix/aot-plugins.txt"
	else
		PI_DIR="$PI_DIR" PI_TUI_OUT="$HOST_DIR" "$AOT_HOST" --pi "$PI_DIR" --out "$HOST_DIR"
	fi
fi
PI_VERSION="$(node -p "require('$HOST_DIR/package.json').version")"
[ -n "$PI_VERSION" ] || die "no package.json in $HOST_DIR"
PI_TGZ="$STAGE/pi-aot-$PI_VERSION-$PLATFORM.tar.gz"
rm -rf "$STAGE/host-tar" && mkdir -p "$STAGE/host-tar"
install -m755 "$HOST_DIR/pi" "$STAGE/host-tar/pi"
for asset in package.json theme assets export-html docs examples native photon_rs_bg.wasm; do
	[ -e "$HOST_DIR/$asset" ] && cp -R "$HOST_DIR/$asset" "$STAGE/host-tar/"
done
[ -f "$PI_DIR/LICENSE" ] && cp "$PI_DIR/LICENSE" "$STAGE/host-tar/"
tar -C "$STAGE/host-tar" -czf "$PI_TGZ" .

# --- the Bun that compiled it -------------------------------------------------------------------------
# Upstream's canary assets are replaced daily and their old URLs stop working, so the release carries a copy.
BUN_VERSION="$(sed -n 's/^  version = "\(.*\)";$/\1/p' "$ROOT/nix/bun-pin.nix")"
# The pin's own URL, not upstream's tag: this is the archive the host was compiled with (runtime.nix builds
# from the same file), and naming anything else here is what shipped a Bun the host never used.
read -r BUN_URL BUN_HASH <<<"$(python3 "$ROOT/nix/bun-pin-tools.py" asset "$PLATFORM")"
[ -n "$BUN_URL" ] || die "no Bun archive for $PLATFORM in nix/bun-pin.nix"
BUN_ZIP="$STAGE/bun-aot-$BUN_VERSION-$PLATFORM.zip"
if [ ! -f "$BUN_ZIP" ]; then
	echo "==> staging Bun $BUN_VERSION ($BUN_URL)"
	curl -fsSL -o "$BUN_ZIP" "$BUN_URL" || die "cannot download $BUN_URL"
fi
[ "$(hash_of "$BUN_ZIP")" = "$BUN_HASH" ] ||
	die "the Bun archive staged does not match the pin: $(hash_of "$BUN_ZIP") vs $BUN_HASH"

# --- the manifest entry -------------------------------------------------------------------------------
RELEASE_URL="${RELEASE_URL:-https://github.com/OWNER/REPO/releases/download/RELEASE_TAG}"
ENTRY="$(
	cat <<MANIFEST
  $PLATFORM = {
    piAot = {
      version = "$PI_VERSION";
      url = "$RELEASE_URL/$(basename "$PI_TGZ")";
      hash = "$(hash_of "$PI_TGZ")";
    };
    bunAot = {
      version = "$BUN_VERSION";
      url = "$RELEASE_URL/$(basename "$BUN_ZIP")";
      hash = "$BUN_HASH";
    };
  };
MANIFEST
)"

echo
echo "==> artifacts"
ls -la "$PI_TGZ" "$BUN_ZIP"
echo
if [ -n "${MANIFEST_OUT:-}" ]; then
	printf '%s\n' "$ENTRY" >"$MANIFEST_OUT"
	echo "==> manifest entry written to $MANIFEST_OUT"
fi
printf '%s\n' "$ENTRY"
echo
echo "  sha256sum for people who do not use Nix:"
(cd "$STAGE" && sha256sum "$(basename "$PI_TGZ")" "$(basename "$BUN_ZIP")" 2>/dev/null) || true
