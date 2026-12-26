# Packaging: one `pi`, two binaries

Ticket 10 of the `tui-rust` map. The target is a machine where typing `pi` starts the Rust client, and the
host it drives is a stock pi build.

## The layout

```
bin/pi        the wrapper: takes the `pi` name
bin/rpi       the Rust client
bin/pi-host   the host (stock pi; `--mode rpc` reads it)
```

`bin/pi` resolves the client as `PI_TUI_CLIENT` -> `rpi` beside it -> `rpi` on PATH, and the host as
`PI_TUI_HOST` -> `pi-host` beside it -> `pi-host` on PATH -> `pi` on PATH. Nothing in the wrapper is
load-bearing: a machine with only the stock pi still works, because the client speaks `--mode rpc` to
whatever answers.

The client resolves the same host on its own when the wrapper is not in front of it: `PI_TUI_HOST` as one
command line, else `pi` on PATH in RPC mode. The `nix develop` shell exports that variable as `.#pi` — the
pinned pi with this repository's builtins, `nix/pi-channel.patch` and `nix/pi-tool-bridge.patch` compiled
in — and installs it as both `pi` and `pi-dev`, so the shell has one host and one version whatever `pi` the
caller has on PATH. It is
`.#pi` alone that the shell realises; `.#rpi` is still built by `just rpi` when asked for. The wrapper exports that variable rather than passing a flag: the client has no host
flag since v1 retired (`--pi` became the first prompt instead of the host, which is why `bin/pi` used to
run the wrong host).

## Releases: two streams, gated and attested

Building an AOT host needs the canary Bun, a pi checkout and a compile; a user of this client should not
repeat any of that. So each release carries artifacts per platform, named by URL and hash in one of two
manifests. The two are separate on purpose: the client changes far more often than pi does, so a pi release
must neither wait for it nor drag a half-finished client into a pi version.

| Stream | Tag | Assets per platform | Manifest |
|---|---|---|---|
| the agent | `pi-v<pi version>` or `pi-v<pi version>-r<N>` | `pi-aot-<pi>-<platform>.tar.gz` (the host and its assets), `bun-aot-<pin>-<platform>.zip` (the engine it was compiled with) | `nix/manifest.nix` |
| the client | `tui-v<client version>` | `pi-tui-<client>-<platform>.tar.gz` (`rpi` and the `pi` wrapper) | `nix/manifest-tui.nix` |

The agent's host is pi's `v1.12.0` plus two behavioural patches this repository takes on upstream:
`nix/pi-channel.patch` adds the generic extension-UI request rpc mode lacks (`custom_request`), which the
client's questionnaire window rides (`../docs/adr/0012-we-carry-a-patch-on-upstream-pi-for-the-extension-ui-channel.md`);
`nix/pi-tool-bridge.patch` hooks `pi.registerTool` so every extension's tools are published to the
tool-bridge automatically, with explicit publishers winning over automatic duplicates. A `pi-src` bump
rebases those patches in the same change: the pin and the patches move together, or neither does. A third,
build-only patch (`nix/pi-aot-tsconfig.patch`, § The host) is not a behaviour change: it keeps Bun's AOT
type check on the type program pi's own build uses, and both pipelines apply it.

`tui-release.yml` runs on **dispatch only** — the client is under heavy development, so nothing is built on
a push. A dispatch builds `x86_64-linux` and runs the client's `cargo test`; it publishes
`tui-v<version>` (from `tui/Cargo.toml`) when `publish` is checked. Both of its build steps run in
`nix develop .#client`, the client-only shell: it carries Rust, cargo, git and `tui-release` and does not
include the AOT host or the Bun pin, so a client release never realizes the host. `aot-release.yml`
publishes the agent on a push to `release/aot`.

Both streams build `x86_64-linux` alone. An `aarch64-linux` leg was added to each and removed again
(2026-11-26): it failed on `ubuntu-24.04-arm`, and no arm64 artifact has ever been published, so nothing
downstream lost a binary. `flake.nix` still evaluates on both aarch64 systems, so a developer's own
`nix develop` works there; only the release builds are x86_64-linux.

