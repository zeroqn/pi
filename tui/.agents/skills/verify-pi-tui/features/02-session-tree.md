# Session tree

`Esc Esc` or `/tree` opens the client's `Session Tree` picker over the current transcript. A pick asks
pi's summary question, then either moves pi's leaf in place (no summary) or rewrites the branch with a
summary; pi remains the only authority for which turns exist, and the client refetches the branch through
the tree-navigation command.

## Sub-features

- `tree-open` opens `Session Tree` on `Esc Esc` (or `/tree`), lists the session's entries, and draws pi's
  search line and counter (`Type to search:`, `(n/m)`).
- `tree-filter` widens the filter with Ctrl+A and tags the counter `[all]`, restores the default with
  Ctrl+D, narrows rows with typed text, clears the query on Esc, and closes on Esc with an empty query.
- `tree-question` asks `Summarize branch?` on a pick, with `No summary` and `Summarize with custom
  prompt`; Esc on the question returns to the rows.
- `tree-move` on `No summary` lands with pi's own notice `Navigated to selected point`, replaces the
  transcript with the branch the leaf moved to, and restores the picked user text to the composer.
- `tree-summarize` on `Summarize` shows `rewinding` in the footer while the summary streams, lands when
  it is written, and puts pi's branch summary in the tree as its own row.
- `tree-refusal` with `--summary-refusal` reports `the tree navigation failed` and does not flash a
  success notice.
- `tree-host-wire` proves the host half directly: `rpi-tree` is listed by `get_commands`, an ordinary
  prompt still starts the model, a navigation answers `handled`, the leaf moves while the session file
  stays the same, the transcript collapses to the new branch, and a navigation during a stream is
  answered with the notice `still finishing`.

## How to get to it (user POV)

- Press `Esc` twice in the client with the composer idle; `Session Tree` opens over the transcript.
- Or type `/tree` and press Enter.
- In the panel, type to search, Ctrl+A / Ctrl+D to change the filter, Enter to pick, Esc to clear or
  close, and Enter on `No summary` or `Summarize` to answer pi's question.

## Driving it with smoke_tree.py

Preconditions:

- `python3 .agents/skills/verify-pi-tui/tools/doctor.py` exits 0, and the evidence directory
  `.scratch/verify-tui/<stamp>-tree/` is created.
- Use `/workspace/pi/extensions/tui/results/pi/pi` or the shell's `.#pi` host. `smoke_tree.py` appends
  `-ne -e /workspace/pi/extensions/builtins/tree-nav` and the fake model, so the host needs only that
  extension and the two RPC commands (`get_tree`, `prompt`).

- **Drive the whole tree flow.** Run:

  ```sh
  python3 tools/harness/smoke_tree.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-tree/smoke_tree.txt 2>&1
  ```

  Exit 0 and 18 `ok` lines. The first turns through the last are `the first turn is answered`, `the
  second turn is answered`, `Esc Esc opens \`Session Tree\``, `the rows are the session's entries, both
  turns among them`, `the panel draws pi's search line and its counter`, the Ctrl+A/Ctrl+D filter checks,
  the query checks, `Esc closes the picker`, the summary-question and Esc-back checks, `the navigation
  lands with pi's own status`, `the transcript is the branch the leaf moved to, not the one it left`,
  `the picked user row's text is back in the composer`, the in-flight `rewinding` check, `and it lands
  when the summary is written`, and `pi's branch summary is a row of the tree`.

- **Drive the refusal branch.** Run:

  ```sh
  python3 tools/harness/smoke_tree.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    --summary-refusal
  ```

  With the same preconditions, the probe sets `TREE_SUMMARY_TOOL=1` for the fake model. Expect the
  checks `a refused move is spoken, not claimed` and `and no success is flashed over it` in addition to
  the ordinary flow; the host's `the tree navigation failed` notice must appear and
  `Navigated to selected point` must not.

- **Prove the host wire without the client.** Run:

  ```sh
  python3 tools/harness/tree_nav_probe.py \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-tree/tree_nav_probe.txt 2>&1
  ```

  Exit 0 and nine `ok` checks: `get_commands lists rpi-tree as an extension command`, `an ordinary prompt
  starts the model instead of being handled as a command`, `the second turn's answer is the one on the
  leaf`, `the tree nests ...`, `two user entries are behind the leaf`, `a navigation answers \`handled\`,
  which is the client's completion signal`, `the leaf moved ...`, `the session file is the same file`,
  and `the transcript collapsed to the new branch`.

- **Record the proof.** Redirect the probe output to `probe.txt` and write `evidence.md` beside it with
  the feature ID, command, exit code, client and host versions, and revision (with `+dirty` when the tree
  is dirty). The probe prints the VT100 grid on the first failed check.

## Gotchas

- `smoke_tree.py` only sends `Esc Esc` when the status is quiet. Do not run it with a turn streaming, or
  the first `Esc` aborts the turn instead of opening the picker.
- `--host` must be absolute. The probe appends `--mode rpc`, `-ne`, `-e <extensions>/builtins/tree-nav`,
  and the fake-model arguments itself; passing a line that already contains `--mode` is not needed for
  this probe.
- The picker is the client's; the move is pi's own `navigateTree` behind the `tree-nav` extension. A
  client change may draw the panel, but the leaf move and the transcript refetch belong to the host.
- On a pick the client does not cut the conversation. It sends pi's command and reads the branch back
  with `get_state` and `get_messages`; if the host refuses, the client must repeat the host's notice, not
  claim the move.
- `smoke_tree.py` defaults its host to `$PI_TUI_HOST`, else `pi`. Inside the dev shell that is `.#pi`;
  pass `--host /workspace/pi/extensions/tui/results/pi/pi` to prove the tree lane.
- `tree_nav_probe.py` drives the RPC wire with no pty and no client. A failure there is a host or
  extension failure, not a rendering failure.
