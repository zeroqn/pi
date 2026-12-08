#!/usr/bin/env python3
"""End-to-end smoke test: the Rust client spawned `pi --mode rpc` and rendered its answer.

Starts a scripted model and a throwaway `PI_CODING_AGENT_DIR`, launches the client in a pty with the
host command pointing at that model, types a prompt, and waits for the model's answer to appear in the
client's own output. Exit status 1 if it does not.

    ./smoke_host.py --binary target/release/rpi
"""

import argparse
import contextlib
import os
import re
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home, workdir  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS, ROWS = 120, 40
READY = "Ask pi to"
# The status row after the handshake: the alternative to a placeholder that cycles.
MODEL_NAME = "fake/fake-model"
BRAILLE = "\u2800\u2801\u2802\u2803\u2804\u2805\u2806\u2807\u2808\u2809\u280a\u280b\u280c\u280d\u280e\u280f"

ANSI = re.compile(rb"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[=>78]")


def text_of(buf):
    return ANSI.sub(b" ", buf).decode("utf-8", "replace")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", required=True)
    ap.add_argument(
        "--host",
        default="pi",
        help="the pi the client should spawn; a directory means the `pi` inside it (default: pi on PATH)",
    )
    ap.add_argument("--prompt", default="PLAIN: describe the render path")
    ap.add_argument("--needle", default="Done")
    ap.add_argument("--timeout", type=float, default=120.0)
    ap.add_argument(
        "--idle",
        type=float,
        default=60.0,
        help="seconds to wait for the status row to stop animating before the prompt is typed",
    )
    ap.add_argument(
        "--startup",
        type=float,
        default=180.0,
        help="seconds to wait for the composer, which the client draws once the host has answered get_state",
    )
    a = ap.parse_args()
    # A release directory stages `pi` beside its assets; accepting the directory keeps the caller from having
    # to know that, and a wrong guess here shows up as the client's own `NotFound` on screen.
    if os.path.isdir(a.host):
        a.host = os.path.join(a.host, "pi")
    with fake_model(script="fake_model_corpus.py") as port, pi_home(port) as home, workdir() as cwd:
        host = f"{a.host} --mode rpc {' '.join(MODEL_ARGS)}"
        # The same insulation Gate 3 needs: the search daemon is not what a turn proves, and a runner without
        # `zg` on PATH can stall the host's startup on it.
        env = pi_env(home, {"PI_TUI_HOST": host, "ZVEC_GREP_PI_AUTOINDEX": "0"})
        # The client's own log, at `info`: its driver writes the connect failure there, which the transcript
        # notice only says in prose.
        env.setdefault("RUST_LOG", "info")
        client_log = Path(tempfile.mkdtemp(prefix="smoke-host-")) / "client-stderr.log"
        tty = Tty(
            # Absolute: the child changes into its workdir before it execs, so a relative path is not found.
            [os.path.abspath(a.binary)],
            env,
            str(cwd),
            cols=COLS,
            rows=ROWS,
            stderr=str(client_log),
        )
        screen = Screen(COLS, ROWS)
        fed = 0

        def sync():
            nonlocal fed
            screen.feed(tty.buf[fed:])
            fed = len(tty.buf)

        def pump(seconds):
            deadline = time.time() + seconds
            while time.time() < deadline:
                tty.pump(0.05)
                sync()

        def spinning():
            return any(any(ch in line for ch in BRAILLE) and "[" in line for line in screen.lines())

        def rows():
            return [line.rstrip() for line in screen.lines() if line.strip()]

        try:
            # The client paints its chrome before the host answers `get_state`, and a prompt typed then waits
            # in the editor instead of running. The composer's placeholder is drawn only after that answer, and
            # on a cold runner whose AOT host reconstructs itself it can take a minute or more — measured
            # 2026-12-08: Gate 2's whole needle wait ran out on a screen that had never shown a turn.
            deadline = time.time() + a.startup
            while time.time() < deadline and READY not in screen.text() and MODEL_NAME not in screen.text():
                tty.pump(0.05)
                sync()
            if READY not in screen.text() and MODEL_NAME not in screen.text():
                print(f"FAILED: the client never became ready within {a.startup:g} s")
                for line in rows()[-12:]:
                    print("   ", line)
                if client_log.exists():
                    print("   client stderr (last 12 lines):")
                    for line in client_log.read_text(errors="replace").splitlines()[-12:]:
                        print("   ", line)
                sys.exit(1)
            # And nothing may be running: a prompt typed while a turn or its background work animates the
            # status row is queued, and a queue that waits on work that has already ended is how the first
            # run of this gate painted nothing.
            quiet_since = None
            deadline = time.time() + a.idle
            while time.time() < deadline:
                pump(0.1)
                if spinning():
                    quiet_since = None
                elif quiet_since is None:
                    quiet_since = time.time()
                elif time.time() - quiet_since >= 0.8:
                    break
            tty.send(a.prompt.replace(" ", " ").encode() + b"\r")
            seen = False
            deadline = time.time() + a.timeout
            while time.time() < deadline:
                pump(0.05)
                if a.needle in screen.text():
                    seen = True
                    break
            # The screen as it stands *before* the quit keys: those clear it, and a failure needs to show what
            # the user would have seen.
            final = rows()
            final_spinning = spinning()
            final_holding = a.prompt in screen.text()
            tty.send(b"\x03\x04")  # clear (ctrl+c), then exit (ctrl+d): ticket 02 D6
            pump(1.0)
        finally:
            with contextlib.suppress(OSError):
                os.close(tty.fd)
            with contextlib.suppress(ChildProcessError, OSError):
                os.waitpid(tty.pid, os.WNOHANG)
        if not seen:
            print(f"FAILED: {a.needle!r} never appeared within {a.timeout:g} s; the screen said:")
            for line in final[-14:]:
                print("   ", line)
            print(f"   (spinner running: {final_spinning}; composer holding text: {final_holding})")
            if client_log.exists():
                print("   client stderr (last 12 lines):")
                for line in client_log.read_text(errors="replace").splitlines()[-12:]:
                    print("   ", line)
            sys.exit(1)
        print(f"ok: {a.needle!r} rendered from a live RPC host ({len(tty.buf)} bytes, {tty.buf.count(b'\x1b[?2026h')} frames)")
        print("screen tail:", " ".join(screen.text().split())[-200:])


if __name__ == "__main__":
    main()