Downstream, with this repository as an input (`extensions/` is the repository root, so the flake is in the
`tui` subdirectory):

```nix
inputs.pi-tui = {
  url = "github:zeroqn/pi?dir=tui";
  inputs.nixpkgs.follows = "nixpkgs";
};

# then, for the platform you build on:
pi-tui.packages.x86_64-linux.pi            # pi, compiled by this flake: ./pi + assets, bin/pi wrapper
pi-tui.packages.x86_64-linux.rpi           # rpi + the wrapper, compiled by this flake
pi-tui.packages.x86_64-linux.pi-prebuilt   # the same host, downloaded: bin/pi, libexec/pi/pi, share/pi
pi-tui.packages.x86_64-linux.rpi-prebuilt  # rpi + the wrapper, from the client's own release
pi-tui.packages.x86_64-linux.bun-aot       # the Bun the host was compiled with
```

`pi` and `rpi` are **built**: `nix/pi-local.nix` compiles the host from the `pi-src` input with this
tree's extensions in (`--override-input pi-src path:<checkout>` builds a working pi tree), and
`nix/package.nix` compiles the client. The two `-prebuilt` names exist **only for a platform the manifest
carries**, so a downstream lock taken before a release has `rpi` and `bun-aot` but no prebuilt host.
`pi-prebuilt` installs the executable in `libexec` and the assets in `share`, and its `bin/pi` sets
`PI_PACKAGE_DIR` at the second — the one-artifact rule as a store layout. Everything installed from a
release goes through `nix/prebuilt.nix`, which patches the interpreter for this store.

`pi-prebuilt`'s `bin/pi` also exports `ONNXRUNTIME_LIB_PATH` and a `LD_LIBRARY_PATH` entry carrying
`packages.onnxruntime-shim`, so a consumer of this flake's host gets Magic Context's native embeddings
without a dev shell: the host embeds the canary Bun above (>= 1.4), the plugin takes the `native` path, and
what it loads is the binding `../packages/onnxruntime-node` ships. Both exports have to be in the launching
process — glibc reads `LD_LIBRARY_PATH` before any JavaScript runs — and the shim is a reference of the
output, so installing the host installs the shim. Both exports exist on `x86_64-linux` only: the binding
`packages/onnxruntime-node` vendors is `linux/x64`, so the shim's one declared platform is the only one with
something to load it, and a host released for any other platform carries neither export.
`nix/onnxruntime-check.sh` is the gate: it builds vectors from the plugin's own transformers chunk on the
shell's Bun and, with `--host`, inside the host's own process with the outer environment stripped.

### What publishes, and what decides it

A release is a **push to a release branch**, and the workflow writes nothing back to the repository:

| branch | workflow | publishes |
|---|---|---|
| `release/aot` | `aot-release.yml` | The pi version from `tui/flake.lock` and its build revision from `tui/nix/aot-revisions.json` |
| `release/tui` | `tui-release.yml` | `tui-v<version>`, from `tui/Cargo.toml` |

A `workflow_dispatch` on either is the report path: it builds, gates and attests, and uploads nothing unless
`publish` is checked. If the tag already has assets, the workflow still builds and runs the gates.
It does not replace those assets.

**To release new builtins without changing pi**, increment the entry for that pi version in
`nix/aot-revisions.json`. For example, `{"1.10.0": 1}` selects `pi-v1.10.0-r1`. Set it to `2` for
`pi-v1.10.0-r2`. A missing entry or zero selects the original tag, so `1.12.0` starts at `pi-v1.12.0`.
The workflow uses the same lookup for a manual `pi_ref`. Check the tag before you push:

```sh
# From tui/
nix/aot-release.sh --tag-for 1.10.0
bash nix/test-aot-tag.sh
```

Only the release tag and the download URLs carry the revision. The executable, asset names and
`piAot.version` still use the upstream pi version. After publication, verify the `records` artifact
against both downloads before updating the pins below.

**The repository decides, the workflow only builds.** The pi version is the locked `pi-src` revision, the Bun
is `nix/bun-pin.nix`, and neither workflow selects a new version or a new hash. The workflow can make the
pinned bytes durable, but it never chooses different bytes. That is the fix for a month of releases that
could fail for reasons outside the commit: a workflow that re-pins races upstream's `canary` (its assets are
replaced several times a day — three hashes on 2026-12-08 alone), and a bot commit on `main` records numbers
nobody read.

