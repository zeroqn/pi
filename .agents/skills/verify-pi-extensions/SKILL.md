---
name: verify-pi-extensions
description: Drive this repository's pi extensions the way a user does — the AOT pi host with the builtins compiled in, and the rpi client in front of it — and capture evidence. Use when verifying a change to builtins/, a code-mode contributor, a client gesture, or a claim in the README or an acceptance note.
---

# Verify pi extensions

The user-facing surface is a `pi` session: the AOT host (pi in `--mode rpc`, with this repository's
sixteen `builtins/` compiled in) behind the `rpi` client. What a user touches is the transcript and the
cells the model runs, so a proof is either **a cell's own output** (headless, deterministic) or **the
screen the client paints** (a pty). Both run against a real host and a real kernel; nothing here proves a
claim by a unit test or by reading source.

This skill lives in the repository it verifies. A session only discovers it when it starts inside
`extensions/` (or below it), and pi asks for project trust the first time.

## Launch

Everything runs from inside the dev shell; `just`, the canary Bun the host build needs, node and cargo
live only there.

```sh
cd tui
nix develop          # prints its own preamble: read it
just pi-dev          # the tree-lane host  -> results/pi/pi    (this checkout's builtins, the pi checkout's version)
just rpi-dev         # the dev client      -> target/release/rpi
```

On entry the shell prints a table worth reading: which `pi` it installed, where the tree lane writes,
where `rpi-dev` is, the `MONTY_BIN` it pins, and what `PI_TUI_HOST` is. That table is the launch's own
doctor; the points below are what it cannot tell you.

- **Three hosts exist, and a result belongs to the one it came from.**

  | host | built by | what a result from it proves |
  | --- | --- | --- |
  | `tui/results/pi/pi` | `just pi-dev` (`nix/aot-host.sh --plugins`) from the pi checkout at `/workspace/pi/pi` | an edit under `builtins/` reaches it after that one command |
  | `.#pi` — `pi` and `pi-dev` on the dev shell's `PATH` | `nix build .#pi` from the flake's pinned `pi-src` | the same builtins on pi's *pinned* version, not the checkout's |
  | `pi` on `PATH` outside the shell | the installed layer's release artifact | what shipped; it never carries a working-tree edit |

  Default to `tui/results/pi/pi`: `tools/cell.py` picks it, and `tools/doctor.py` names it.
- **`PI_TUI_HOST` is inherited, not owned by the shell.** The client probes spawn `$PI_TUI_HOST` when no
  `--host` is given, and an inherited value can name a store binary — a different pi from the one the
  shell installed. Pass `--host` with an absolute path, or export `PI_TUI_HOST` yourself, before you
  believe a client result.
- **Ready** means two things, in this order: `tools/doctor.py` exits 0, then one cell passes
  (`tools/cell.py --cell-file …/fixtures/hello.py --marker "MARKER hello" --marker MARKER-bash`). A host
  that answers `--version` can still have no kernel: the monty worker is what starts it, and the shell
  pins its own worker while a run's environment may carry a different one.
- **There is no server to keep alive.** Each drive starts its own host and ends it: the cell driver
  closes the host's stdin and waits for it to exit; the pty probes kill the child they forked.
- **Isolation is part of launch.** Every run gets its own throwaway `PI_CODING_AGENT_DIR`, its own
  throwaway working directory, a fake model on a free port, and `PI_OFFLINE=1`. No run reads or writes
  `~/.pi`, and no run needs a provider key or the network.
- **Discovery.** This skill is a project skill under `.agents/skills/`, so a session must start inside
  `extensions/` (or below it), and pi asks for project trust the first time. `hasTrustRequiringProjectResources` is what makes `.agents/skills` need trust at all; a run against a throwaway agent directory
  proves discovery only when that directory's `trust.json` trusts the repository.

## Doctor

One read-only check that answers "is this instance worth driving?":

```sh
python3 .agents/skills/verify-pi-extensions/tools/doctor.py
python3 .agents/skills/verify-pi-extensions/tools/doctor.py --host tui/result-pi/bin/pi
```

It prints PASS/FAIL/WARN per line and exits 1 on any FAIL. What each line means:

| line | a WARN or FAIL means |
| --- | --- |
| host binary | neither `tui/results/pi/pi` nor `tui/result-pi/bin/pi` exists and there is no `pi` on PATH |
| host carries this repository's builtins | a stock pi: it has no `python` tool, so pass `--host` or run `just pi-dev` |
| host is newer than its sources | WARN: a non-test `builtins/` source or `tui/nix/aot-plugins.txt` is newer than the host, so run `just pi-dev` before believing a result |
| client for the visual features | WARN: no `rpi` — the pty features are unavailable, the cell features are not |
| monty worker for the kernel | `MONTY_BIN` unset or missing: the shell's pinned kernel worker is unavailable; a set-but-missing or mismatched worker makes preflight report the kernel is not running |
| `zg` for the zvec features | WARN: `zvec_grep_search` will build no index |
| this skill is discovered from here | WARN: the session did not start inside `extensions/`, so pi never sees the project skill |
| evidence directory is writable | `.scratch/verify` cannot be created |

## Drive

**Cells — the deterministic lane.** `tools/cell.py` starts a fake model that answers the prompt with one
`python` tool call carrying exactly the source given, runs the host in `--mode rpc`, and reads the
tool's result out of the event stream:

