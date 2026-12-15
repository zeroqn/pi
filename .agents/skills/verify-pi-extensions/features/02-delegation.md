# Delegation

A cell can spawn a child session and read its answer back. A spawned child runs on the same host with a
narrowed tool surface, appears in the transcript as an `rlm-spawn` entry and the running-child status, and
reports its status and usage to the parent.

## Sub-features

- `spawn` starts a named child (`rlm.spawn(brief, name=…)`) and returns its handle (`child_id`, `status`,
  `depth`, `model`, `session_file`) immediately while the child runs detached.
- `spawn-notice` records the child as the `rlm-spawn` custom transcript entry and updates the running-child
  count in the footer/status line; completion (or a child's `agent_message`) produces a notice once the
  child finishes and the parent is idle. There is no separate notice message at spawn time.
- `wait` blocks the cell until named children finish or the timeout expires (default 180 s) and returns
  each child's status and usage, with `answer` included only for a `done` child that has non-empty text.
- `child-surface` gives the child a narrowed host surface: the spawner's live active tools intersected with
  host-bridge's child-eligible ceiling; `reaches` is the session-record field tool-bridge reads.
- `depth` bounds the tree at `MAX_DEPTH = 2`: a root spawns depth 1, a depth-1 child spawns depth 2, and a
  depth-2 child's spawn attempt (depth 3) is refused.
- `stop` marks a child and its running descendants `stopped`, appends `rlm-stop`, and schedules disposal
  detached; a child may stop only records below itself and cannot stop itself.

## How to get to it (user POV)

- Ask for work that is large or independent, and the model spawns a child instead of doing it inline.
- Ask the model to "delegate that" or "spawn a subagent": the transcript records the child's `rlm-spawn`
  entry, the footer/status shows the running child count, and the completion notice arrives with the
  answer.
- Watch the running child: its state is visible in the footer/status and session entries rather than a
  separate start notice in the transcript.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0 with no WARN on its host-newer line (that line is WARN-only; rebuild with
  `just pi-dev` when it warns).
- The child resolves its model from its own request or pi's settings default, not necessarily the parent
  session's model. In the offline harness the configured default is the fake model, so it answers any
  prompt that carries no `CELL:` marker with `DONE`.

- **Spawn and wait.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file .agents/skills/verify-pi-extensions/fixtures/delegation.py --marker "MARKER child: child-1" --marker "MARKER exact: True" --name delegation`.
  The cell's output reads `MARKER child: child-1 running depth 1` and later
  `MARKER answer: 'DONE' status done model fake/fake-model`.
- **Prove the answer is the child's.** `MARKER exact: True` is the comparison against `DONE`; a status
  that stays `running`, or an empty answer, prints `False` only if the fixture receives an `answer` key
  (the real `wait` omits it for non-`done` children, so that case raises `KeyError` instead).
- **Read the handle.** The fixture prints `child_id`, `status`, `depth`, then the waited `answer`,
  `status`, `model` and `exact`; `cell-out.txt` holds those printed lines, not `session_file` or `usage`.
  `sessions/` copies both session files, and the host's journal sidecar beside the parent session records
  the full `rlm_wait` result (including `session_file` and `usage`) as the parent received it.
- **Notices.** In the client, `smoke_host.py` proves the client handshake, not a child-start notice; the
  session file's custom `rlm-spawn` entry and the footer/status running count are the observable surface.
- **Non-goal.** A child that runs a cell of its own needs its own `CELL:` prompt, which the fixture is
  not.

## Gotchas

- `name=` is required; a spawn without it is refused.
- The child runs on pi's settings default model when `model=` is absent (not necessarily the parent
  session's model). Offline the answer is whatever the fake model says (`DONE`), not the words in the
  brief. Assert the recorded answer, not the instruction.
- `rlm.wait` defaults to a 180-second timeout, not an indefinite wait; on timeout it returns still-running
  targets without an `answer`. `answer` is present only for a `done` child with non-empty text, and
  `usage` only when defined.
- Depth is a safety bound, not a resource: `MAX_DEPTH = 2` refuses a depth-3 spawn, so a depth-2 child
  cannot spawn again. `resolveOwnDepth` returns `maxDepth` only when the session file exists, its header
  has `parentSession`, and the chain walk is unreadable; a missing/unreadable or root header returns
  depth 0.
- `rlm.stop` marks records stopped and returns the handle before detached disposal finishes; only records
  below the caller can be stopped and a child cannot stop itself.
- A surviving child outlives the turn. Stop it (`rlm.stop`) before you commit the tree or hand the
  directory to another writer.
