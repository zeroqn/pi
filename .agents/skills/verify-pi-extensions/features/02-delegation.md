# Delegation

A cell can spawn a child session, let it run on the session's own model, and read its answer back.
A spawned child appears as a notice in the transcript, acts on the same host with a smaller surface,
and reports its status and usage to the parent.

## Sub-features

- `spawn` starts a named child (`rlm.spawn(brief, name=…)`) and returns its handle immediately.
- `spawn-notice` announces the child in the transcript, so the user sees work start.
- `wait` blocks the cell until the named children finish and returns each one's answer, status and usage.
- `child-surface` gives the child the host surface its spawner allows (root and child, `reaches`).
- `depth` bounds the tree: a depth-2 child may spawn once more, a depth-3 spawn is refused.
- `stop` ends a child and everything below it before its work is committed.

## How to get to it (user POV)

- Ask for work that is large or independent, and the model spawns a child instead of doing it inline.
- Ask the model to "delegate that" or "spawn a subagent": the transcript shows the child's notice, then
  its answer.
- Watch the transcript while the child runs: the notice names the child and its state.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0 and the host is newer than `builtins/`.
- The fake model is the session's model, so the child runs offline: it answers any prompt that carries no
  `CELL:` marker with `DONE`.

- **Spawn and wait.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file .agents/skills/verify-pi-extensions/fixtures/delegation.py --marker "MARKER child: child-1" --marker "MARKER exact: True" --name delegation`.
  The cell's output reads `MARKER child: child-1 running depth 1` and later
  `MARKER answer: 'DONE' status done model fake/fake-model`.
- **Prove the answer is the child's.** `MARKER exact: True` is the comparison against `DONE`; a status
  that stays `running`, or an empty answer, prints `False`.
- **Read the handle.** The evidence's `cell-out.txt` keeps the child's `session_file` and `usage` as the
  parent received them; `sessions/` holds the files the host wrote for both sessions.
- **Notices.** In the client, the same cell shows a child row while it runs; the probe is the client's
  own, `smoke_host.py` for the handshake and `/tree`'s picker for the tab.
- **Non-goal.** A child that runs a cell of its own needs its own `CELL:` prompt, which the fixture is
  not.

## Gotchas

- `name=` is required; a spawn without it is refused.
- The child runs on the **session's** model, so offline the answer is whatever the fake model says
  (`DONE`), not the words in the brief. Assert the recorded answer, not the instruction.
- `rlm.wait` without a timeout waits until the child ends; a child the model never finished parks the
  cell until the cell clock or the run's own timeout ends it.
- Depth is a safety bound, not a resource: `resolveOwnDepth` answers `maxDepth` for a session whose
  provenance cannot be read, so a deeper tree is not "more parallelism".
- A surviving child outlives the turn. Stop it (`rlm.stop`) before you commit the tree or hand the
  directory to another writer.
