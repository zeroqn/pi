#!/usr/bin/env bash
# Builds the AOT pi host: the `pi --mode rpc` child that the Rust client drives.
#
# Usage: aot-host [--pi DIR] [--out DIR] [--compile-only] [--plugins] [--plugins-list FILE]
#   --pi DIR            the pi tree (default: $PI_REPO, else ../pi beside this checkout)
#   --out DIR           where the executable and its assets go (default: $PI_TUI_OUT, else ./results/pi)
#   --compile-only      skip `npm run build:offline` (for iterating on the compile step alone)
#   --plugins           compile this checkout's extensions into the host as `builtin:<name>` (nix/aot-plugins.txt)
#   --plugins-list FILE the list `--plugins` reads (default: nix/aot-plugins.txt beside this script)
# Environment:
#   PI_TUI_RUNTIME      the Bun with `--aot` (default: `bun` on PATH; the dev shell points it at nix/runtime.nix)
#   PI_TUI_EXTENSIONS   the extensions root the list's paths are relative to (default: the checkout holding this script)
#
# The plugin list is the whole split: `builtins/` holds what this host compiles in, `packages/` holds what pi
# loads from disk, and `package.json`'s `pi.extensions` names only the latter. So pi's own discovery is the
# right behaviour — it finds `packages/magic-context` and nothing else — and no `-ne`/`-e` allowlist is needed.
#
# With --plugins the extensions are part of the module graph, so `--aot` compiles them to machine code; without it
# they are only the ones pi loads at run time (`--aot-allow-code-from-disk`, interpreted and slow). A compiled-in
# extension is `builtin:<name>` and replaceable: an installed copy of the same extension still loads from disk and
# takes over, so the binary carries no duplicate of it only when nothing installs it.
#
# The sources are staged inside the pi tree, because Bun resolves a bare specifier through the nearest
# `tsconfig.json`'s `paths` before any `node_modules`: staged there, a plugin's `@earendil-works/pi-*` import lands
# on the module the host itself uses. Left in place, it lands on the package's own devDependency (pi 1.5.0) — a
# second pi, with its own classes, inside the executable.
#
# The compile is `bun build --compile --aot`, upstream Bun's own ahead-of-time compiler: no patched engine, no
# training profile. Measured on pi 1.6.0: 219 MB, `pi --version` 37-51 ms against 92-109 ms for `--bytecode`.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PI_DIR="${PI_REPO:-}"
OUT="${PI_TUI_OUT:-$PWD/results/pi}"
BUN="${PI_TUI_RUNTIME:-bun}"
BUILD=1
PLUGINS=0
LIST="$HERE/aot-plugins.txt"
# `-` and not `:-`: an empty value means "nothing left on disk", which a release asks for.
EXT_ROOT="${PI_TUI_EXTENSIONS:-$(cd "$HERE/../.." && pwd)}"

while [ $# -gt 0 ]; do
	case "$1" in
	--pi) PI_DIR="$2"; shift ;;
	--out) OUT="$2"; shift ;;
	--compile-only) BUILD=0 ;;
	--plugins) PLUGINS=1 ;;
	--plugins-list) LIST="$2"; shift ;;
	-h | --help) sed -n '2,20p' "$0"; exit 0 ;;
	*) echo "aot-host: unknown option $1" >&2; exit 2 ;;
	esac
	shift
done

