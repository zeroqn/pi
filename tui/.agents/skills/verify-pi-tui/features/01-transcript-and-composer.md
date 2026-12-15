# Transcript and composer

A user types a prompt in the composer and the model's answer paints in the transcript; `@` opens a
mention and path-completion list over the composer; and the client's keys scroll the transcript, copy a
selection, cancel a streaming turn, clear the composer and exit without leaving the terminal broken.

## Sub-features

- `transcript-render` sends a prompt to the host and paints the answer in the transcript; the composer
  placeholder `Ask pi to` and the status row's model name mark readiness (`smoke_host.py`).
- `mention-list` opens a list on `@`, narrows on a prefix, accepts a row with Enter, keeps the token on
  Esc, and sends on the Enter that follows an insert (`mention_probe.py`).
- `path-completion` lists the working directory's own entries on `@`, including hidden entries; a prefix
  reaches nested files from the index, Tab inserts the `@path`, and a path with a space inserts inside
  quotes (`completion_probe.py`).
- `transcript-scroll` moves the viewport with PageUp/PageDown, draws the scrollbar thumb, and re-arms
  tail-follow when the last row is reached (`scroll_probe.py`).
- `mouse-select-copy` requests mouse capture, scrolls on wheel, copies a drag selection as an OSC 52
  write, and copies the selected text verbatim (`selection_probe.py`).
- `abort-clear-exit` cancels a streaming turn on a second Esc (the first flash reads `Press esc again to
  stop...`), clears the composer on Ctrl+C while text is present without exiting, quits on Ctrl+C with an
  empty composer, restores the terminal, and reports a dead host in the transcript while keeping the
  client up (`failure_probe.py`).
- `paste-keybindings` collapses a bracketed paste and honours a remapped `tui.input.submit`
  (`probe_composer.py`; not re-run).
- `retry-omission` does not paint an attempt pi omits from its projection (`omission_probe.py`; not
  re-run).

## How to get to it (user POV)

- Launch `rpi` in a project directory, or `rpi --resume <path>`; the composer waits under the transcript.
- Type a prompt and press Enter; the model's answer streams into the transcript.
- Type `@` at the start of a token to list the working directory; type a prefix to reach nested files;
  accept a row with Enter or Tab, or press Esc to close the list while keeping the token.
- Scroll with PageUp/PageDown or the wheel, drag with the mouse to select and copy, press Esc twice to
  cancel a running turn, Ctrl+C to clear the composer, and Ctrl+C on an empty composer to exit.
- Run `/help` for the full keybindings list, `/tree` for the session tree, `/usage` for token usage, and
  `/model` for the model picker.

## Driving it with smoke_host.py, mention_probe.py, completion_probe.py, scroll_probe.py and selection_probe.py

Preconditions:

- `python3 .agents/skills/verify-pi-tui/tools/doctor.py` exits 0, and the evidence directory
  `.scratch/verify-tui/<stamp>-transcript/` is created.
- Work from `/workspace/pi/extensions/tui`; pass absolute paths for the client and host.

- **Send a prompt and render the answer.** Run:

  ```sh
  python3 tools/harness/smoke_host.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-transcript/smoke_host.txt 2>&1
  ```

  Exit 0 and a line `ok: 'Done' rendered from a live RPC host (<n> bytes, <n> frames)`. The probe starts a
  fake model, waits for the ready placeholder or `fake/fake-model`, types `PLAIN: describe the render
  path`, and waits for `Done`.

- **Drive the `@` mention list over a live host.** Run:

  ```sh
  python3 tools/harness/mention_probe.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    --host /workspace/pi/extensions/tui/results/pi/pi \
    > .scratch/verify-tui/<stamp>-transcript/mention_probe.txt 2>&1
  ```

  Exit 0 and six `ok` lines: `@ lists the directory`, `a prefix narrows to the file`, `the row carries
  its path`, `@fixture/tui.ts is in the box`, `Enter after an insert sends`, and `Esc shuts the list and
  keeps the mention`. The probe's working directory is a throwaway copy of `tools/harness/fixtures/`, and
  it reads the screen through `vt100.Screen`.

- **Drive path completion without a host.** Run:

  ```sh
  python3 tools/harness/completion_probe.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    > .scratch/verify-tui/<stamp>-transcript/completion_probe.txt 2>&1
  ```

  Exit 0 and seven `ok` lines: `@ opens the popup`, `hidden entries are listed`, `a nested file is
  offered`, `a prefix narrows to the file`, `Tab inserted an @ mention`, `a quoted token survives a
  space`, and `the insert is quoted`. The probe replays a handshake plus an empty transcript through
  `PI_TUI_REPLAY`, with a throwaway tree containing directories, nested files and a path with a space.