**The pin always names a durable copy, and one step settles where.** The pin's hash is the decision; the URL
is staging. `bun-pin-durable.sh` runs before the build and has four modes:

- `upstream` — the default, and what a push to `release/aot` runs. The pin's own URL is downloaded, **its
  hash must equal the pin's**, and those verified bytes are uploaded to this repository's `bun-pin` release
  under a name derived from their own sha256, then written back into the pin **in the runner only**. If
  upstream is unreachable or no longer serves the pin's bytes, the step reuses a released `bun-aot-*` archive
  whose sha256 equals the pin; if there is none, the run fails.
- `auto` — reuse a released archive whose bytes match the pin first; otherwise the upstream path above.
- `release` — released copies only; fail if the pin's hash is not on the release page. No download from
  upstream, no upload.
- `adopt` — the previous behaviour: the newest released `bun-aot-*.zip` for this platform, whatever its hash.
  Legacy; it can build bytes the pin does not name.

A `workflow_dispatch` picks the mode; a push uses `upstream`. To force the release page when upstream is
broken without editing `nix/bun-pin.nix`, pick `release` (or change the workflow's `BUN_MODE` fallback to
`release`). A report run — `publish` unchecked, or a tag that already carries assets — adds `--no-upload`:
it still adopts a matching released copy, or verifies the pin's own URL and leaves the pin alone. The
`bun-pin` copy may be uploaded before the host gates: it is a source the build consumes, not a release
artifact. `bun-pin-update.sh --publish` still exists for a local pre-publish, but the workflow can now make
the pin durable on its own.

CI never commits the rewrite; the run's `records` carries the pin a dev commits.

```sh
nix/bun-pin-update.sh --check         # exit 0 current, 10 moved; plain bash, no `nix develop`
nix/bun-pin-update.sh                 # bump the hash from what upstream serves now
nix/bun-pin-durable.sh --mode upstream --platform x86_64-linux # what the build job runs by default
nix/bun-pin-durable.sh --mode release --platform x86_64-linux  # reuse only, no upstream
nix/bun-pin-update.sh --publish       # pre-publish a canary locally (needs `gh`)
nix/bun-pin-update.sh --stage         # a local dry run: the pin names a store copy, true on this machine only
```

`bun-pin-tools.py claim` still records what upstream claims (asset, hash, etag) for the `bun-pin/v1`
attestation.

**The records are the dev's.** After the page exists, the publish job's run summary carries the two files the
release makes — `nix/manifest.nix` (and `nix/manifest-tui.nix` for the client), and `nix/bun-pin.nix` from
`bun-pin-tools.py from-entries` — and the same text is uploaded as the `records` artefact. The dev reads the
page, hashes the assets, commits them (`bun-pin-tools.py verified gh-<tag> <pi version>` fills the pin's
`verified` line) and that is what `.#pi-prebuilt` and `#rpi-prebuilt` then resolve.

**The hash is the pin, never the etag.** Measured 2026-11-23: Bun replaced a `canary` asset without changing
its etag, so a check that trusted the etag passed a stale pin straight into a build, which then failed with
`hash mismatch in fixed-output derivation`. `bun-pin-update.sh --check` therefore downloads the pin's own URL
(about 78 MB) and hashes it. That also means `--check` needs no dev shell, which matters because the shell
itself builds `bun-aot` and cannot start while the pin is stale.

**A Bun bump also moves the dependency hash.** `tui/flake.nix`'s `bunDepsHash` is the fixed output of the
extensions' installed `node_modules` tree. It changes when `bun.lock` moves, and when the pinned Bun changes:
measured 2026-12-15, canary-20261215 produced a different tree from canary-20261208 with the same `bun.lock`.
A `hash mismatch in fixed-output derivation` naming `pi-tui-extension-deps` is that stale hash; put the
error's `got:` value into `bunDepsHash` and rebuild. A mismatch naming `bun-aot` is the different case: the
pin's URL moved. The workflow's `upstream` mode falls back to a released copy with the pin's hash; when none
exists, re-run `nix/bun-pin-update.sh` (local) and push again.

