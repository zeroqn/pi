# Read-only guard

`readonly-mode` makes a session query-only. The workspace is mounted read-only for a cell, the writer
tools are gone from the session, and extension host functions a cell can reach are refused unless they
are on the extension's exemption list — so a workspace write is a `PermissionError` inside the cell, not
a silent no-op. Code mode's own base host calls are allowed, with `bash` gated to read-only commands.

## Sub-features

- `readonly-launch` starts a session guarded (`pi --readonly`).
- `readonly-toggle` flips a live session (`/readonly`, `Ctrl+Alt+R`).
- `readonly-persist` stores a toggled state in a session entry, so a resumed session keeps the guard; a
  spawned child also carries an inherited marker for a live parent hold. `--readonly` itself sets the
  mode for that process and writes no session entry until toggled.
- `readonly-cell` refuses a workspace write inside a cell: the workspace mount is read-only, so a file
  helper or `os`-level write raises `PermissionError` (the session's `SCRATCH` mount stays read-write).
- `readonly-bash` gates a cell's `bash` to pure read commands with no composition, substitution,
  expansion, redirection, pipes, chaining or subshells, and refuses `background=True`.
- `readonly-exempt` lets code mode's base calls (`find`, `grep`, `read_image`, `bg_*`, gated
  `bash_host`) run and permits extension capabilities on the named allowlist (`ask_user_question` is
  listed).
- `readonly-inherit` passes the guard to children: a live parent's floor always governs its children
  (they cannot be wider than the parent), and `rlm.spawn(readonly=True)` additionally forces a read-only
  child from a writable parent.

## How to get to it (user POV)

- Launch pi with `--readonly`, or type `/readonly` (or press `Ctrl+Alt+R`) in a running session.
- Ask the model to change a file: the cell's attempt is refused, and the transcript reports the failure.
  Writes to the session's `SCRATCH` still work.
- Ask a question that needs `ask_user_question`: it still works, because it is exempted.
- A child session cannot be wider than its spawner: a read-only parent holds its children read-only, and
  a writable parent can ask for a read-only child with `rlm.spawn(readonly=True)`.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0 (with no host-newer WARN; rebuild if it warns).
- `fixtures/readonly.py` is the cell: it writes a file, catches `PermissionError`, and prints what
  happened.

- **Refuse a write.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --host-arg=--readonly --cell-file .agents/skills/verify-pi-extensions/fixtures/readonly.py --marker "MARKER readonly: refused" --name readonly`.
  The driver prints `PASS` and `cell-out.txt` reads
  `MARKER readonly: refused: [Errno 30] Read-only file system: '…/should-not-exist.txt'`.
- **See the difference.** Run the same cell without `--host-arg`: it prints
  `MARKER readonly: NOT REFUSED` and writes `should-not-exist.txt` into the throwaway working directory,
  which the run then deletes. Keeping `--marker "MARKER readonly: refused"` makes this contrast run fail,
  which is the expected difference.
- **Proof.** `evidence.md` records the host arguments, so the artifact says the run was guarded; the
  marker proves the refusal reached the cell rather than a writer disappearing.
- **Gate the shell.** Drive a cell with `--host-arg=--readonly` that runs `await bash("ls | cat")`: the
  call raises `PermissionError` naming the composition rule (catch it to print a marker). A plain
  `await bash("ls")` still returns its listing.
- **Client path.** In the client the extension removes the pi-side writer tools and mounts the workspace
  read-only for the cell's kernel; `smoke_host.py` proves the client handshake, not this extension.

## Gotchas

- The guard's allowlist is for **extension-contributed capabilities**: a host function not on
  `EXEMPT_HOST_CALLS` is refused, and the extension says so in a warning. Code mode's own base calls
  (`bash_host` gated, `find`, `grep`, `read_image`, `bg_*`) are allowed without being listed. A new
  contributor's feature therefore fails in read-only mode until it is listed.
- A refusal is not an absence. If a cell prints nothing and no `PermissionError` reached it, the run did
  not prove the guard.
- `bash` still runs in a read-only cell, gated: read-only commands only, no substitution, expansion,
  redirection, pipes, chaining or subshells, and `background=True` refused. The gate reasons about the
  command text, so it blocks what it cannot read — a shell alias that writes is out of its reach.
- `write_text` is not the only door: `os`-level writes raise `PermissionError` from the workspace mount,
  while the session's `SCRATCH` mount remains read-write. A subprocess launched through an allowlisted
  command's own write flag (for example `find`'s `-delete`) is what the per-command gates exist to stop.
- The state is persisted in the session by a toggle (and a child carries an inherited marker), so a
  resumed session stays guarded — and a run that reuses a session file inherits it. A `--readonly`
  launch flag sets the guard for that process and writes no session entry until a toggle.
- Children inherit the guard from a live parent even without `readonly=True`; `readonly=True` additionally
  forces a read-only child from a writable parent.
