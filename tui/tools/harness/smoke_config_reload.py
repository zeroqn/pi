#!/usr/bin/env python3
"""Does `[ui]` edited while the client runs land in the UI that is already on screen?

Starts the client on a pty with a throwaway agent directory, waits for its first frame, then writes
`[ui] background = "#ff00ff"` into `<agent-dir>/rpi/config.toml`. Four things have to turn up in the
bytes the client writes afterwards:

1. the painted field's colour, on a frame the write caused;
2. the status row's `config.toml reloaded`;
3. `ui.notifications: takes a /reload`, for the one setting a running UI cannot re-arm;
4. deleting the file, which puts every setting back to its default, the field included.

`--watch poll` runs the same checks with the file watcher off, which is how a mount where inotify events
never arrive behaves: the 500 ms poll is then the only mechanism, and the latency says so. `--agent-dir`
puts the config on a named filesystem — run it twice, on a local one and a virtiofs one, to compare. The
directory the script makes *inside* it is removed at the end (`--keep` leaves it); nothing the caller
names is ever deleted.

    ./smoke_config_reload.py --binary target/debug/rpi
    ./smoke_config_reload.py --binary target/debug/rpi --watch poll --agent-dir /home/dev/.pi/reload-test
"""

import argparse
import fcntl
import os
import pty
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time

MAGENTA = b"48;2;255;0;255"
FLASH = b"config.toml reloaded"
RELOAD_NOTE = b"takes a /reload"
CONFIG = os.path.join("rpi", "config.toml")
PATIENCE = 8.0


def mount_of(path):
    """Which filesystem `path` is on, by the longest mount point containing it."""
    best, kind = "", "?"
    with open("/proc/self/mounts") as mounts:
        for line in mounts:
            parts = line.split()
            if len(parts) >= 3 and path.startswith(parts[1]) and len(parts[1]) > len(best):
                best, kind = parts[1], parts[2]
    return f"{kind} at {best}"


def start(binary, agent, state, watch):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    env = dict(
        os.environ,
        TERM="xterm-256color",
        PI_CODING_AGENT_DIR=agent,
        XDG_STATE_HOME=state,
        # A host that says nothing, so nothing here depends on a provider or an extension.
        PI_TUI_HOST="sleep 100",
        RPI_CONFIG_WATCH=watch,
    )
    proc = subprocess.Popen(
        [binary], stdin=slave, stdout=slave, stderr=slave, env=env, cwd=agent, start_new_session=True
    )
    os.close(slave)
    return proc, master


def pump(master, buf, seconds):
    end = time.time() + seconds
    while time.time() < end:
        ready, _, _ = select.select([master], [], [], 0.02)
        if not ready:
            continue
        try:
            data = os.read(master, 1 << 16)
        except OSError:
            return
        if not data:
            return
        buf.extend(data)


def wait_for(master, buf, needle, since, seconds=PATIENCE):
    """How long after `since` the needle was in the stream, or None."""
    end = time.time() + seconds
    while time.time() < end:
        if needle in bytes(buf):
            return time.time() - since
        pump(master, buf, 0.02)
    return None


def run(args, failures):
    # A directory this script owns, on the filesystem `--agent-dir` names. The named directory itself is
    # never removed: pointing it at a real agent directory has to cost nothing but a subdirectory.
    agent = tempfile.mkdtemp(prefix="rpi-config-reload-", dir=args.agent_dir)
    state = os.path.join(agent, "state")
    config = os.path.join(agent, CONFIG)
    os.makedirs(os.path.dirname(config), exist_ok=True)
    os.makedirs(state, exist_ok=True)
    with open(config, "w") as f:
        f.write('[ui]\nbackground = "auto"\n')
    print(f"config: {config} on {mount_of(config)}; watch: {args.watch}")

    proc, master = start(args.binary, agent, state, args.watch)
    buf = bytearray()
    try:
        first = wait_for(master, buf, b"\x1b[?2026h", time.time(), seconds=60)
        if first is None:
            return failures + ["no frame was painted at all"]
        pump(master, buf, 1.0)
        if MAGENTA in bytes(buf):
            failures.append("the field was already magenta before the file said so")

        buf.clear()
        written = time.time()
        with open(config, "w") as f:
            f.write('[ui]\nbackground = "#ff00ff"\n')
        painted = wait_for(master, buf, MAGENTA, written)
        if painted is None:
            failures.append("the new [ui] background never painted")
        else:
            print(f"painted after {painted * 1000:.0f} ms")
        said = wait_for(master, buf, FLASH, written)
        if said is None:
            failures.append("the status row never said `config.toml reloaded`")
        else:
            print(f"flash after {said * 1000:.0f} ms")

        buf.clear()
        written = time.time()
        with open(config, "w") as f:
            f.write('[ui]\nbackground = "#ff00ff"\nnotifications = "off"\n')
        # The summary takes the row first, so this note waits out the flash's own 1.5 s.
        note = wait_for(master, buf, RELOAD_NOTE, written, seconds=PATIENCE + 2)
        if note is None:
            failures.append("ui.notifications changed and nothing said it needs /reload")
        else:
            print(f"note after {note * 1000:.0f} ms")

        buf.clear()
        written = time.time()
        os.remove(config)
        back = wait_for(master, buf, FLASH, written)
        if back is None:
            failures.append("deleting the file was not noticed")
        else:
            print(f"deletion noticed after {back * 1000:.0f} ms")
            # The frame that carries the flash is the one that repaints the field: frames before it are
            # still drawn with the settings the file had.
            stream = bytes(buf)
            if MAGENTA in stream[stream.rfind(FLASH) :]:
                failures.append("the field kept its colour after the file that set it was deleted")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
        if not args.keep:
            shutil.rmtree(agent, ignore_errors=True)
    return failures


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", required=True)
    ap.add_argument("--watch", default="event", choices=["event", "poll", "off"])
    ap.add_argument(
        "--agent-dir",
        metavar="DIR",
        help="a directory whose filesystem the config should land on: the throwaway agent directory is "
        "made inside it (default: a temp dir, which is the client's own HOME)",
    )
    ap.add_argument("--keep", action="store_true", help="leave the throwaway agent directory in place")
    args = ap.parse_args()
    failures = run(args, [])
    if failures:
        print("\nFAILED:")
        for failure in failures:
            print(" -", failure)
        return 1
    print(f"\nOK: the running UI took the new [ui] table on {args.watch}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
