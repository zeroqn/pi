# Measurement harness

Ticket 02 of the `tui-rust` map (`.scratch/tui-rust/`). Measures what the TUI costs — frames, CPU,
bytes, echo latency — against **either** binary, on the same box, so that every later ticket has a
gate and `.scratch/tui-maki/acceptance.md`'s checks have a recorded run.

Derived from Pi-Bolt's `bench/` (MIT, same upstream): `harness.py`, `fake_model.py`,
`fake_model_stress.py`, `long_transcript.py`, `long_answer.py`, `pauses.py` and `fixtures/` are
copies, kept here so no run depends on the Pi-Bolt tree. Local additions: `run-under-load.sh`.

## What a run does

Each run starts its own scripted model server on a free port and its own throwaway
`PI_CODING_AGENT_DIR`, so the caller's pi configuration, extensions and model store cannot affect a
number. `long_transcript.py` writes a synthetic session of N entries (thinking, Markdown, bash calls,
~2.6 KB an entry), starts pi on a pty at 200x50, continues that session, and streams a paced answer
while counting:

| Quantity | Source |
|---|---|
| frames | occurrences of `\x1b[?2026h` (synchronized update begin) in the pty stream |
| fps | frames / wall time of the stream |
| cpu_s | sum over `/proc/<pid>/task/*/schedstat` |
| kb_written | bytes pi wrote to the pty |
| echo latency | `--keys`: time from writing a key to the pty until the frame that shows it |
| per-frame ms | `pauses.py` (gap between screen updates) |

## Use

```sh
# fullscreen and regular, 1 000 and 4 000 entries, a 60 000-character answer, echo measured
python3 long_transcript.py --build pi=pi --entries 1000,4000 --mode fullscreen,regular \
  --size 60000 --keys --json ../../../../.scratch/tui-rust/results/<date>-<arm>.jsonl

# the same under CPU contention: pi pinned to core 0, a burner on core 0 too
./run-under-load.sh 0 python3 long_transcript.py --build pi=pi --entries 4000 --cpus 0 --keys

# the answer alone: CPU per streamed character, no long transcript
python3 long_answer.py --build pi=pi --sizes 5000,60000

# the longest stretch with no write while the screen should be drawing, and GC pauses
python3 pauses.py --build pi=pi --scenario answer --gc
```

`--build` is repeatable and takes `name=command`, so the Rust client is measured by the same tool:

```sh
python3 long_transcript.py --build pi=pi --build client=extensions/tui/target/release/rpi \\
  --entries 4000 --keys
```

## The client's own settings

`smoke_config_reload.py` is not a measurement: it proves `[ui]` edited while the client runs lands in
the UI that is already on screen — the painted field, the status row, a `/reload`-only setting that
says so, and a deleted file putting the defaults back. `--watch poll` runs it with the watcher off,
which is how a mount that fires no inotify events behaves, and `--agent-dir` puts the config on a named
filesystem, so a run says which mount it proved; the directory the script makes inside it is its own and
is removed at the end (`--keep` leaves it), so nothing the caller names is ever written or deleted:

```sh
python3 smoke_config_reload.py --binary ../target/debug/rpi --agent-dir ~/.pi
python3 smoke_config_reload.py --binary ../target/debug/rpi --agent-dir ~/.pi --watch poll
```

`retry_probe.py` is not a measurement either: it proves a turn pi retried leaves one answer. Its model
(`fake_model_retry.py`) ends the first answer without `finish_reason`, which pi reads as "Stream ended
without finish_reason" and retries; the attempt that died keeps its place in pi's raw history and is
omitted from the projection, so the client must show the answer once. Five checks, each read from an
artefact rather than from the screen: the VT100 grid shows one answer, pi's own log holds both attempts
and the `context_edit` that omits the first, the client's log holds one, and the archive holds the one
it dropped. It fails on a client that mirrors the raw rows, so it is a gate and not a story:

```sh
./retry_probe.py --binary ../target/debug/rpi
```

## Rules this harness exists to enforce

1. **A check without a recorded run fails** (`.scratch/tui-maki/acceptance.md`). Append each run to
   `.scratch/<effort>/results/<date>-<arm>.md` (v1's runs are in `.scratch/tui-rust/results/`) with the box,
   both binaries and the commit.
2. **Never carry a number across machines.** Baseline and client are measured in the same session on
   the same box, unpacked and page-cache-warm (`harness.py` does the warming).
3. **Contention is part of the measurement.** `run-under-load.sh` makes "under load" a repeatable
   state rather than a story about three cargo builds.
