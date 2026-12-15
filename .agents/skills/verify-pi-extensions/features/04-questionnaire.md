# Questionnaire

A cell can ask the user a question. `ask_user_question` is a code-mode host function: the cell suspends,
the extension requests the questionnaire through pi's extension UI, and a client that draws pi's own
window answers the whole set at once — tabs, a walk back over questions, multi-select, notes — while a
host that cannot draw it falls back to one `select` or `input` dialog per question.

## Sub-features

- `ask-window` draws the window: one tab per question plus a Submit tab, the question and its options.
  The client paints it in the composer's reserved rows, over the transcript; the transcript does not move
  and the composer is not painted while the window is open.
- `ask-advance` moves with `→`/`Tab`, a single-select answer advances to the next unanswered question (or
  Submit), and `←` walks to the previous tab (clamped at the first, not restricted to answered tabs).
- `ask-multi` toggles multi-select options with `Space`.
- `ask-submit` reviews every answer on the Submit tab and resumes the cell with them.
- `ask-note` opens the note editor (`n`): on a question tab it is bound to that question's answer; on the
  Submit tab it edits the shared `global_note`. Esc/Ctrl-C while the note editor is open closes the
  editor and keeps the question.
- `ask-fold` folds the window to one row and back with the client's fixed chord (`Ctrl+]`, or legacy
  `Ctrl+5`). The extension's configurable `collapseKey` applies to pi's own terminal overlay, not to the
  `rpi` client's window.
- `ask-cancel` returns `cancelled: True` from `Esc`, and the answers already given survive; `Ctrl-C`
  cancels the same way.
- `ask-fallback` walks one dialog per question on a host that lacks `ui.request` or returns a
  non-`QuestionnaireResult`; the walk includes Previous-question / All-questions navigation rows.

## How to get to it (user POV)

- A prompt that leaves a decision to you: the model calls `python`, the cell asks, and the window opens
  over the transcript.
- The same cell in the `rpi` client: the questionnaire appears as a floating box with the tabs in its
  head, drawn in the composer's reserved rows over the transcript (the transcript stays put; the composer
  is not visible behind it).
- pi's own terminal TUI renders the extension's tabbed overlay through `ctx.ui.custom`; the walked
  `select`/`input` dialogs belong to RPC hosts without the request channel.
- Cancelling is a user answer: the cell resumes and prints what it got.

## Driving it with smoke_questionnaire.py

Preconditions:

- `tools/doctor.py` exits 0 and an `rpi` client exists (doctor's client line is WARN-only: check it even
  when doctor exits 0).
- The client and the host are both **absolute** paths (`/workspace/pi/extensions/tui/target/release/rpi`
  and `/workspace/pi/extensions/tui/results/pi/pi`); the pty child `cd`s into a fixture directory before
  `exec`. (`smoke_questionnaire.py` absolutizes `--binary` itself, but a relative `--host` still fails.)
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
- **Coverage limits.** The probe covers the window/tabs, `←`/`→` walk, single-select advance, Space
  multi-select, Submit review and resume, the Submit-tab note, fold/unfold, Esc/Ctrl-C cancels, and
  float/transcript-invariance checks. It does not cover the walked `select`/`input` fallback or
  per-question notes; report those entry points as undriven unless another probe drives them.
- **Proof.** Keep the probe's stdout beside the run: it is the dialectic record of screen facts in
  order.

## Gotchas

- A relative `--host` fails as `could not start the host (…): No such file or directory`, even though the
  path resolves in your shell. `smoke_questionnaire.py` absolutizes `--binary` before exec, so a relative
  binary works in that probe, but pass both absolute paths by convention (other probes may not normalize
  them).
- `ask_user_question` is a **root-session** host function: a child session gets no contributor `hostFns`,
  so a cell that calls it in a child gets a Python `NameError`, not a refusal dialog.
- The window is drawn by the client, not by pi's own TUI. pi's own terminal TUI renders the extension's
  tabbed overlay through `ctx.ui.custom` (not walked dialogs); the walked `select`/`input` fallback is
  only for RPC hosts lacking `ui.request` or returning a non-`QuestionnaireResult`.
- A cancellation is data, not a failure: the host function returns `cancelled: True` with the answers
  already given, and the cell keeps running.
- The fold chord is fixed in the `rpi` client (`Ctrl+]`, with legacy `Ctrl+5` for terminals that send
  `0x1D`); the extension's `collapseKey` config applies to pi's own terminal overlay, so changing it per
  agent dir does not change the client chord the probe drives.
- An answer the probe types is a keystroke, not a value: the screen is read through the VT100 grid
  because the client paints diffs and one row can arrive in several writes.
