# pi-extensions verification map

This directory is the maintained source for verifying what a user of this repository touches: the AOT
`pi` host with `builtins/` compiled in, and the `rpi` client in front of it. Read the index, then use the
matching feature file as the recipe. `../SKILL.md` is the how-to; this map is the what.

## Baseline preconditions

- Work from `extensions/`, inside `nix develop`, after `just pi-dev` (host) and `just rpi-dev` (client).
- Run `tools/doctor.py` and require PASS on every line that is not a WARN.
- Verify against `tui/results/pi/pi` — the tree lane. `pi` on `PATH` is a release artifact and carries no
  edit made in this working tree.
- Every run gets a throwaway `PI_CODING_AGENT_DIR`, a throwaway working directory, and a fake model. No
  run touches `~/.pi`.
- Never drive an instance this run did not start.

## Driving conventions

- Cells (the deterministic lane) go through `tools/cell.py`; write the cell to a file, give it real newlines.
- Screens (the client lane) go through the probes in `tui/tools/harness/`.
- Pass absolute paths to `--binary` and `--host`: the pty child `cd`s into a fixture directory before
  `exec`.
- A marker printed by the cell is the assertion. A marker the fake model writes proves nothing.
- Keep quoted names and flags unchanged.

## Proof and skip reporting

- Capture the action and the resulting state: `cell-out.txt` plus `evidence.md` for a cell, the VT100
  grid for a screen.
- Record the feature ID, the entry point and the host binary with every artifact.
- Report an unreachable entry point with the attempted command and the unmet precondition. Do not report
  a skipped entry point as verified through a different path.
- Artifacts live in `.scratch/verify/<stamp>-<name>/` and survive cleanup.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph of user-visible behaviour, then exactly four
H2 sections in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with <harness>`,
`Gotchas`.

## Features

- [A cell runs](./01-cell-and-kernel.md) — the `python` tool, host functions, the error shape, and the
  kernel a second prompt continues.
- [Delegation](./02-delegation.md) — `rlm.spawn`/`rlm.wait`, the child's status and answer, depth.
- [Read-only guard](./03-readonly-guard.md) — `--readonly`, the cell's refusal, the exemption list.
- [Questionnaire](./04-questionnaire.md) — `ask_user_question` as a window in the client, both cancel
  chords, the cell resuming with the answers.
- [Skills in a cell](./05-skills.md) — `skills()` and `skill(name)`, and the provider half of the block.

## Not yet seeded

These have a surface a user can reach but no feature file yet: `web_search`/`fetch_content`
(`web-access`), `zvec_grep_search`/`zvec_grep_rg` (`zvec-grep`), the FFF index lanes
(`fff-search`/`pi-fff`), `btw` and `advisor` (side thread and escalation), `rsi`'s learned store,
`tree-nav` and the client's tree picker, `mcp-lazy`, `magic-context`, and `pstack` (the two extensions
listed in `package.json`'s `pi.extensions` and loaded from disk). Add one file per feature when a run
drives it; the probes listed in `../SKILL.md` are the starting points.
