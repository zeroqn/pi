# Questionnaire and dialogs

Extension UI requests that need a user answer appear in the client: the cell `ask_user_question`
questionnaire draws as a floating window over the transcript with tabs, options, notes and a Submit
review; ordinary extension `select`, `confirm`, `input` and `editor` requests draw as dialogs; and
`/advisor`'s degraded picker is answered through the same client.

## Sub-features

- `ask-window` draws the questionnaire as a tab strip plus question and options, over the transcript
  without moving the transcript rows behind it or painting the composer over them.
- `ask-walk` moves with `→` and `←`, advances a single-select answer to the next question, and marks
  answered tabs.
- `ask-multi` toggles multi-select options with Space.
- `ask-submit` reviews every answer on the Submit tab and resumes the cell with them.
- `ask-note` opens the note editor with `n`, and Enter keeps the note.
- `ask-fold` folds the window to one row and unfolds it with the fixed chord Ctrl+] (legacy Ctrl+5).
- `ask-cancel` cancels with Esc and Ctrl-C and returns the answers already given to the cell.
- `extension-dialogs` renders a select list, a confirm prompt, an input prompt, an editor, a notice, a
  status line and a widget; each answer reaches the extension.
- `advisor-picker` answers `/advisor`'s fallback select list and shows its `Advisor disabled` notify.

## How to get to it (user POV)

- A model turn that calls `python` and inside the cell calls `ask_user_question` opens the window over
  the transcript. Type an answer, move with the arrow keys, press Space for multiple choices, `n` for a
  note, Ctrl+] to fold, Enter to submit, and Esc or Ctrl-C to cancel.
- An extension that asks `select`, `confirm`, `input` or `editor` raises a dialog; answer with the
  keyboard.
- Run `/advisor` in the composer; the degraded picker lists choices and the last row is `No advisor`.

## Driving it with smoke_questionnaire.py, smoke_dialogs.py and smoke_advisor.py

Preconditions:

- `python3 .agents/skills/verify-pi-tui/tools/doctor.py` exits 0. For the questionnaire the host must
  carry this repository's builtins (code-mode, host-bridge, ask-user-question) and `MONTY_BIN` must name
  the pinned worker; `results/pi/pi` and the shell's `.#pi` do. Pass the host absolute.
- Create `.scratch/verify-tui/<stamp>-dialogs/`.
- Work from `/workspace/pi/extensions/tui`.

- **Drive the questionnaire window.** Run:

  ```sh
  python3 tools/harness/smoke_questionnaire.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-dialogs/smoke_questionnaire.txt 2>&1
  ```

  Exit 0 and all `ok` lines through `Ctrl-C cancels the questionnaire too, with the answer already given`.
  The probe types `BACKCELL`, `LONG` and `ASKCELL` prompts through the client and its
  `fake_model_questionnaire.py`; its checks include `the whole set arrives as pi's window, not walked
  dialogs`, `the walk reaches Submit`, `an answer changed after walking back is the one the review
  shows`, `the cell resumed with the revised answer`, `a forty-row answer fills the transcript past its
  viewport`, `the window does not move the transcript`, `the window covers the rows behind it instead of
  painting over them`, the tab/option/walk/multi-select/Submit checks, `n opens the shared note editor`,
  `Ctrl+] folds the window to one row`, `Ctrl+] brings it back`, `the cell resumed with every answer`,
  `the answers the user gave are the ones the model saw`, `Esc cancels the questionnaire and the cell
  returns`, and the Ctrl-C cancel check.

- **Drive extension dialogs.** Run:

  ```sh
  python3 tools/harness/smoke_dialogs.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-dialogs/smoke_dialogs.txt 2>&1
  ```

  Exit 0 and seven `ok` lines: `select dialog rendered`, `confirm dialog rendered`, `input dialog
  rendered`, `editor dialog rendered`, `extension notice rendered`, `status line rendered`, `widget rows
  rendered`. The probe loads `tools/harness/corpus-ext.ts` into the host and types `/corpus-ui`.

- **Drive the advisor picker.** Run:

  ```sh
  python3 tools/harness/smoke_advisor.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-dialogs/smoke_advisor.txt 2>&1
  ```

  Exit 0 and four `ok` lines: `the degraded picker title reached the client`, `the picker's rows reached
  the client`, `the walk reached the last row`, `the answer produced the extension's notify`; the screen
  tail carries `Advisor disabled`.

- **Record the proof.** Redirect each probe to its own `probe.txt`/named file, and write `evidence.md`
  beside them with the feature ID, exact command, exit code, client and host versions, and revision with
  `+dirty` when the tree is dirty.

## Gotchas

- The questionnaire probe needs `MONTY_BIN` set to a worker that speaks the client's protocol range
  (the dev shell pins it), and a host with code-mode, host-bridge and ask-user-question. A stock `pi`
  fails before the window opens.
- `ask_user_question` is a root-session host function: a cell running in a child session gets a Python
  `NameError`, not a refusal dialog. This feature drives the root session only.
- The client paints the questionnaire in the composer's reserved rows over the transcript; the transcript
  does not move and the composer is not painted behind the window. A check that only looks at stripped
  bytes can miss the overlay and report a diff.
- The fold chord is fixed in the client at `Ctrl+]` (with legacy `Ctrl+5`); the extension's configurable
  `collapseKey` applies to pi's own terminal overlay, not to the client window.
- A cancellation is data, not a failure: the cell resumes with `cancelled: True` and the answers already
  given. Do not expect the client to exit or the turn to fail.
- `smoke_questionnaire.py` disables implicit zvec autoindex for this run; `smoke_dialogs.py` and
  `smoke_advisor.py` load their own extension with `-e`. All three append `--mode rpc` and the fake
  model to `--host`, so pass a binary path without `--mode`.
- All three probes print only `ok`/`FAIL` lines and the grid on failure; a timed-out probe leaves no
  partial assertion table, so check the pty child by the pid the probe printed or kill the probe you
  started, never by process name.