### Nothing publishes unless every gate passes

1. `nix/aot-smoke.sh` — the executable reports the version of the manifest beside it, answers `get_state`
   over `--mode rpc`, and the client starts under a pty.
2. `tools/harness/smoke_host.py --host <aot pi>` — the client spawns that host, a fake model answers, and
   the answer is painted. Verified locally: `ok: 'Done' rendered from a live RPC host (3796 bytes, 39
   frames)`.
3. `tools/harness/smoke_questionnaire.py --binary <rpi> --host <aot pi>` — a cell asks its questions and
   the client draws pi's own window over the channel `nix/pi-channel.patch` adds, then answers it as one
   result. A host without the channel walks one dialog per question and fails the check.

A failing gate fails the run, and the pin, the manifest and the release page stay as they were. The manifest
commit lands only after the platform passed its gates, because it is what downstream flakes lock.

### Attestation

- **The artifacts we build** get GitHub build provenance: `gh attestation verify <asset> --repo <owner>/<repo>`.
- **The Bun canary** is not built here, so no build provenance of ours could be honest about it. Instead the
  pin file is attested with a custom predicate (`.../attestation/bun-pin/v1`) that records the upstream URL,
  the etag and the hash of each archive the release was compiled with. The hash is what a downstream build
  actually enforces; the attestation records the claim.

Lean on the hash, not the attestation, for the canary: our signature says "these are the bytes our release
used", and only the pin's hash says which bytes those are.

## What each invocation means

| Invocation | Goes to | Why |
|---|---|---|
| `pi` (no args) | client, which spawns `host --mode rpc` | an interactive turn is the client's |
| `pi -p "..."` | **host**, unchanged | print mode produces text, not a screen; the client refuses a non-TTY |
| `pi --version` | **host** | the version is the host's, not the client's (verified: prints `1.5.0`) |
| `pi auth`, `login`, `update`, `mcp`, `config` | **host** | subcommands are host concerns |
| `pi --mode rpc` | **host** | another RPC client is already the client; the wrapper must not nest |
| `PI_TUI_CLIENT=... pi` | that binary | an explicit override, e.g. from a nix build |
| `PI_TUI_HOST=... pi` | that host | the fallback switch, without a rebuild |

The passthrough list is a `case` on `$1`; anything else reaches the client, which hands unknown arguments
to the host, so an unlisted subcommand still works.

## The host: upstream `bun build --compile --aot`

No patched engine and no fork. Bun's ahead-of-time compiler (`src/aot` in Bun, `Source/JavaScriptCore/aot/`
in oven-sh/WebKit) is reachable as `bun build --compile --aot`:

```sh
nix develop && aot-host          # == nix/aot-host.sh: pi's dist, then the compile
```

Four facts decide the shape of it, all measured:

- **Canary only.** Released Bun 1.4.5 (2026-11-19) has no `--aot` and no AOT strings in its binary; the
  canary has the full flag set (`--aot`, `--explain`, `--aot-harden`, `--aot-order`, `--aot-allow-code-from-disk`,
  `--compile-in-place`, `--obfuscate`). `nix/runtime.nix` therefore pins the canary archive **by hash**, not
  by the moving tag.
- **`--aot-allow-code-from-disk` is required.** Without it the executable refuses to load any extension
  (`Cannot load 'node:dns/promises': it isn't in this executable`); with it, magic-context, rlm and code-mode
  load from disk and the code-mode kernel mounts.
- **The output carries `/lib64/ld-linux-x86-64.so.2`** whatever Bun's own interpreter is, so a NixOS host
  needs `patchelf --set-interpreter`/`--set-rpath`; `aot-host` copies the runtime's own patched values.