- **Measure scrollback.** Run:

  ```sh
  python3 tools/harness/scroll_probe.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi --messages 200 --page 3 \
    > .scratch/verify-tui/<stamp>-transcript/scroll_probe.txt 2>&1
  ```

  Exit 0; the report prints `messages 200 pairs (400 entries)`, `page scroll [...] bytes per press` with
  each row cost under the C-13 budget (`<= 300 B per scrolled row`), `scrollbar drawn`, and `pinned at
  tail <n> bytes for one further page-down (< 200: follow re-armed)`. The client replays a handshake plus
  the synthetic `get_messages` transcript through `PI_TUI_REPLAY`.

- **Drive mouse selection and copy.** Run:

  ```sh
  python3 tools/harness/selection_probe.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi --messages 20 \
    > .scratch/verify-tui/<stamp>-transcript/selection_probe.txt 2>&1
  ```

  Exit 0 and four `ok` lines: `mouse capture requested`, `wheel scrolled`, `drag produced an OSC 52
  write`, and `the clipboard payload is the selected text`. The OSC 52 sequence is written with an ST
  terminator, and the probe also prints the decoded selection preview (`selected: ...`).

- **Drive failure, clearing and exit.** Run inside the dev shell (the probe sets its host line to
  `pi --mode rpc`, so `pi` on PATH must be the host to prove):

  ```sh
  python3 tools/harness/failure_probe.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    > .scratch/verify-tui/<stamp>-transcript/failure_probe.txt 2>&1
  ```

  Exit 0 and ten `ok` lines: `the turn started streaming`, `the first escape arms the cancel`, `the
  second escape aborts the turn`, `the client is usable after an abort`, `ctrl+c does not exit the
  client`, `ctrl+c cleared the composer`, `ctrl+c on an empty composer exits`, `the terminal is restored
  on exit`, `a dead host leaves the client up`, and `a dead host is reported in the transcript`.

- **Record the proof.** Redirect each probe's stdout to `probe.txt` and write `evidence.md` beside it
  with the feature ID, exact command, exit code, client version
  (`/workspace/pi/extensions/tui/target/release/rpi --version`), host version
  (`/workspace/pi/extensions/tui/results/pi/pi --version`, or note the replay host), and revision
  (`git -C /workspace/pi/extensions rev-parse --short HEAD`, adding `+dirty` when
  `git -C /workspace/pi/extensions status --porcelain` is non-empty).

- **Paste, keymap and omission entry points (not re-run).** Run
  `python3 tools/harness/probe_composer.py --binary /workspace/pi/extensions/tui/target/release/rpi` and
  `python3 tools/harness/omission_probe.py --binary /workspace/pi/extensions/tui/target/release/rpi` (add
  `--script fake_model_length.py` for the length scenario). Report them as unverified until re-driven.

## Gotchas

- Always pass absolute paths to `--binary` and `--host`. The pty child changes into the fixture directory
  before `exec`, so a relative path fails with `No such file or directory`.
- The replay probes (`scroll_probe.py`, `selection_probe.py`, `completion_probe.py`) set
  `PI_TUI_REPLAY` and `PI_TUI_REPLAY_PACE_MS` themselves. Their fixture answers all four handshake
  requests; a replay with only `get_messages` paints startup warning toasts over the screen.
- `Ctrl+C` clears the composer while it holds text and quits when it is empty. `Ctrl+U` scrolls the
  transcript back half a page, not the composer's line; use `Ctrl+C` to clear a test draft.
- `Esc` twice cancels a running turn; the first press only flashes `Press esc again to stop...`. The
  cancelled partial answer is kept, and the full answer's closing line never appears.
- A dead host is reported in the transcript (`the pi host ...`) and the client stays up with its
  transcript; it does not exit (ticket 03's failure model). The probe checks that it stays up and names
  the death.
- `@` alone lists the working directory's own entries, directories first and hidden files included; a
  prefix is what reaches nested files from the index. `Tab` and `Enter` both accept the highlighted row,
  and an accepted mention does not send the prompt.
- `mention_probe.py` resolves `--binary` itself, but still pass the absolute path; it accepts `--host` and
  defaults to `PI_TUI_HOST` or `pi`.
- Read the screen through `vt100.Screen`; stripping ANSI from the byte stream shows diff bytes from
  earlier frames, not the current row. The OSC 52 clipboard sequence uses an ST (`ESC \\`) terminator.
