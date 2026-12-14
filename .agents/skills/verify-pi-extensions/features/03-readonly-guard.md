# Read-only guard

`readonly-mode` makes a session query-only. The workspace is mounted read-only for a cell, the writer
tools are gone from the session, and every host function a cell can reach is refused unless it is on the
extension's exemption list — so a write is a `PermissionError` inside the cell, not a silent no-op.

## Sub-features

- `readonly-launch` starts a session guarded (`pi --readonly`).
- `readonly-toggle` flips a live session (`/readonly`, `Ctrl+Alt+R`).
- `readonly-persist` stores the state in the session, so a resume keeps the guard.
- `readonly-cell` refuses a write inside a cell: the mount is read-only, so a file helper raises
  `PermissionError`.
- `readonly-bash` gates a cell's `bash` to pure read commands with no composition, and refuses
  `background=True`.
- `readonly-exempt` lets the named host functions still run (`ask_user_question` is on the list).
- `readonly-inherit` passes the guard to children whose spawner asked for it (`rlm.spawn(readonly=True)`).

## How to get to it (user POV)

- Launch pi with `--readonly`, or type `/readonly` (or press `Ctrl+Alt+R`) in a running session.
- Ask the model to change a file: the cell's attempt is refused, and the transcript reports the refusal.
- Ask a question that needs `ask_user_question`: it still works, because it is exempted.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0.
- `fixtures/readonly.py` is the cell: it writes a file, catches `PermissionError`, and prints what
  happened.

- **Refuse a write.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --host-arg=--readonly --cell-file .agents/skills/verify-pi-extensions/fixtures/readonly.py --marker "MARKER readonly: refused" --name readonly`.
  The driver prints `PASS` and `cell-out.txt` reads `MARKER readonly: refused: PermissionError(…)`.
- **See the difference.** Run the same cell without `--host-arg`: no marker is printed, and the cell
  writes `should-not-exist.txt` into the throwaway working directory, which the run then deletes.
- **Proof.** `evidence.md` records the host arguments, so the artifact says the run was guarded; the
  marker proves the refusal reached the cell rather than a writer disappearing.
- **Gate the shell.** Drive a cell with `--host-arg=--readonly` that runs
  `await bash("ls | cat")`: the call returns a refusal naming the composition rule, not a listing.
  A plain `await bash("ls")` still returns its listing.
- **Client path.** In the client the extension removes the pi-side writer tools and mounts the workspace
  read-only for the cell's kernel; `smoke_host.py` proves the client handshake, not this extension.

## Gotchas

- The guard is an **allowlist**: a host function contributed in the session that is not on
  `EXEMPT_HOST_CALLS` is refused, and the extension says so in a warning. A new contributor's feature
  therefore fails in read-only mode until it is listed.
- A refusal is not an absence. If a cell prints nothing and no `PermissionError` reached it, the run did
  not prove the guard.
- `bash` still runs in a read-only cell, gated: read-only commands only, no substitution, expansion,
  redirection, pipes, chaining or subshells, and `background=True` refused. The gate reasons about the
  command text, so it blocks what it cannot read — a shell alias that writes is out of its reach.
- `write_text` is not the only door: `os`-level writes raise `PermissionError` from the kernel mount,
  and a subprocess launched through an allowlisted command's own write flag (for example `find`'s
  `-delete`) is what the per-command gates exist to stop.
- The state is persisted in the session, so a resumed session stays guarded — and a run that reuses a
  session file inherits it.
- Children inherit only when the spawner asks (`rlm.spawn(readonly=True)`); a read-only parent does not
  guard a child by itself.