- **Bun 1.5.0's `--aot` implies `--check`, and that type check reads pi's root `tsconfig.json`.** The
  wildcard `declare module "*.json"` in `packages/ai/src/providers/data-json.d.ts` then types every
  generated model catalog as `unknown`, and its `ModelGroups` constraint fails. pi's own build never sees
  it — every `tsconfig.build.json` excludes `src/**/*.d.ts` — but the root program the AOT check resolves
  pi's sources through does. `nix/pi-aot-tsconfig.patch` adds that one file to the root `exclude`;
  `nix/pi-local.nix` and `aot-release.sh` apply it, and `aot-host` does the same for a dev checkout (it
  refuses only when the patch is not beside it) rather than printing the same 273 type errors. It changes
  no runtime code.

**The executable and what it reads beside itself are one artifact.** pi's version is a run-time read of
`dirname(execPath)/package.json` (`packages/coding-agent/src/config.ts:417-607`), and a missing file is
swallowed: the binary prints `0.0.0` instead of failing. `package.json`, `theme/`, `assets/`,
`export-html/`, `docs/`, `examples/`, the photon wasm and the native prebuilts therefore stay in the
executable's own directory, and `aot-host` refuses to finish if `--version` disagrees with the sidecar it
staged. `PI_PACKAGE_DIR` is pi's own escape hatch for moving that directory; a compiled-in version would
need a pi patch, and the behavioural deltas this package takes (`nix/pi-channel.patch` in rpc mode and
`nix/pi-tool-bridge.patch` in the extension loader) do not touch that read, so the version stays a run-time
read. (`nix/pi-aot-tsconfig.patch` changes a type-check exclusion, not code.)

Measured on pi 1.6.0, same tree, warm `pi --version`:

| Host | executable | `pi --version` |
|---|---|---|
| `--aot --splitting` | 219 MB | 37-51 ms |
| `--bytecode` | 195 MB | 92-109 ms |

No training profile is used. The receiver that would record one is Bun's own `--aot-record-order` /
`--aot-order`, which is a later step, not a blocker.

## Compiling this checkout's extensions in (`aot-host --plugins`)

The host above compiles pi's own code only: every extension is then loaded from disk by jiti and runs in
`--aot`'s interpreter, which is the slow path. `--plugins` makes the extensions part of the module graph, so
the same `--aot` pass compiles them to machine code:

```sh
nix develop && aot-host --plugins            # nix/aot-host.sh --plugins
```

This repository splits its extensions by how they load, and the directories say which. `builtins/` holds the
sixteen the host compiles in; `packages/` holds what pi loads from disk, which is `magic-context` today (plus
`onnxruntime-node`, a helper rather than an extension). `package.json`'s `pi.extensions` names `packages/`
alone, so pi's own discovery already loads exactly the disk half — no `-ne`/`-e` allowlist, and no flags
shipped beside the host.

- **The list is `nix/aot-plugins.txt`**, one line per extension: `name<TAB>entry` relative to this checkout
  (`builtins/<name>/index.ts`).
- **The entry is generated.** `aot-host.sh` writes `<pi>/packages/coding-agent/.aot-plugins/entry.ts` — pi's
  own `main()`, with each extension as `{ name, builtin: true, replaceable: true, factory }`, the factory
  `await import()`-ing its entry through a **literal** relative specifier. Under `--splitting` each plugin is
  a chunk of its own, so one plugin's top-level code is one function; the compiler refuses a function over
  256 KB, and a plugin that large would need splitting further.
- **`builtin: true`** means `pi config` lists it and `-builtin:<name>` turns it off. **`replaceable: true`**
  means an installed copy of the same extension, loaded from disk, registers first and the compiled-in one steps
  aside — with both present, **both load** (measured: 16 disk copies cost 2,512 ms of interpreted jiti work on
  top of the image). That duplication is what the directories prevent: nothing installs `builtins/`, because
  `pi.extensions` does not name it.
- **`magic-context` is not in the list.** It is prebuilt from the vendored submodule and its bundle contains
  `import("@oh-my-pi/pi-tui/text/width")`-style host fallbacks, which stop the bundler at `Could not resolve`.
  It keeps loading from disk (`--aot-allow-code-from-disk`), at the 300-380 ms its module load costs.