die() { echo "aot-host: $*" >&2; exit 1; }
[ -n "$PI_DIR" ] || PI_DIR="$(cd "$PWD/../../pi" 2>/dev/null && pwd || true)"
[ -f "$PI_DIR/packages/coding-agent/package.json" ] || die "no pi tree at '$PI_DIR' (pass --pi DIR or set PI_REPO)"
# Bun 1.5.0's `--aot` implies `--check`, and that check reads pi's root `tsconfig.json`: the wildcard
# `*.json` declaration in `packages/ai/src/providers/data-json.d.ts` makes every generated model catalog
# `unknown`, so the `ModelGroups` constraint fails. The nix build and `aot-release.sh` apply
# `nix/pi-aot-tsconfig.patch` before this script runs; a checkout built here (the dev lane) is patched
# once, in place, because the tree script carries the patch beside it.
if [ -f "$PI_DIR/packages/ai/src/providers/data-json.d.ts" ] &&
	! grep -q 'data-json.d.ts' "$PI_DIR/tsconfig.json" 2>/dev/null; then
	AOT_TSCONFIG_PATCH="$HERE/pi-aot-tsconfig.patch"
	[ -f "$AOT_TSCONFIG_PATCH" ] ||
		die "$PI_DIR does not exclude packages/ai/src/providers/data-json.d.ts from its tsconfig, which Bun's --aot type check needs; apply extensions/tui/nix/pi-aot-tsconfig.patch to it (patch -p1)"
	echo "==> applying $(basename "$AOT_TSCONFIG_PATCH") to $PI_DIR"
	# A checkout (the dev lane) is a git work tree, and `git apply` is there whether or not `patch` is on
	# PATH; the sandbox's copy is not, and its stdenv always carries `patch`.
	if [ -d "$PI_DIR/.git" ]; then
		git -C "$PI_DIR" apply "$AOT_TSCONFIG_PATCH" ||
			die "$(basename "$AOT_TSCONFIG_PATCH") does not apply to $PI_DIR; rebase it (docs/packaging.md)"
	else
		(cd "$PI_DIR" && patch -p1 --forward --batch <"$AOT_TSCONFIG_PATCH") ||
			die "$(basename "$AOT_TSCONFIG_PATCH") does not apply to $PI_DIR; rebase it (docs/packaging.md)"
	fi
fi
command -v npm >/dev/null 2>&1 || die "npm is required"
"$BUN" --version >/dev/null 2>&1 || die "'$BUN' does not run (set PI_TUI_RUNTIME)"
# The AOT compiler is in Bun's canary builds only: a released Bun fails here, so say which one is in use.
"$BUN" build --compile --help 2>&1 | grep -q -- '--aot' ||
	die "$("$BUN" --version) has no 'bun build --compile --aot'; point PI_TUI_RUNTIME at nix/runtime.nix's Bun"

DATA="$PI_DIR/packages/ai/src/providers/data"
if [ "$BUILD" = 1 ]; then
	# A fresh checkout has no dependencies, and pi's build is npm scripts.
	if [ ! -d "$PI_DIR/node_modules" ]; then
		echo "==> installing pi's dependencies"
		if [ -f "$PI_DIR/package-lock.json" ]; then
			(cd "$PI_DIR" && npm ci --no-audit --no-fund) || die "npm ci failed"
		else
			(cd "$PI_DIR" && npm install --no-audit --no-fund) || die "npm install failed"
		fi
	fi
	# The generated model data is gitignored: `build:offline` refuses to build without it.
	if [ ! -d "$DATA" ]; then
		echo "==> model data missing: npm run hydrate:model-data (fetches models.dev, OpenRouter, the gateways)"
		(cd "$PI_DIR" && npm run hydrate:model-data >/dev/null) || die "hydrate:model-data failed"
	fi
	echo "==> building pi's dist (npm run build:offline)"
	(cd "$PI_DIR" && npm run build:offline >/dev/null) || die "build:offline failed"
fi
[ -f "$PI_DIR/packages/coding-agent/dist/bun/cli.js" ] ||
	die "no dist/bun/cli.js in $PI_DIR: run without --compile-only first"

# The entry `--plugins` compiles instead of pi's own: pi's `main()`, with each extension handed to it as a
# factory that imports its module when pi loads it. A literal `import()` per plugin is a chunk of its own under
# `--splitting`, so one plugin's top-level code is one function — the AOT compiler refuses a function over 256 KB.
plugin_entry() {
	printf 'import { main } from "../dist/main.js";\n\nconst plugins = [\n'
	while IFS=$'\t' read -r name entry; do
		case "$name" in '' | '#'*) continue ;; esac
		[ -f "$EXT_ROOT/$entry" ] || die "no entry file for plugin '$name': $EXT_ROOT/$entry"
		printf '\t{ name: "%s", builtin: true, replaceable: true, factory: async (api: any) => { const mod: any = await import("./src/%s"); await (mod.default ?? mod.host)(api); } },\n' \
			"$name" "$entry"
	done < "$LIST"
	printf '];\n\nawait main(process.argv.slice(2), { extensionFactories: plugins as any });\n'
}

