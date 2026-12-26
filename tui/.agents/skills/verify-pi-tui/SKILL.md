---
name: verify-pi-tui
description: Drive the Rust pi client (rpi) and the AOT pi host it spawns over `pi --mode rpc`, the way a user does through a pty — transcript, composer mentions, session tree, session picker, questionnaire and extension dialogs, and config reload — and capture evidence. Use when verifying a change under extensions/tui or a claim in its README or acceptance notes.
---

# Verify pi-tui

The user-facing surface is a terminal session: the `rpi` client renders pi's transcript and furniture,
and drives `pi --mode rpc` as a headless host. A proof is the VT100 grid the client painted or the
probe's own `ok`/`PASS` lines, against a real host and a fake local model. A source read or a unit test
does not prove the surface.

This skill lives in the project it verifies: `extensions/tui/.agents/skills/verify-pi-tui`. A pi
session discovers it when it starts inside `extensions/tui/` (or below it); pi asks for project trust the
first time.

## Launch

Run from `extensions/tui`, inside the dev shell. The shell sets `MONTY_BIN`, `PI_TUI_HOST`, and the PATH
`pi` (`.#pi`), and provides `just` and cargo.

```sh
cd /workspace/pi/extensions/tui
nix develop          # read the preamble it prints
just rpi-dev         # client: target/release/rpi
just pi-dev          # host:   results/pi/pi  (the pi checkout with builtins compiled in)
```

Released artifacts need no build: `result-rpi/bin/rpi` and `result-pi/bin/pi`. A result from
`target/release/rpi` or `results/pi/pi` is a working-tree result; a result from `result-rpi`/`result-pi`
is what shipped, not a working-tree edit.

- **Three host binaries exist, and a result belongs to the one it came from.**

  | host | built by | what a result from it proves |
  | --- | --- | --- |
  | `results/pi/pi` | `just pi-dev` (`nix/aot-host.sh --plugins`) from the pi checkout at `/workspace/pi/pi` | the tree's builtins on the checkout's pi version |
  | `.#pi` — `pi`, `pi-dev`, and `PI_TUI_HOST` in the dev shell | entering the shell / `nix build .#pi` | the same builtins on the pinned pi 1.12.0 |
  | `pi` on `PATH` outside the shell | the installed layer's release artifact | what shipped; it carries no working-tree edit |

  Default to `results/pi/pi`, and pass `--host` with an absolute path. Probes that have no `--host` call
  `pi` on PATH: inside the dev shell that is `.#pi`; outside it is whatever `pi` the caller has.
