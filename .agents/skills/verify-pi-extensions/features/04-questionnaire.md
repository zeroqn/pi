# Questionnaire

A cell can ask the user a question. `ask_user_question` is a code-mode host function: the cell suspends,
the extension requests the questionnaire through pi's extension UI, and a client that draws pi's own
window answers the whole set at once — tabs, a walk back over answered questions, multi-select, a shared
note editor — while a client that cannot draw it falls back to one `select` or `input` dialog per
question.

## Sub-features

- `ask-window` draws the window: one tab per question plus a Submit tab, the question and its options.
- `ask-advance` moves with `→`, a single-select answer advances, and `←` walks back over answered ones.
- `ask-multi` toggles multi-select options with `Space`.
- `ask-submit` reviews every answer on the Submit tab and resumes the cell with them.
- `ask-note` opens the shared note editor (`n`) for a free-text row and keeps the text.
- `ask-fold` folds the window to one row and back with the collapse chord (`Ctrl+]` by default).
- `ask-cancel` returns `cancelled: True` from `Esc`, and the answers already given survive.
- `ask-fallback` walks one dialog per question on a host that does not know the kind.

## How to get to it (user POV)

- A prompt that leaves a decision to you: the model calls `python`, the cell asks, and the window opens
  over the transcript.
- The same cell in a terminal client: the questionnaire appears as a floating box with the tabs in its
  head and the composer still visible behind it.
- Cancelling is a user answer: the cell resumes and prints what it got.

## Driving it with smoke_questionnaire.py

Preconditions:

- `tools/doctor.py` exits 0 and an `rpi` client exists.
- The client and the host are both **absolute** paths (`/workspace/pi/extensions/tui/target/release/rpi`
  and `/workspace/pi/extensions/tui/results/pi/pi`); the pty child `cd`s into a fixture directory before
  `exec`.
- The host carries code-mode, host-bridge and ask-user-question — `tui/results/pi/pi` does.

- **Drive the whole set.** Run
  `python3 tui/tools/harness/smoke_questionnaire.py --binary /workspace/pi/extensions/tui/target/release/rpi --host /workspace/pi/extensions/tui/results/pi/pi`.
  It types a prompt, drives the window by keystrokes, and prints one `ok` line per check; the last lines
  must read `Esc cancels the questionnaire and the cell returns` and `Ctrl-C cancels the questionnaire
  too, with the answer already given`.
- **Read the checks as the proof.** Each `ok` line names a screen fact ("the window covers the rows
  behind it instead of painting over them"), and the failing line prints the VT100 grid at the moment it
  failed — that grid is the evidence, not a guess about the frame.
- **Answer vs cancel.** The probe runs both: the answered run checks that "the answers the user gave are
  the ones the model saw"; the cancelling runs check the cell returned with `cancelled`.
- **Proof.** Keep the probe's stdout beside the run: it is the dialectic record of screen facts in
  order.

## Gotchas

- A relative `--host` or `--binary` fails as `could not start the host (…): No such file or directory`,
  even though the path resolves in your shell.
- `ask_user_question` is a **root-session** host function: a child session gets a refusal, not a window.
- The window is drawn by the client, not by pi's own TUI. `pi` on a terminal draws the walked dialogs
  instead, and the probe's checks for tabs and the fold chord do not apply there.
- A cancellation is data, not a failure: the host function returns `cancelled: True` with the answers
  already given, and the cell keeps running.
- The fold chord is configurable per agent dir; a run that changed it drives a different chord.
- An answer the probe types is a keystroke, not a value: the screen is read through the VT100 grid
  because the client paints diffs and one row can arrive in several writes.