```sh
python3 .agents/skills/verify-pi-extensions/tools/cell.py \
    --cell-file .agents/skills/verify-pi-extensions/fixtures/hello.py \
    --marker "MARKER hello" --marker MARKER-bash --name hello
```

Write each cell as a file (`--cell-file`, repeatable, one prompt each) — it is Python source with real
newlines. `--host-arg` passes one host argument through (`--host-arg=--readonly`,
`--host-arg=--skill --host-arg=<abs dir>`). `--host` chooses the binary, `--timeout` bounds one prompt.
The exit status is 0 only when every prompt ran exactly one `python` call, none returned `isError`, and
every marker was printed.

**The client — the screen lane.** The client draws the window, the composer and the pickers; it is
driven through a pty by the probes that already live in `tui/tools/harness/`. Each is a standalone script that
starts a fake model, a throwaway agent directory, and the client, then reads the VT100 grid:

| probe | proves |
| --- | --- |
| `smoke_host.py` | the client handshake: it spawns the host and renders the model's answer |
| `smoke_questionnaire.py` | a cell's `ask_user_question` window: tabs, walk, notes, both cancel chords |
| `smoke_tree.py` | `Esc Esc` / `/tree`: the client's picker, pi's `navigateTree`, the refetched branch |
| `smoke_advisor.py` | `/advisor`'s fallback picker, answered through the client |
| `smoke_dialogs.py`, `mention_probe.py`, `smoke_config_reload.py`, `omission_probe.py` | dialogs, the `@` list, a config edit on screen, a retried attempt |
| `coverage.py` | the client shows what pi's own TUI shows, per scenario, against a gold file |

```sh
python3 tui/tools/harness/smoke_questionnaire.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi
```

`smoke_host.py` and `smoke_questionnaire.py` passed against the tree host on 2026-12-14; the other
probes in the table were not re-run that day, so treat them as entry points, not as proof.

**Both paths must be absolute.** The pty child changes into a fixture directory before `exec`, so
`tui/result-rpi/bin/rpi` becomes a relative path from there and the probe fails with "could not start
the host … No such file or directory".

## Evidence

`tools/cell.py` writes one directory per run into `.scratch/verify/<stamp>-<name>/` (gitignored):

| file | what it holds |
| --- | --- |
| `evidence.md` | the verdict, the host, its version and the repository revision (with `+dirty`), the monty worker, the checks table, the cell, the cell's output |
| `cell-out.txt` | the `python` tool's result text, verbatim |
| `events.jsonl` | every RPC record the host emitted, so a claim can be re-read |
| `sessions/` | the session files the host wrote before the throwaway agent directory was removed |
| `host-stderr.txt`, `model-stderr.txt`, `prompts.txt` | diagnostics, and exactly what was asked |

A pty probe leaves no file behind: it prints one `ok` line per screen fact and the grid a failure saw.
Redirect its stdout into the evidence directory (`… > .scratch/verify/<stamp>-<probe>/probe.txt`), so a
client claim has an artifact too.

The proof standards:

- **Exercise the real user path.** A cell reaches the kernel through the `python` tool; a window proves
  itself through the pty. Never a setter, a test-only endpoint, or a source read.
- **Capture the action and the state.** A cell's output appears *in the transcript*; the client's screen
  is the VT100 grid, not a stripped byte stream, because the client paints diffs.
- **The marker is the assertion, and the cell prints it.** A marker that the fake model writes instead
  proves nothing; a marker in `cell-out.txt` came from the kernel.
- **A refusal is read from the refusal.** `readonly.py` passes only when a `PermissionError` reached the
  cell — not when a write silently did nothing.
- **Name the binary and the revision.** A result from `results/pi/pi` is a result from the working tree;
  the same cell against `pi` on `PATH` proves only what shipped. `evidence.md` records both, plus `+dirty`
  when the tree had uncommitted changes when the run happened.
- **A skipped entry point is not a pass.** Report the command and the unmet precondition instead.

## Cleanup

Every run removes what it created: the fake model is terminated, the host's stdin is closed and it is
waited on, the throwaway agent directory and working directory are deleted, and each pty probe kills
only the child it forked. Nothing is left listening, and no session file is written under `~/.pi`.

- Kill a hung probe by the pid you started. `pkill -f rpi` or `pkill -f pi` kills the user's own
  session.
- Cleanup removes instances and scratch state, never evidence. `.scratch/verify/` survives, so a claim
  can be re-read after the processes are gone.

## Helpers

| helper | invocation |
| --- | --- |
| `tools/cell.py` | the cell lane above; `--help` lists every flag |
| `tools/fake_model_cell.py` | started by `cell.py`, never by hand: an OpenAI-compatible server that answers `CELL:<source>` with one `python` call |
| `tools/doctor.py` | the readiness table above; `--host` to check a different binary |
| `fixtures/hello.py` | the smoke cell: arithmetic and a `bash` host function |
| `fixtures/readonly.py` | the read-only refusal: a write that must raise `PermissionError` |
| `fixtures/delegation.py` | a child spawned, waited for, and printed |
| `fixtures/skills.py` | the skill call form: `skills()` and `skill(name)` |
| `fixtures/skill/SKILL.md` | the skill `skills.py` loads; pass it with `--host-arg=--skill --host-arg=<abs path to fixtures/skill>` |

The feature map beside this file is the maintained verification source: `features/README.md` indexes it,
and a proof that drives one convenient entry point is incomplete when the map lists others.
