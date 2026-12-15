# pi-tui verification map

This directory is the maintained source for verifying what a user of `extensions/tui/` touches: the
`rpi` client on a pty and the AOT `pi` host it drives over `--mode rpc`. Read this index, then use the
matching feature file as the recipe. `../SKILL.md` is the how-to; this map is the what.

## Baseline preconditions

- Work from `extensions/tui/`, inside `nix develop`, after `just rpi-dev` (client) and `just pi-dev`
  (tree host). Released artifacts are `result-rpi/bin/rpi` and `result-pi/bin/pi`.
- Run `python3 .agents/skills/verify-pi-tui/tools/doctor.py` and require `PASS` on every line that is not
  a `WARN`.
- Verify against `target/release/rpi` and `/workspace/pi/extensions/tui/results/pi/pi` unless the point is
  to check a release. `pi` on PATH outside the shell is a release artifact.
- Pass absolute paths to `--binary` and `--host`: the pty child `cd`s into a fixture directory before
  `exec`, so a relative path fails.
- Every probe starts its own fake model, throwaway `PI_CODING_AGENT_DIR`, `XDG_STATE_HOME` and working
  directory. No run touches `~/.pi` or `~/.local/state/pi`, needs a provider key, or needs the network.
- Never drive an instance this run did not start.

## Driving conventions

- Probes live in `tools/harness/` and print `ok`/`PASS` lines per screen fact; read failures from the
  VT100 grid they print, not from a byte stream.
- Probes that accept `--host` append `--mode rpc`. Probes without `--host` call `pi` on PATH; stay in
  the dev shell or put `results/pi` first on PATH.
- `smoke_tree.py` adds `-ne -e <extensions>/builtins/tree-nav`; `smoke_dialogs.py` and
  `smoke_advisor.py` add their own `-e` extension.
- Keep quoted names, flags and screen labels unchanged.
- Use the documented probe invocation; a skipped entry point is reported with its command and unmet
  precondition, never counted as verified through another probe.

## Proof and skip reporting

- Capture the action and the resulting state: the probe's `ok`/`PASS` lines plus the VT100 grid on
  failure, or the session file and client log the probe names.
- Record the feature ID, the entry point, the client version, the host binary and its version, and the
  repository revision with `+dirty` when the tree is dirty.
- Write every run under `.scratch/verify-tui/<stamp>-<name>/` (`probe.txt`, `evidence.md`) and keep it
  after cleanup.
- Report an unreachable entry point with the exact command and the unmet precondition. Do not report a
  skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph of user-visible behaviour, then exactly four
H2 sections in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with <harness>`,
`Gotchas`.

## Features

- [Transcript and composer](./01-transcript-and-composer.md) — a prompt runs, the answer renders, `@`
  mentions list and insert, and the client's scroll, selection, abort and exit keys.
- [Session tree](./02-session-tree.md) — `Esc Esc` / `/tree`: filter rows, answer pi's summary question,
  move the leaf in place or summarise the branch, and report a refusal.
- [Session picker](./03-session-picker.md) — `rpi -r`: scope, sort, name filter, path column, delete
  guard, and resuming a row.
- [Questionnaire and dialogs](./04-questionnaire-and-dialogs.md) — the cell `ask_user_question` window,
  extension select/confirm/input/editor dialogs, and `/advisor`.
- [UI config reload](./05-ui-config-reload.md) — editing `<agent-dir>/rpi/config.toml` while the client
  runs: paint, status flash, `/reload` note and deletion.

## Not yet seeded

These have a user-facing surface and a probe in `tools/harness/`, but no feature file yet: the model and
thinking pickers, `/command` palette, `/help`, `/tree` routing and `/usage` modal (`furniture_probe.py`
passes 7/7); bracketed paste and a remapped submit key (`probe_composer.py`); the keyboard protocol and
Ctrl+Z suspend/resume (`input_probe.py`); retry omission (`omission_probe.py`); pi-TUI coverage facts
(`coverage.py`); the `bin/pi` wrapper layout (`smoke_packaging.py`); and latency/performance measurements
(`echo_probe.py`, `long_transcript.py`, `pauses.py`). Add one file per feature when a run drives it.