echo "==> compiling ahead of time with Bun $("$BUN" --version)"
mkdir -p "$OUT"
ENTRY="./dist/bun/cli.js"
STAGE="$PI_DIR/packages/coding-agent/.aot-plugins"
# The stage `--plugins` compiles: each staged top directory's sources, one `node_modules` symlink per package, and a
# `tsconfig.json` whose `paths` are pi's own. Three rules, each one something the dedupe needs:
#
#  - the stage is inside the pi tree, so pi's `tsconfig.json` is an ancestor of every staged file and its `paths`
#    apply to them;
#  - a package's own `tsconfig.json` is not staged, because the nearest tsconfig is the one Bun reads and a
#    paths-free one would put the package's `node_modules` copy back in front of pi's modules;
#  - `node_modules` is not staged either: each package's install tree is symlinked whole, so its other dependencies
#    still resolve, and `@earendil-works` is only reached if `paths` misses.
stage_plugins() {
	rm -rf "$STAGE"
	mkdir -p "$STAGE/src"
	# A plugin's sources keep their bare imports (`@sinclair/typebox`, `@mozilla/readability`), and Bun leaves
	# them external when it cannot resolve them — the host then starts and dies with "Cannot find package ...
	# imported from /$bunfs/..." the moment an extension loads. The install therefore has to exist before the
	# bundle is built, and its tree has to be reachable from the stage: a fresh CI checkout has neither. Measured
	# 2026-12-08: a tree with `node_modules` builds a host that loads every extension, the same tree archived
	# without it builds one that cannot load two of them.
	if [ ! -d "$EXT_ROOT/node_modules" ] && [ -w "$EXT_ROOT" ]; then
		echo "==> installing the extensions' dependencies (no $EXT_ROOT/node_modules yet)"
		(cd "$EXT_ROOT" && "$BUN" install --frozen-lockfile) || die "cannot install $EXT_ROOT"
	fi
	[ -d "$EXT_ROOT/node_modules" ] || die "no $EXT_ROOT/node_modules: the plugins' imports cannot resolve"
	ln -sfn "$EXT_ROOT/node_modules" "$STAGE/node_modules"
	for top in $(grep -v '^#\|^$' "$LIST" | cut -f2 | cut -d/ -f1 | grep -v '^$' | sort -u); do
		tar -C "$EXT_ROOT" --exclude=node_modules --exclude='tsconfig*.json' -cf - "$top" |
			tar -C "$STAGE/src" -xf -
	done
	for modules in "$EXT_ROOT"/*/*/node_modules; do
		[ -d "$modules" ] || continue
		package="$STAGE/src/${modules#"$EXT_ROOT"/}"
		if [ -d "${package%/node_modules}" ]; then ln -s "$modules" "$package"; fi
	done
	AOT_TSCONFIG="$PI_DIR/tsconfig.json" AOT_STAGED="$STAGE/tsconfig.json" node -e '
		const fs = require("node:fs");
		const paths = JSON.parse(fs.readFileSync(process.env.AOT_TSCONFIG, "utf8")).compilerOptions?.paths;
		if (!paths) {
			console.error("aot-host: no compilerOptions.paths in " + process.env.AOT_TSCONFIG);
			process.exit(1);
		}
		// The stage is three levels below the tree the table is relative to: $PI/packages/coding-agent/.aot-plugins.
		const staged = {};
		for (const [name, targets] of Object.entries(paths)) {
			staged[name] = targets.map((target) => "../../../" + target.replace(/^\.\//, ""));
		}
		// pi reaches its own package by name, and Bun resolves that self-reference to `dist/index.js`; a plugin must
		// land on that same module rather than on a second copy compiled from `src`.
		staged["@earendil-works/pi-coding-agent"] = ["../dist/index.js"];
		fs.writeFileSync(process.env.AOT_STAGED, JSON.stringify({ compilerOptions: { paths: staged } }, null, "\t") + "\n");
	' || die "cannot write $STAGE/tsconfig.json"
	plugin_entry > "$STAGE/entry.ts"
}

if [ "$PLUGINS" = 1 ]; then
	[ -f "$LIST" ] || die "no plugin list at '$LIST'"
	[ -d "$EXT_ROOT/packages" ] || die "no extensions at '$EXT_ROOT' (pass a list, or set PI_TUI_EXTENSIONS)"
	n=$(grep -cv '^#\|^$' "$LIST" || true)
	echo "==> compiling in $n extensions from $EXT_ROOT (staged at $STAGE)"
	stage_plugins
	ENTRY="./.aot-plugins/entry.ts"
fi
(cd "$PI_DIR/packages/coding-agent" && "$BUN" build --compile --aot --splitting --format=esm \
	--no-compile-autoload-bunfig --no-compile-autoload-dotenv --compile-autoload-package-json \
	--aot-allow-code-from-disk \
	"$ENTRY" ./src/utils/image-resize-worker.ts ./src/extensions/codemode/worker.ts \
	--outfile "$OUT/pi")
if [ "$PLUGINS" = 1 ]; then rm -rf "$STAGE"; fi

echo "==> staging what the executable reads beside itself"
(cd "$PI_DIR/packages/coding-agent" && npm run --silent copy-binary-assets >/dev/null) ||
	die "copy-binary-assets failed"
DIST="$PI_DIR/packages/coding-agent/dist"
for asset in package.json README.md CHANGELOG.md docs examples theme assets export-html photon_rs_bg.wasm; do
	[ -e "$DIST/$asset" ] && cp -R "$DIST/$asset" "$OUT/"
done
# The client's own platform helpers, when this tree has them built (optional: --aot-allow-code-from-disk
# loads them at run time).
case "$(uname -s)" in
Linux) os=linux ;;
Darwin) os=darwin ;;
*) os=none ;;
esac
case "$(uname -m)" in
x86_64 | amd64) arch=x64 ;;
arm64 | aarch64) arch=arm64 ;;
*) arch=none ;;
esac
PREBUILTS="$PI_DIR/packages/tui/native/$os/prebuilds/$os-$arch"
[ -d "$PREBUILTS" ] && { mkdir -p "$OUT/native/$os/prebuilds"; cp -R "$PREBUILTS" "$OUT/native/$os/prebuilds/"; }

