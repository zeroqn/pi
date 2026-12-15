# Session picker

`rpi -r` (or `--resume` with no path) opens `Resume Session` before the transcript: a list of pi's session
files with their project scope, sort order, name filter and message counts. A user can resume a row,
open `/resume` again, and ask to delete a session with a confirmation, while a session open in a tab is
refused.

## Sub-features

- `picker-list` opens the picker as the first frame with `Resume Session`, the current folder's sessions
  as rows, and another project's sessions hidden.
- `picker-scan` fills each row's message count and time from the whole-file scan, then returns the header
  to its state.
- `picker-scope` toggles current folder / all projects with Tab, shows the scope in the header, and draws
  the other project's rows when `All` is selected.
- `picker-sort` cycles the sort order with Ctrl+S (`Threaded`, `Recent`, ...) and shows it in the header.
- `picker-filter` toggles a named-sessions-only filter with Ctrl+N, and Ctrl+P toggles the file path
  column.
- `picker-delete` asks `Delete session?` on Ctrl+D (`enter confirm · esc cancel`), cancels with Esc, and
  refuses the session open in the current tab with `Cannot delete`.
- `picker-resume` resumes the row under the cursor on Enter, and `/resume` lists the sessions again.

## How to get to it (user POV)

- Run `rpi -r` or `rpi --resume` in a project directory; the picker replaces the transcript on the first
  frame.
- Press Tab to switch scope, Ctrl+S to change sort, Ctrl+N for named sessions, Ctrl+P for paths, Ctrl+D
  to ask to delete the highlighted row, Esc to dismiss a question, and Enter to resume the highlighted
  row.
- In an open session, type `/resume` and press Enter to reopen the picker. `/resume` also offers Ctrl+R
  to rename the selected session; plain `rpi -r` does not list the rename key.

## Driving it with smoke_session_picker.py

Preconditions:

- `python3 .agents/skills/verify-pi-tui/tools/doctor.py` exits 0, and the evidence directory
  `.scratch/verify-tui/<stamp>-picker/` is created.
- Work from `/workspace/pi/extensions/tui` inside `nix develop` so the probe's `pi --mode rpc` host is
  `.#pi`. The probe builds its own temp pi home with two synthetic sessions (one in the current project
  and one in another), starts its fake model, and removes the home and its project scratch directory
  unless `--keep` is given.

- **Drive the picker.** Run:

  ```sh
  python3 tools/harness/smoke_session_picker.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    > .scratch/verify-tui/<stamp>-picker/smoke_session_picker.txt 2>&1
  ```

  Exit 0 and `21/21 checks passed`. The `PASS` lines cover `the first frame is the session list`, `the
  header names the state, or the read it is doing`, `this folder's session is a row`, `the other
  project's session is not`, `the border lists the keys` (`tab scope`, `sort`, `delete`), `a row carries
  the scan's message count`, `and the header goes back to its state`, `Tab draws every project`, `and
  says the scope is All`, `Ctrl+S cycles the sort to Recent`, `Ctrl+N asks for named sessions only`, `and
  keeps the one row that has a name`, `Ctrl+P puts the file path in the row` (`path (on)` and a `sessions/` path; a long path can truncate before `.jsonl`), `Tab returns to this
  folder`, `Ctrl+D asks before it deletes`, `the question closes on Esc`, `nothing was removed`, `Enter
  resumes the row under the cursor`, `/resume lists the sessions again`, `Ctrl+D refuses the session this
  tab has open`, and `and the resumed session's file is still there`.

- **Inspect the screen at any step.** Add `--dump` to print the screen after every step; `--keep` leaves
  the temp pi home in place and prints its path (remove that printed path when done).

- **Record the proof.** Redirect the probe output to `probe.txt` and write `evidence.md` beside it with
  the feature ID, command, exit code, client version, host binary/version (`pi --version` or the shell's
  `.#pi`), and revision with `+dirty` when the tree is dirty.

## Gotchas

- The probe sets `PI_TUI_HOST` to `pi --mode rpc` with the fake model; it does not take `--host`. Run it
  inside `nix develop` or put `/workspace/pi/extensions/tui/results/pi` first on PATH.
- `--binary` is resolved to an absolute path by this probe, but pass an absolute path by convention;
  other probes in this skill require it.
- `--keep` leaves the temporary pi home in place and prints its path; the default removes it. Never point
  the probe at the user's real pi home; it creates its own temp home anyway.
- The picker's `Ctrl+D` never deletes on a bare press: it opens the question first, and Esc cancels. A tab
  that has the session open gets `Cannot delete` instead of the question.
- The probe reads the screen through `vt100.Screen` and waits for the named-filter row to repaint; do not
  replace that wait with a fixed sleep or check raw diff bytes.