- **Extension code must not read data files through `import.meta.url`.** In a compiled binary Bun rewrites
  `new URL("./x.txt", import.meta.url)` to a `/$bunfs/...` path and does **not** embed the file, so a
  `readFileSync` at module load throws and the extension is dropped (in RPC mode the run exits 1). `advisor`
  was the only one: its prompt is now a text import
  (`import PROMPT from "../prompts/advisor-system.txt" with { type: "text" }`), which Bun inlines under
  `--compile` and pi's jiti loader transforms when the extension is loaded from disk.

### Releasing it

`nix/aot-release.sh` compiles the extensions in **by default** for this platform's tarball (`--no-plugins`
builds a host without them, as before). Two things make that shippable:

- **`aot-host.sh` stages the sources inside the pi tree** when `--plugins` runs, and that is what puts a plugin
  on the host's own modules instead of a second pi. Bun resolves a bare specifier through the nearest
  `tsconfig.json`'s `paths` before any `node_modules`; left in place, an extension's `@earendil-works/pi-tui`
  resolves through its package's own `tsconfig.json` (no `paths`) to the locked devDependency — **pi 1.5.0**,
  a second `pi-coding-agent`, `pi-ai`, `pi-tui`, `pi-schema`, `pi-mcp`, `pi-codemode`, `pi-agent-core` and
  `pi-telemetry` with their own copies of the SDKs, inside the executable. Staged at
  `<pi>/packages/coding-agent/.aot-plugins/src/`, pi's `tsconfig.json` is an ancestor and its `paths` apply:
  the sources are copied without `node_modules` and without per-package `tsconfig*.json` (the nearest tsconfig
  must be the stage's own), each package's install tree is symlinked back in whole (so its other dependencies
  still resolve), and the stage's `tsconfig.json` is pi's `paths` table rewritten relative to it, with
  `@earendil-works/pi-coding-agent` pointed at `../dist/index.js` because pi reaches its own package by name
  and Bun resolves that self-reference to `dist/index.js`.
- **The tarball holds the executable and its assets, nothing more.** The sixteen are inside it; the disk half
  is whatever the machine installs from this repository (`pi install .` gives `magic-context` and its
  dependencies), which pi's discovery then loads. A released host therefore needs no argv of its own, and
  nothing on the build machine's paths.

Measured on pi 1.6.0, same tree:

| Build | executable | extension load (`PI_TIMING=1`) |
|---|---|---|
| extensions from disk, `--aot` | 219 MB | 2,512 ms for 16 |
| 15 compiled in, `--aot --splitting` | 275 MB | 52-92 ms for 15 (three runs; 41 ms on an idle probe build) |

Same JIT-off runtime, one 5,000,000-iteration loop in an extension body: **3.7 ms** compiled in,
**58.5 ms** loaded from disk. The loop and the load both show the interpreter being left behind, which is the
point of compiling extensions in; start-up itself is not measurably different (both hosts answer
`pi --version` in the same 250-350 ms range under load).

## The client's own startup budget

The startup check in `.scratch/tui-maki/acceptance.md`: client + host <= 250 ms with the bytecode host,
<= 100 ms with an AOT host, and the client's own share <= 60 ms. The client loads a theme file, a syntax
set and a `OnceLock`; the highlight bench measured 37-98 ms wall including process start.

## Verified, and not verified

**Verified**

- `nix build .#rpi`: `$out/bin` holds `rpi`, `pi-tui -> rpi`, and the `pi` wrapper.
- `nix develop`: `$PI_TUI_RUNTIME --version` is Bun 1.4.6 and its `--compile --help` lists `--aot`.
- `aot-host` in that shell: pi 1.6.0's `dist`, the AOT compile (2,333 modules, 4.8 s), assets staged, the
  interpreter patched — `results/pi/pi --version` prints `1.6.0`, and three runs took 36-55 ms.
- The link: `PI_TUI_HOST=results/pi/pi $out/bin/pi --version` printed `1.6.0` (wrapper → host), and
  `rpi --once` under a pty entered the alternate screen and painted frames against that AOT host.
- `bin/pi --replay ...` refuses a non-TTY with 0 bytes on stdout and one line on stderr; `bin/pi --help`
  prints pi's own help.
- The AOT executable on its own: `pi -ne --mode rpc` answers `get_state`.
- `aot-host --plugins`: 15 extensions compiled in (275 MB), `PI_TIMING=1` load 41 ms, `get_commands` answers
  with `/advisor`, `/btw`, `/rsi`, `/zg-*`, `/fff-*`, `/readonly`, `/ssh-grant`, and no load failures.
- The split, on a host built from `builtins/`: with an agent directory whose discovery is `magic-context` alone
  (the shape `pi.extensions` now describes), magic-context loads from disk (157 ms import, 46 ms factory) and
  the fifteen run from the image — `TOTAL: 226ms` — and a live turn in the kernel answers (`42 ok`).
- The release, end to end short of `nix build`: `aot-release.sh` (plugins on) produced
  `pi-aot-1.6.0-x86_64-linux.tar.gz` (98.6 MB); extracting it and running the `prebuilt.nix` wrapper by hand
  gave `--version` 1.6.0 and the fifteen builtins with no argv beyond the caller's.
- `advisor`'s text import loads three ways: `bun run`, a `--compile --aot` binary, and pi's jiti loader
  (verified with a throwaway extension under the built host). `@pydantic/monty`'s napi addon also loads in a
  `--aot` binary.
- A live turn on the `--plugins` host, `--mode rpc`, deepseek: the `python` tool ran `print(6*7)` and
  `await bash("echo from-shell")` inside one cell and answered `42 from-shell` — code-mode's kernel and
  tool-bridge's host functions, both compiled in. `ask_user_question` from inside a cell raised the host's
  `extension_ui_request` (`method: "select"`), so the contributor reaches the UI layer too.
  To run it, `PI_CODING_AGENT_DIR` must hold the provider's `models.json` as well as `auth.json`: this
  machine's `deepseek` provider is a LAN gateway (`models.json` names its `baseUrl`), and without it pi
  falls back to the public endpoint and the key is rejected with 401.
- The questionnaire, in pi's own window, through the client: `tools/harness/smoke_questionnaire.py` drives a
  cell's questions by keystrokes and reads the cell's own printed result, off the screen replayed through
  `tools/harness/vt100.py` rather than scraped from the stream (26/26). The set arrives in one
  `custom_request` (kind `questionnaire`) — the generic channel added to pi's rpc mode — and the client draws
  the tab per question, the options, `n` notes, the Submit review and `Ctrl+]` collapse. A question does not
  move the transcript: a forty-row answer is on screen, the window appears, and the row the answer held keeps
  its row — `LONG-ANSWER-10` stays on the row it had, where the pre-float client in `result-rpi` moved its
  marker 10 → 2. The window covers the rows it floats over rather than painting on top of them: a Paragraph
  writes only the cells its text reaches, so the client clears the rect and paints the window's background
  first, and the check reads that no transcript row shows under the window's top border. `←`/`→` walk the
  questions, an answered tab is marked, Space toggles a multi-select row, the review shows every answer, and a
  revision made after walking back is the one the cell returns. Either cancel key declines and carries the
  answers already given: `Esc` and `Ctrl-C`, which pi binds to `tui.select.cancel` alike and which the extension
  routes its window through.
  The walked dialogs remain for every other rpc client (the `select`/`input` path, with its
  `← Previous question` / `≡ All questions` rows and `Alt+←`), and it is the path a client takes when it
  cancels the kind.
- One copy of the host modules inside the executable: the plugin stage above. Measured on the module graph,
  `@earendil-works/*` modules from the extensions store went from **584** (all pi 1.5.0) to **0**, the graph
  from 5,497 to 3,433 modules, and the `--plugins` executable from 286 MB to 275 MB
  (`.scratch/tui-maki/results/host-module-dedupe.md`). `typebox` remains a duplicate: the extensions'
  store's 1.3.34 beside pi's own copy.

**Not verified, said plainly**

- A full interactive turn on a real terminal, with a model answering, through the wrapper.
- `nix build` inside `extensions/` (a git tree) with these files untracked: Nix only sees tracked files,
  so the files must be committed first. The build was verified from a copy outside git.
- A recorded startup profile (`--aot-record-order`); the numbers above are without one.
- `aarch64` and `darwin`: `nix/runtime.nix` pins the x86-64-linux archive only.
