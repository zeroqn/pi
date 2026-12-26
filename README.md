# pi-extensions

My personal [pi](https://github.com/earendil-works/pi-coding-agent) extensions. Mostly mine;
two are forks, and one is vendored from upstream.

| Extension | |
| --- | --- |
| [`code-mode`](builtins/code-mode) | The Python kernel; one tool replaces pi's tool surface. |
| [`rlm`](builtins/rlm) | Delegation (children) and the agent-side seams, inside that kernel. |
| [`host-bridge`](builtins/host-bridge) | The composition root: the one client of code mode's registry, and what asks each contributor for a session. |
| [`skill-bridge`](builtins/skill-bridge) | pi's own skills, and a provider store's, on a code-mode surface — one block, one call form. |
| [`rsi`](builtins/rsi) | Background loop learns reusable skills from sessions and maintains them. |
| [`web-access`](builtins/web-access) | `web_search`/`fetch_content` host functions for the kernel, plus the untrusted-web-content guard. |
| [`zvec-grep`](builtins/zvec-grep) | `zvec_grep_search`/`zvec_grep_rg` host functions for the kernel, plus the `/zg-*` index commands. |
| [`fff-search`](builtins/fff-search) | [FFF](https://github.com/dmtrKovalenko/fff)'s index behind a cell's `grep`/`find`, when a cell asks for it (`fuzzy=True`). |
| [`advisor`](builtins/advisor) | `advisor()` in a cell: escalate to a stronger reviewer model, ported from rpiv-advisor. `/advisor` picks the model. |
| [`btw`](builtins/btw) | `btw(question)` in a cell: this session's side thread, ported from @narumitw/pi-btw. Nothing it says enters the main conversation. |
| [`ask-user-question`](builtins/ask-user-question) | `ask_user_question()` in a cell: the questionnaire, ported from rpiv-ask-user-question. Root sessions only. |
| [`tool-bridge`](builtins/tool-bridge) | Another extension's published pi tools, callable from inside a cell as `await tool(...)`. |
| [`tree-nav`](builtins/tree-nav) | pi's in-session tree navigation (`/tree`'s leaf move) as one command an RPC client can invoke, so a client that draws the tree is not blind to it. Not a code-mode contributor. |
| [`readonly-mode`](builtins/readonly-mode) | Query-only mode: removes writer tools, gates bash, injects a prompt. |
| [`mcp-lazy`](builtins/mcp-lazy) | Replaces pi's MCP extension: a server connects only when a cell names one of its tools. |
| [`live-compact`](packages/live-compact) | Vendored. [pi-live-compact](https://github.com/MerkyorLynn/pi-live-compact)'s live context compaction, loaded from disk — see below. |
| [`magic-context`](packages/magic-context) | Forked. Cross-session memory and context management for pi. **Prebuilt, and the one loaded from disk** — see below. |
| [`pi-fff`](builtins/pi-fff) | Forked. [FFF](https://github.com/dmtrKovalenko/fff)'s indexed search, with the finder published for a cell's `grep`/`find`. **Prebuilt, compiled in** — see below. |

Thirteen of them compose into one code-mode runtime, and `tree-nav` stands alone. `code-mode` owns the kernel and the `python` tool, and
`host-bridge` is the composition root — the one client of code-mode's registry, and what asks each
contributor for a session. `rlm`, `skill-bridge`, `tool-bridge`, `web-access`, `zvec-grep`, `advisor`, `btw`,
`ask-user-question` and `fff-search` register with it, a contract rather than an import, and each *contributes* the host
functions, prelude lines and sentences it is responsible for; `readonly-mode` registers to contribute the
policy that governs a cell; `rsi` reaches the same client only to hold a kernel handle, and contributes
nothing. `tool-bridge` also carries the reconciler that keeps pi's active set to the tools a cell cannot
stand in for, and `mcp-lazy` registers for `childFactories` alone — it adds nothing to the kernel's
surface; its registration is what gives a spawned child the same lazy MCP loader a root session has.
Uninstall any contributor and the kernel still runs, with fewer names in it; uninstall
`code-mode` and the others say so instead of half-working. The other three — `magic-context`, `live-compact` and `pi-fff` —
are independent: they are vendored from somebody else's package, and one of them (`pi-fff`) is a *supplier*
rather than a contributor, publishing the finder another package turns into a cell's engine.

## `builtins/` and `packages/`

The two directories are the split between compiled and loaded, and nothing else:

- **`builtins/`** holds the eighteen extensions the AOT host compiles into its executable. Their names are
  `builtin:<name>` inside that host, `-builtin:<name>` disables one, and they cost no module load at start.
  They are **not** in `pi.extensions`, so a stock `pi` does not see them at all: this repository's
  extensions are supported on the AOT host, which is what `tui/` builds.
- **`packages/`** holds what pi loads from disk. Today that is `magic-context` (a prebuilt bundle that
  cannot be compiled in — see below), `live-compact`, `pstack`, and `onnxruntime-node`, a helper that is
  not an extension. `pi.extensions` names these, so discovery finds them.

Adding an extension to `builtins/` means adding it to `tui/nix/aot-plugins.txt` too; keeping one in
`packages/` means adding it to `pi.extensions`. An extension in `builtins/` that is also installed as a
package loads from disk as well (pi lets the disk copy replace the builtin), which is the duplication this
layout exists to avoid.

**One transition, once:** an already-installed git copy keeps the manifest it was installed with. A machine
that installed this repository before the split still lists all sixteen, so reinstall it after the push
(`pi update`, or remove and `pi install git:github.com/zeroqn/pi`) — otherwise the AOT host loads the
fifteen from disk in addition to its own copies.

## Setup

```bash
git clone --recurse-submodules https://github.com/zeroqn/pi.git
cd pi && bun install && bun run check
```

One thing no package manager can supply:

```bash
export MONTY_BIN=/path/to/monty/bin/monty           # code-mode's worker
```

- `MONTY_BIN` — code-mode's [monty](https://github.com/pydantic/monty) worker is a native binary,
  not the npm dependency of the same name. Without it the kernel cannot start.
- `zvec-grep` needs the `zg` CLI on `PATH` (or `ZVEC_GREP_BIN` pointing at it).

`bun run test` (or `bun run check`) is the test command — it gives each package its own working
directory, which they need: their `mock.module` fakes are process-global. A bare `bun test` at this
root is a different thing, and not a safe one: it collects every `*.test.*` under the working
directory, which includes `vendor/magic-context`'s suite, and a nested `bunfig.toml` is never read
from above, so those tests would run without the preload that keeps them off the live database.
`bunfig.toml` scopes a stray bare run to `packages/` and `builtins/`.

Installation is for the disk-loaded part only. `pi install .` from this repository's root installs
`magic-context`, `live-compact` and `pstack`, the extensions `pi.extensions` names; the eighteen in
`builtins/` are compiled into the AOT host instead (`tui/nix/aot-plugins.txt`), so there is nothing for
pi to install:

```bash
pi install .                   # this repo's root: disk-loaded extensions, plus their dependencies
```

## Vendored sources

### live-compact

`packages/live-compact/` is a vendored tree imported from
[MerkyorLynn/pi-live-compact](https://github.com/MerkyorLynn/pi-live-compact), upstream `main` (v0.3.2).
Sync with Git's subtree merge, which preserves the local edits:

```bash
git fetch https://github.com/MerkyorLynn/pi-live-compact.git main
git merge -Xsubtree=packages/live-compact --squash FETCH_HEAD
```

Local changes: `index.js` re-exports the upstream entry and both manifests point to it, so `pi config`
names the extension `live-compact/index.js`; `src/telemetry.mjs` imports `../package.json` as a JSON
module instead of reading it from `import.meta.url`; the peer range for
`@earendil-works/pi-coding-agent` is `*` so the workspace reuses the host copy rather than resolving a
second install; `PI_LIVE_COMPACT_RECALL` is opt-out (registered by default, disabled with `0`/`false`/`off`);
and `src/extension.js` publishes the tools it registers (`live_compact_context` and, unless opted out,
`live_compact_recall`) into tool-bridge's `pi-tool-bridge:owners` slot under slot key
`pi-live-compact` / owner `live-compact`, with bridged folds committing at `turn_end` against the outer
cell tool call id. `packages/live-compact/test/live-smoke.mjs` (`npm run smoke` in the package) boots a
real `pi` host with code-mode and tool-bridge and drives a scripted model through one monty cell that
lists and calls both tools. It is shipped from disk for now, not compiled in.

### magic-context

`vendor/magic-context` is a submodule of
[zeroqn/magic-context](https://github.com/zeroqn/magic-context), branch `pi-agents` —
[cortexkit/magic-context](https://github.com/cortexkit/magic-context) plus five commits. The
important one publishes the process-global registry rlm's child shim binds to. Rebase onto
upstream with:

```bash
git -C vendor/magic-context fetch upstream master
git -C vendor/magic-context rebase FETCH_HEAD
```

**`packages/magic-context/` is generated from it.** A git install never initialises submodules, so
the built plugin has to live somewhere git actually delivers — CI
([`.github/workflows/magic-context.yml`](.github/workflows/magic-context.yml)) rebuilds it from the
submodule and commits the result. Do not edit it by hand. It is not installable on its own: the fork
ships source, not a build.

### pi-fff

`vendor/fff` is a submodule of [zeroqn/fff](https://github.com/zeroqn/fff), branch `pi` —
[dmtrKovalenko/fff](https://github.com/dmtrKovalenko/fff) plus two commits: one publishes the process-global
finder slot (`Symbol.for("pi-fff:finder")`) that another package turns into a code-mode session's search
engine, and one adds the `engine-only` mode that registers no pi tool at all. Rebase onto upstream with:

```bash
git -C vendor/fff fetch upstream main
git -C vendor/fff rebase FETCH_HEAD
```

**`builtins/pi-fff/` is generated from it**, by
[`.github/workflows/fff.yml`](.github/workflows/fff.yml), for the same reason magic-context's is: a git
install never initialises submodules. The build is one `bun build` bundle with the native SDK left
external, and the workflow refuses to commit a bundle that does not carry the finder slot. Its `version`
is upstream's own rule for a commit that is not a release tag — the patch in `crates/fff-core/Cargo.toml`
bumped, plus the commit, e.g. `0.11.1-nightly.2c45bec` — because a fork carries no tags. Do not edit the
directory by hand.

## Licence

MIT. The submodule carries upstream's own MIT licence and copyright.

The package READMEs and source headers reference a private working tree (`.scratch/`, ticket
numbers); it is not public.
