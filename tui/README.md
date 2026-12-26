# extensions/tui — the Rust client (work in progress)

A wayfinder effort, not a finished thing. Two maps describe the tree: `.scratch/tui-maki/map.md` (the
maki carry, and the bar in `.scratch/tui-maki/acceptance.md`) and `.scratch/tui-rust-v2/map.md` (the
daily-driver features built on that carry). v1's map, `.scratch/tui-rust/map.md`, is superseded: its
self-rendered `crates/pi-tui` is deleted.

The client renders pi's transcript itself and drives pi as a headless host over `pi --mode rpc`. **pi is
not patched** — no fork, no per-release delta to re-port. `examples/` is retired as a patch harness;
this package builds the client and AOT-compiles a stock pi behind it (`nix develop && aot-host`).

## What exists

| Path | What it is |
|---|---|
| `crates/pi-rpc` | the wire: the event inventory (hand-written, from pi 1.5.0's types), validation, JSONL framing. `cargo test` here is the drift detector. |
| `crates/pi-client` | the client, `rpi`: maki's carried widget layer renders the transcript and the furniture (`pi-markdown`, `pi-highlight`), the driver holds the host's state, and the composer sits above the session footer (cwd, tokens, context budget, cost, model). It draws its chrome before the host answers, mirrors pi's transcript into its own store, and spawns or replays the host. |
| `tools/harness/` | the measurement harness (Pi-Bolt's `bench/` subset), `record_corpus.py` (records the RPC corpus), `echo_probe.py` (echo latency from outside the client), `smoke_host.py` (end-to-end against a real host), `smoke_questionnaire.py` (a cell's `ask_user_question` dialogs, answered through the client), `mention_probe.py` (the `@`-mention list over a live host, read through `vt100.Screen`). |
| `nix/onnxruntime-shim/` | the `libonnxrtabi24.so.1` ABI shim Magic Context's native embeddings are loaded through, built against this flake's `onnxruntime` (ported from `shell/onnxruntime-shim/`); `nix/onnxruntime-check.sh` is its gate. |

Layout for a machine where `pi` is the client: `bin/pi` (wrapper), `bin/rpi` (the client),
`bin/pi-host` (the host). See `docs/packaging.md` and `nix/package.nix`.

`flake.nix` builds both programs, and gives the shell that builds the host. Two lanes, and each program has
one command in each:

**The nix lane** — what a release carries, compiled by nix into the store, from any directory:

```sh
just rpi                   # nix build .#rpi    -> ./result-rpi/bin/rpi
just pi                    # nix build .#pi     -> ./result-pi/bin/pi, the builtins compiled in
nix run .#rpi               # build, then run the client from the store
```

`.#pi` compiles the `pi-src` input (upstream pi, pinned in `flake.lock`) with this repository's extensions
compiled in. A working pi checkout is one override:

```sh
nix build .#pi --override-input pi-src path:/workspace/pi/pi
```

**The dev lane** — the fast loop, in this directory:

```sh
nix develop                # rust, node 22, nix/runtime.nix's Bun (the one with --aot), and the shell's `.#pi`
nix develop .#client       # client only: rust, cargo and `tui-release` — no AOT host and no Bun pin
just pi-dev                # the pi-checkout lane: nix/aot-host.sh --plugins -> results/pi/pi
just rpi-dev               # cargo build --release -p pi-client -> target/release/rpi
./target/release/rpi       # the dev client, driving the shell's `.#pi` — PI_TUI_HOST names it
```

`just` alone builds both nix-lane artifacts (`rpi`, then `pi`). Outside the shell a recipe re-enters
it with `nix develop --command`.

`tui-release.yml` runs its tests and `tui-release` in `nix develop .#client`, which omits the host and its
Bun pin, so a client release cannot fail on a stale Bun. `nix develop` is the full shell with the host.

The shell names one host and one command:

| name | runs | built by |
|---|---|---|
| `pi`, `pi-dev` | `.#pi`: the pinned pi (1.12.0) with `nix/pi-channel.patch` and `nix/aot-plugins.txt`'s builtins compiled in | the shell's own realisation of `.#pi` |
| `rpi-dev` | `target/release/rpi`, driving `.#pi` (`PI_TUI_HOST`) | `just rpi-dev` |

So `pi --version` and `pi-dev --version` answer the pinned release, whatever `pi` the caller has on
PATH, and `pi` is the same host a client drives.

Entering this shell realises `.#pi` and nothing else: an AOT compile of the extensions, no Rust and no
npm, made only when that derivation has no store path yet — `builtins/`, the plugin list or this tree's
nix files changed (measured 2026-12-13: 1 m 31 s from cold, an instant cache hit beside it; about 10 s
of a plain entry is nixpkgs' `onnxruntime`, which the embedding shim pulls in). `.#rpi` is *not* installed:
a cold Rust compile of the client per source edit was ~40 minutes (measured 2026-12-07), and a nix build
reaches no compiler cache — its sandbox holds the store and `/build` alone, so kache's directory and its
daemon are absent. `just rpi` and `just pi` still build both into `./result-*` when asked.

`rpi-dev` and `pi-dev` take the tree from `PI_TUI_TREE`, resolved once by the shell hook at entry
(`nix/tui-tree.sh` looks up for `extensions/tui/flake.nix` from the caller's `$PWD` and its six parents,
and prints an absolute path). A nix evaluation cannot name the checkout itself — a flake's `self` is its
store copy — so the hook is where it becomes known. Nothing reads `$PWD` afterwards: both commands work
from any directory in the shell, and each names the `just` recipe that builds what it cannot find.

A session started with the binary by path (`./target/release/rpi`) drives the same host: the hook points
`PI_TUI_HOST` at `.#pi`, so a client started by path and a client started through `rpi-dev` drive one
installation. It is an interactive terminal client, so
scripted callers go through a shell of their own — `nix develop --command bash -c './target/release/rpi
…'`. Plain
`nix develop --command ./target/release/rpi …` runs the client as nix's own child process, where its
terminal reader gets no usable input and it exits after its first frame.

The shell host `.#pi` and the checkout host `results/pi/pi` compile the builtins in `nix/aot-plugins.txt`.
`pi-prebuilt` carries the builtins from the release that `nix/manifest.nix` selects. A new build revision
can update them without changing `pi --version`.

The shell also exports what Magic Context's local embeddings need — `LD_LIBRARY_PATH` carrying the shim and
`ONNXRUNTIME_LIB_PATH` naming the nixpkgs ONNX Runtime it forwards to — and `.#pi-prebuilt`'s `bin/pi` exports
both itself, so installing the host installs the shim with it.

It pins `MONTY_BIN` for the other half of code mode: `builtin:code-mode`'s `python` tool spawns that worker
for every cell, so `nix/monty.nix` carries the published 1.7.0 release (protocol 7-9, which serves the
extensions' 1.6.0 client) instead of leaving the pair to whatever is on `PATH`. The value is set, and an
inherited one is reported and replaced, because a worker and its client reject each other over a protocol
version: `nix develop -c MONTY_BIN=… rpi-dev` runs a different worker for one command. Both are `x86_64-linux` only, because the
binding they load is vendored for `linux/x64` alone (`packages/onnxruntime-node`).
`onnxruntime-check --host $PI_TUI_OUT/pi` proves the seam end to end: a 384-dimension embedding from the
plugin's own chunk, on the shell's Bun and inside the host's own process.

Released builds skip all of that: `packages.pi-prebuilt` and `packages.bun-aot` come from the agent's stream
(`nix/manifest.nix`, tag `pi-v<pi version>` or `pi-v<pi version>-r<N>`). `packages.rpi-prebuilt` comes
from the client's own stream (`nix/manifest-tui.nix`, tag `tui-v<client version>`). `nix/bun-pin.nix`
pins the Bun canary the host is compiled with. See `docs/packaging.md`.

```sh
cargo build --release                             # -> target/release/rpi, this directory
./tools/harness/smoke_host.py --binary target/release/rpi   # the client drives a live `pi --mode rpc`
./tools/harness/echo_probe.py --binary target/release/rpi \
  --replay ../../.scratch/tui-rust/fixtures/code.jsonl --pace-ms 2 --repeat 200 --keys 200 \
  --stats /tmp/stats.json
```

Every harness takes `--binary`, and it is the client you built — `target/release/rpi`, or a store build
when you are checking a released one. Nothing has to be copied or found by hand.

## The corpus

```sh
cd tools/harness
python3 record_corpus.py --pi pi --out ../../../../.scratch/tui-rust/fixtures
cd ../.. && cargo test
```

Five fixtures — `text`, `code`, `tool`, `compact`, `dialog` — are the raw stdout of `pi --mode rpc`,
one JSON object per line. Never edit them by hand: re-record. `cargo test` fails on any event type,
field or assistant delta that the inventory does not know, which is how a pi upgrade announces itself.

## Rules an agent must know

`AGENTS.md` in this directory carries the one that bites: a session is two files, each fact has one
authority, and the client's copy of the conversation is a mirror of pi's — never a second decider.

## Why the recorder is Python and the wire is Rust

The recorder is scaffolding for a data artifact: it needs process control, a scripted model and a
throwaway home, all of which the harness already has, and it must be re-runnable without a build.
`crates/pi-rpc` is what ships inside the client, so it holds only what the client uses — the inventory,
validation and framing — and its tests are the ones that must keep passing.
