#!/usr/bin/env python3
"""The `@`-mention list against a live host: `@` lists the directory, a prefix narrows it, Enter inserts,
and the Enter after that sends.

Ticket 09 of `.scratch/tui-rust-v2/map.md`, the client half. The candidates come from the file index every
other ranking in the client already shares (the one `ctrl+s` lists), so this passes with no `fd` on PATH.

Read through `vt100.Screen` rather than stripped ANSI: the client repaints only what changed, so the bytes
after a keystroke name no row — the grid does.

    ./mention_probe.py --binary target/release/rpi
"""

import argparse
import contextlib
import os
import signal
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, done, fake_model, pi_env, pi_home, workdir  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS = 100
ROWS = 30
FIXTURE = "fixture/"


def rows_of(tty):
	"""The screen as the user sees it: the whole pty stream replayed into a grid."""
	screen = Screen(COLS, ROWS)
	screen.feed(tty.buf)
	return ["".join(cells).rstrip() for cells in screen.grid]


def drain(tty, quiet=0.2, limit=3.0):
	"""Every byte the client has written, not just the first 64 KB of it.

	A full frame of the splash repaints more than one `os.read` returns, and the composer's rows are
	painted last: reading once shows the frame before the keystroke and blames the client for it.
	"""
	deadline = time.perf_counter() + limit
	while time.perf_counter() < deadline:
		if not tty.pump(quiet):
			return


def read(tty, pause=0.6):
	time.sleep(pause)
	drain(tty)
	return rows_of(tty)


def find(rows, needle):
	"""The first row holding {needle}, or None."""
	return next((row for row in rows if needle in row), None)


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--timeout", type=float, default=30.0)
	# The host this probe drives: a release is verified against the host it ships, not against whatever
	# `pi` is on this machine's PATH.
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	a = ap.parse_args()
	checks = []
	with fake_model() as port, pi_home(port) as home, workdir() as cwd:
		host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
		env = pi_env(home, {"PI_TUI_HOST": f"{host} {' '.join(MODEL_ARGS)}"})
		# Absolute: the pty child changes into the fixture directory before `exec`, so a relative path
		# from the caller's shell names a file that is not there, and the pty then echoes keys nobody reads.
		tty = Tty([str(Path(a.binary).resolve())], env, str(cwd), cols=COLS, rows=ROWS)
		try:
			deadline = time.time() + 30
			while time.time() < deadline and b"\x1b[?2026h" not in tty.buf:
				tty.pump(0.05)
			time.sleep(2.0)
			# (`time.perf_counter()`, not `time.time()`: `settle` counts with the monotonic clock, and a
			# deadline from the epoch one never arrives.)
			tty.settle(0.3, time.perf_counter() + 3)

			# 1. `@` alone lists what is in the directory, the way pi's readdir branch answers.
			tty.send(b"@")
			rows = read(tty)
			checks.append(("@ lists the directory", find(rows, FIXTURE) is not None, rows))

			# 2. A prefix narrows it, and the row names the file and the path it inserts.
			tty.send(b"fixture/tu")
			rows = read(tty)
			checks.append(("a prefix narrows to the file", find(rows, "tui.ts") is not None, rows))
			checks.append(("the row carries its path", find(rows, "fixture/tui.ts") is not None, rows))

			# 3. Enter accepts the row and leaves the token, with the space a file takes, in the box.
			tty.send(b"\r")
			rows = read(tty)
			checks.append(("@fixture/tui.ts is in the box", find(rows, "@fixture/tui.ts") is not None, rows))

			# 4. The list is shut after the insert, so the next Enter is the composer's send.
			tty.send(b"\r")
			text = ""
			deadline = time.time() + a.timeout
			while time.time() < deadline:
				rows = read(tty, 0.1)
				text = "\n".join(rows)
				if done(1) in text:
					break
			checks.append(("Enter after an insert sends", done(1) in text, rows))

			# 5. Esc shuts the list and keeps the token in the box.
			tty.send(b"\x15")  # ctrl+u: kill to line start
			time.sleep(0.3)
			tty.send(b"@fixture/")
			opened = read(tty)
			tty.send(b"\x1b")
			rows = read(tty, 0.4)
			checks.append(
				(
					"Esc shuts the list and keeps the mention",
					find(opened, "agent-session.ts") is not None
					and find(rows, "agent-session.ts") is None
					and find(rows, "@fixture/") is not None,
					rows,
				)
			)

			tty.send(b"\x15\x03\x04")
			time.sleep(0.3)
		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			# Killed rather than asked to leave: a probe that ends with a client still holding the pty
			# leaves a process behind, and a caller reading this run's output waits for it.
			with contextlib.suppress(ProcessLookupError, PermissionError):
				os.kill(tty.pid, signal.SIGKILL)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, 0)

	failed = 0
	for name, ok, *detail in checks:
		print(("ok   " if ok else "FAIL ") + name)
		failed += 0 if ok else 1
		if not ok and detail:
			print("      screen:")
			for row in detail[0]:
				print("      |" + row)
	sys.exit(1 if failed else 0)


if __name__ == "__main__":
	main()