- **`results/pi/pi` is the unwrapped checkout host and reads its package from `PI_PACKAGE_DIR`.** Inside
  the dev shell that variable points at `results/pi` (the checkout's pi 1.6.0). An inherited
  `PI_PACKAGE_DIR` from outside the shell can make the same binary report another release's version and
  load another package's assets. Run inside the shell, or export
  `PI_PACKAGE_DIR=/workspace/pi/extensions/tui/results/pi`.
- **Ready** means `doctor.py` exits 0, then one smoke probe passes (`smoke_host.py` prints `ok`). A host
  that answers `--version` can still lack builtins or a kernel.
- **Scripted callers need a pty.** The probes spawn the client in a pty themselves. Do not run
  `nix develop --command ./target/release/rpi …` directly: nix's child gets no usable terminal input and
  the client exits after its first frame. Enter `nix develop` and run the probe there, or use
  `nix develop --command bash -c '…'` around the probe.
- **Isolation is part of launch.** Every probe starts its own fake OpenAI-compatible model on a free port
  and its own throwaway `PI_CODING_AGENT_DIR`, `XDG_STATE_HOME` and working directory (the shared
  `harness.pi_env` sets both agent and client state dirs). No run needs a provider key or the network, and
  no run touches `~/.pi` or `~/.local/state/pi`.
- **There is no server to keep alive.** Each probe starts the client/host it drives and ends it. Kill a
  hung probe by the pid you started, never `pkill -f rpi` or `pkill -f pi`, which kills the user's own
  session.

## Doctor

One read-only check that answers "is this instance worth driving?":

```sh
python3 .agents/skills/verify-pi-tui/tools/doctor.py
python3 .agents/skills/verify-pi-tui/tools/doctor.py --client result-rpi/bin/rpi --host result-pi/bin/pi
```

It prints `PASS`/`WARN`/`FAIL` per line and exits 1 on any `FAIL`. What each line means:

| line | a `WARN` or `FAIL` means |
| --- | --- |
| tui workspace | the command did not run from `extensions/tui/` |
| client binary / answers `--version` | no `target/release/rpi`, no `result-rpi/bin/rpi`, and no `rpi` on PATH, or it does not answer |
| client is newer than its sources | WARN: a Rust source or Cargo file is newer than the client; rebuild with `just rpi-dev` |
| host binary / answers `--version` | no `results/pi/pi`, no `result-pi/bin/pi`, and no `pi` on PATH |
| PI_PACKAGE_DIR for the checkout host | WARN: the unwrapped `results/pi/pi` would read another package; enter `nix develop` or set `PI_PACKAGE_DIR` to `results/pi` |
| host carries this repository's builtins | WARN: a stock pi lacks code-mode and ask-user-question; use the tree or shell host for the questionnaire, or rebuild with `just pi-dev` |
| host is newer than its sources | WARN: a non-test `builtins/` source or `tui/nix/aot-plugins.txt` is newer than the host; run `just pi-dev` |
| harness probes exist | a mapped probe file is missing from `tools/harness/` |
| python3 for the probes / monty worker for the kernel | the probes cannot start, or the cell questionnaire cannot run; enter `nix develop` for the pinned worker |
| zg for host startup | WARN: host extension startup may stall while looking for `zg` |
| pi on PATH for probes without `--host` | WARN: probes that hardcode `pi` will fail; enter `nix develop` or put `results/pi` first on PATH |
| this skill is discovered from here | WARN: the session did not start inside `extensions/tui/`, so pi never sees the project skill |
| evidence directory is writable | `.scratch/verify-tui` cannot be created |

## Drive

The harness is `tools/harness/`. Each probe starts its own model, throwaway home and working directory,
drives the client through a pty, and prints one `ok` or `PASS` line per screen fact. Pass `--binary` and
`--host` as absolute paths: the pty child changes into a fixture directory before `exec`, so a relative
path fails with `No such file or directory`. Probes that accept `--host` append `--mode rpc`.

```sh
python3 tools/harness/smoke_host.py \
  --binary /workspace/pi/extensions/tui/target/release/rpi \
  --host /workspace/pi/extensions/tui/results/pi/pi
```

| probe | what it drives | status 2026-12-15 |
| --- | --- | --- |
| `smoke_host.py` | client spawns the host, becomes ready, renders the answer | passes |
| `mention_probe.py` | `@` list over a live host: list, narrow, insert, send, Esc | passes, 6/6 |
| `smoke_tree.py` | `Esc Esc` / `/tree` picker, filter, summary question, branch move, refusal | passes, 18/18 |
| `tree_nav_probe.py` | host half of tree navigation over RPC (no client pty) | passes, 9/9 |
| `smoke_questionnaire.py` | cell `ask_user_question` window: tabs, walk, notes, fold, cancels | passes, all checks |
| `smoke_dialogs.py` | select/confirm/input/editor dialogs, notice, status line, widget | passes, 7/7 |
| `smoke_advisor.py` | `/advisor` degraded picker and its notify | passes, 4/4 |
| `smoke_config_reload.py` | `[ui]` edited while the client runs, status flash, /reload note, deletion | passes |
| `smoke_session_picker.py` | `rpi -r` picker: scope, sort, named filter, path, delete guard, resume | passes, 21/21 |
| `scroll_probe.py` | scrollback over a replay: page cost, scrollbar, tail follow | passes |
| `selection_probe.py` | mouse capture, wheel, drag selection and OSC 52 payload over a replay | passes, 4/4 |
| `failure_probe.py` | Esc twice cancel, Ctrl+C clear and exit, terminal restore, dead host | passes, 10/10 |
| `furniture_probe.py` | model picker, `/mo` palette, `/help`, `/tree`, `/usage` | passes, 7/7 |
| `completion_probe.py` | `@` directory list, prefix match, Tab insert, quoted path | passes, 7/7 |
| `probe_composer.py`, `input_probe.py`, `omission_probe.py`, `coverage.py`, `smoke_packaging.py`, `echo_probe.py`, `long_transcript.py`, `pauses.py` | paste/keybindings, keyboard protocol and Ctrl+Z, retry omission, pi-TUI coverage, `bin/pi` wrapper, latency/performance | not re-run on this date; treat as entry points, not as proof |

Some probes do not take `--host`: `smoke_session_picker.py`, `smoke_config_reload.py`, and
`failure_probe.py` set their own host line (the session picker and failure probe use `pi --mode rpc`; config
reload uses a dummy host and needs none). Run them inside `nix develop` so `pi` on PATH is `.#pi`, or put
`/workspace/pi/extensions/tui/results/pi` first on PATH. `furniture_probe.py` and the other pty probes
take `--host`; pass the absolute path to the host a result belongs to.

The replay probes (`scroll_probe.py`, `selection_probe.py`, `completion_probe.py`) set
`PI_TUI_REPLAY` and `PI_TUI_REPLAY_PACE_MS` themselves and write a fixture that answers all four
handshake requests (`get_state`, `get_available_models`, `get_messages`, `get_commands`), so no live host
or model is needed and no startup warning toast covers the screen.

**Reading the result.** The probe's `ok`/`PASS` lines are the assertions. On failure the probe prints
the VT100 grid or stripped screen as it stood; that grid is the evidence, not a guess about a frame.
The client paints diffs, so never assert against a raw byte stream.

## Evidence

Every run gets a directory under `.scratch/verify-tui/` (gitignored):

```sh
mkdir -p .scratch/verify-tui/<stamp>-transcript
python3 tools/harness/smoke_host.py \
  --binary /workspace/pi/extensions/tui/target/release/rpi \
  --host /workspace/pi/extensions/tui/results/pi/pi \
  > .scratch/verify-tui/<stamp>-transcript/probe.txt 2>&1
```

Use `date +%Y%m%d-%H%M%S` for `<stamp>`. Write an `evidence.md` beside `probe.txt` naming the feature ID,
the exact command, the exit code, the client version (`rpi --version`), the host version (`pi --version`)
and the repository revision (`git -C /workspace/pi/extensions rev-parse --short HEAD`, with `+dirty` when
`git status --porcelain` is non-empty). For a client-only result, say which of the three host binaries
was not involved.

The proof standards:

- **Exercise the real user path.** Drive the client through a pty and the host through RPC; never a
  setter, a test-only endpoint, or a source read.
- **Capture the action and the resulting state.** Pair the keystrokes with the screen or artifact they
  produced: the answer in the transcript, the picker rows, the window, the session file.
- **The host's output is the assertion.** A marker printed by the fake model proves nothing; a marker the
  host or cell returns does.
- **Name the binary and the revision.** A result from `results/pi/pi` is a tree result; the same probe
  against `pi` on PATH proves only what was installed.
- **A skipped entry point is not a pass.** Report the command and the unmet precondition. Do not claim a
  feature is verified through a different probe.

## Cleanup

Each probe ends the fake model, the client and its host, and the `harness.py` context managers remove
the throwaway pi home and working directory. Some probes still create a path under `$TMPDIR` and leave it:
`smoke-host-*` from `smoke_host.py` and `questionnaire-probe-*` from `smoke_questionnaire.py` (they keep
the client stderr log there). A probe that is timed out or killed can leave `pibolt-home-*` and
`pibolt-work-*` behind too. Inside the dev shell `TMPDIR` is `/home/dev/.cache/rpi`, so look there. Give
each run its own `TMPDIR` under `.scratch/verify-tui/<stamp>-<name>/tmp` if you want one directory to
remove, or remove only the exact directories that run created; never remove the user's `$TMPDIR`
wholesale. The other probes remove their replay fixture, session picker root, failure-probe stderr dir and
temporary homes themselves.
`smoke_config_reload.py --keep` and `smoke_session_picker.py --keep` leave their temp home for
debugging; remove that path when done. Kill a hung probe by the pid you started, never by process name.

Cleanup never removes evidence: `.scratch/verify-tui/` survives so a claim can be re-read after the
processes are gone.

## Helpers

| helper | invocation |
| --- | --- |
| `tools/doctor.py` | readiness table above; accepts `--client` and `--host` |
| `tools/harness/smoke_host.py` | the basic transcript/composer smoke probe |
| `tools/harness/mention_probe.py` | the `@`-mention list probe |
| `tools/harness/smoke_tree.py` | the session-tree probe; `--summary-refusal` drives the refusal branch |
| `tools/harness/tree_nav_probe.py` | the host half of tree navigation; `--host <abs>` |
| `tools/harness/smoke_questionnaire.py` | the cell questionnaire window over the real client |
| `tools/harness/smoke_dialogs.py` | extension dialogs, notice, status line, widget |
| `tools/harness/smoke_advisor.py` | `/advisor` degraded picker |
| `tools/harness/smoke_config_reload.py` | hot reload of `[ui]`; `--watch poll` and `--agent-dir` variants |
| `tools/harness/smoke_session_picker.py` | `rpi -r` picker; `--dump` prints the screen at each step |

The feature map beside this file is the maintained verification source: `features/README.md` indexes it,
and a proof that drives one convenient entry point is incomplete when the map lists others.
