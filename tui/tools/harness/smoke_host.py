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
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home, workdir  # noqa: E402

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
    ap.add_argument("--timeout", type=float, default=60.0)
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
        tty = Tty([a.binary], pi_env(home, {"PI_TUI_HOST": host}), str(cwd), cols=120, rows=40)
        try:
            # The client paints its chrome before the host answers `get_state`, and a prompt typed then waits
            # in the editor instead of running. The composer's placeholder is drawn only after that answer, and
            # on a cold runner whose AOT host reconstructs itself it can take a minute or more — measured
            # 2026-12-08: Gate 2's whole 60 s needle ran out on a spinner-only screen, because the prompt had
            # never been sent. `smoke_questionnaire.py` waits the same way, with its own longer bound.
            ready = "Ask pi to"
            deadline = time.time() + a.startup
            while time.time() < deadline and ready not in text_of(tty.buf):
                tty.pump(0.05)
            if ready not in text_of(tty.buf):
                print(f"FAILED: the client never became ready within {a.startup:g} s; screen tail:")
                print(text_of(tty.buf)[-600:])
                sys.exit(1)
            tty.pump(0.5)
            tty.send(a.prompt.replace(" ", " ").encode() + b"\r")
            deadline = time.time() + a.timeout
            seen = False
            while time.time() < deadline:
                tty.pump(0.05)
                if a.needle.encode() in text_of(tty.buf).encode():
                    seen = True
                    break
            tty.send(b"\x03\x04")  # clear (ctrl+c), then exit (ctrl+d): ticket 02 D6
            end = time.time() + 1.0
            while time.time() < end:
                if not tty.pump(0.05):
                    break
        finally:
            with contextlib.suppress(OSError):
                os.close(tty.fd)
            with contextlib.suppress(ChildProcessError, OSError):
                os.waitpid(tty.pid, os.WNOHANG)
        screen = text_of(tty.buf)
        if not seen:
            print("FAILED: the answer never appeared; screen tail:")
            print(screen[-600:])
            sys.exit(1)
        print(f"ok: {a.needle!r} rendered from a live RPC host ({len(tty.buf)} bytes, {tty.buf.count(b'\x1b[?2026h')} frames)")
        print("screen tail:", " ".join(screen.split())[-200:])


if __name__ == "__main__":
    main()