# The compiled executable carries /lib64/ld-linux-x86-64.so.2 whatever Bun's own interpreter is, which a
# NixOS host does not have. Give it the runtime's own patched interpreter and rpath instead.
if command -v patchelf >/dev/null 2>&1; then
	interp="$(patchelf --print-interpreter "$BUN" 2>/dev/null || true)"
	rpath="$(patchelf --print-rpath "$BUN" 2>/dev/null || true)"
	if [ -n "$interp" ] && [ -e "$interp" ]; then
		patchelf --set-interpreter "$interp" ${rpath:+--set-rpath "$rpath"} "$OUT/pi"
	fi
fi

# The executable and what it reads beside itself are one artifact: pi's version is a run-time read of
# `$PI_PACKAGE_DIR/defaults-to-dirname(execPath)/package.json` (packages/coding-agent/src/config.ts:417-607),
# so a missing sidecar is not an error the binary reports — it prints `0.0.0`. Catch that here instead.
# `PI_PACKAGE_DIR` is set for both runs: an inherited one (a dev shell or a pi session that started this script)
# would point the check at a different installation's package.json, and the executable would answer its version.
PI_PACKAGE_DIR="$OUT" "$OUT/pi" --version >/dev/null 2>&1 ||
	die "$OUT/pi does not start (a non-NixOS host without patchelf needs /lib64)"
expected="$(node -p "require('$OUT/package.json').version" 2>/dev/null || true)"
[ -n "$expected" ] || die "no readable package.json beside the executable: stage it, or set PI_PACKAGE_DIR"
actual="$(PI_PACKAGE_DIR="$OUT" "$OUT/pi" --version)"
[ "$actual" = "$expected" ] || die "$OUT/pi reports '$actual' but package.json says '$expected'"
echo "==> $OUT/pi ($(du -h "$OUT/pi" | cut -f1)), pi $actual"
# Startup, three runs, as the client pays it: the executable is a child process either way.
for _ in 1 2 3; do
	start=$(date +%s%N)
	"$OUT/pi" --version >/dev/null
	echo "    $(( ($(date +%s%N) - start) / 1000000 )) ms"
done
