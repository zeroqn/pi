# UI config reload

Editing `<agent-dir>/rpi/config.toml` while the client is already running changes the painted UI on the
next frame. A background re-read is observable in the stream: the new `[ui]` value paints, the status row
flashes `config.toml reloaded`, a setting the running UI cannot re-arm reports `takes a /reload`, and
deleting the file restores the defaults.

## Sub-features

- `reload-paint` paints a changed `[ui] background` value without restarting the client.
- `reload-flash` flashes `config.toml reloaded` on the status row when the file is re-read.
- `reload-note` reports `takes a /reload` for a running UI that cannot re-arm a changed setting such as
  `ui.notifications`.
- `reload-delete` notices deletion of `config.toml` and repaints the field with its default, not the
  deleted file's colour.
- `reload-watch-mode` is driven either by filesystem events (default) or by the 500 ms poll
  (`--watch poll`), so a mount without inotify events has a measured path.
- `reload-filesystem` can target a named filesystem with `--agent-dir`, creating and removing its own
  subdirectory inside it.

## How to get to it (user POV)

- Start `rpi` with an agent directory containing `rpi/config.toml`.
- While the client is on screen, edit `[ui]` in that file, for example change `background`.
- Watch the painted field change and the status row flash; change a setting that needs `/reload` and
  read the note.
- Delete the file and watch the field return to its default.

## Driving it with smoke_config_reload.py

Preconditions:

- `python3 .agents/skills/verify-pi-tui/tools/doctor.py` exits 0, and the evidence directory
  `.scratch/verify-tui/<stamp>-reload/` is created.
- The probe starts the client with a dummy host (`PI_TUI_HOST="sleep 100"`), so it needs no real host,
  no model, no kernel and no provider key. It creates a throwaway agent directory under `TMPDIR` (or
  under `--agent-dir`) and removes it unless `--keep` is given.

- **Drive the event-watch path.** Run:

  ```sh
  python3 tools/harness/smoke_config_reload.py \
    --binary /workspace/pi/extensions/tui/target/release/rpi \
    > .scratch/verify-tui/<stamp>-reload/smoke_config_reload.txt 2>&1
  ```

  Exit 0 and output with `config: .../rpi/config.toml on <fs>; watch: event`, latencies for `painted
  after`, `flash after`, `note after`, `deletion noticed after`, and the final line
  `OK: the running UI took the new [ui] table on event`. The probe fails (exit 1) if the field was
  already magenta before the edit, if the new background never paints, if the flash never appears, if
  the `/reload` note never appears, if deletion is not noticed, or if magenta survives the deletion
  frame.

- **Drive the poll fallback.** Run the same command with `--watch poll` and expect
  `OK: the running UI took the new [ui] table on poll`; the poll path takes up to the 500 ms poll
  interval plus the flash's own 1.5 s wait.

- **Put the config on a named filesystem.** Run the same command with
  `--agent-dir /home/dev/.pi` (or another disposable directory). The probe creates its own
  `rpi-config-reload-*` directory inside that path, prints `on <fstype> at <mount>`, and removes only
  its own subdirectory. Use `--keep` to inspect it, then remove the printed path yourself.

- **Record the proof.** Redirect the probe output to `probe.txt` and write `evidence.md` beside it with
  the feature ID, exact command, exit code, watch mode, filesystem line, client version
  (`/workspace/pi/extensions/tui/target/release/rpi --version`), and revision with `+dirty` when the tree
  is dirty.

## Gotchas

- The probe sets `PI_TUI_HOST="sleep 100"` itself; do not pass a real host or expect `--host` flag. It
  starts no model and no pi host.
- `--agent-dir DIR` never removes or writes anything in `DIR` itself except its own
  `rpi-config-reload-*` subdirectory. Still prefer a disposable directory; never point `--keep` cleanup
  at a real agent directory by hand.
- A virtiofs mount may not deliver inotify events. Run `--watch poll` there, and record which mount the
  config was on from the probe's own `config: ... on <fstype> at <mount>` line.
- `ui.notifications` changed while the client runs reports `takes a /reload`; the running UI cannot
  re-arm that notifier. The probe waits out the 1.5 s flash before looking for the note.
- The probe's log is written to stdout only at the end of `run`; a hang leaves no partial table. Kill the
  probe you started by its pid, never by `pkill -f rpi`.
- The agent directory path is `<agent-dir>/rpi/config.toml`, not `<agent-dir>/config.toml`.
