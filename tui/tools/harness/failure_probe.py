#!/usr/bin/env python3
"""C-11, amended by ticket 02 and ticket 03: how the client fails and how it leaves.

The current contract:
  - `escape` twice cancels a streaming turn: the first press flashes `Press esc again to stop...` and the
    second lands `Cancelled.`;
  - `ctrl+c` with text clears the composer and never exits;
  - `ctrl+c` on an empty composer quits and restores the terminal;
  - a dead host is reported in the transcript (`the pi host ...`) and the client stays up with it, its
    transcript kept (ticket 03's failure model).

    ./failure_probe.py --binary target/release/rpi
"""

import argparse
import contextlib
import os
import re
import signal
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home, workdir  # noqa: E402
from vt100 import Screen  # noqa: E402

ANSI = re.compile(rb"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[=>78]")
FRAME = b"\x1b[?2026h"
COLS, ROWS = 120, 40


def screen(buf):
	return " ".join(ANSI.sub(b" ", buf).decode("utf-8", "replace").split())


def grid(tty):
	sc = Screen(COLS, ROWS)
	sc.feed(tty.buf)
	return "\n".join("".join(cells).rstrip() for cells in sc.grid)


def drain(tty, quiet=0.15, limit=3.0):
	deadline = time.perf_counter() + limit
	while time.perf_counter() < deadline:
		if not tty.pump(quiet):
			return True
	return False


def wait_grid(tty, needle, patience=10.0):
	end = time.perf_counter() + patience
	text = ""
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		text = grid(tty)
		if needle in text:
			return True, text
	return False, text


def wait_gone(tty, needle, patience=5.0):
	end = time.perf_counter() + patience
	text = ""
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		text = grid(tty)
		if needle not in text:
			return True, text
	return False, text


def alive(pid):
	try:
		return Path(f"/proc/{pid}/stat").read_text().split(") ", 1)[1][0] != "Z"
	except OSError:
		return False


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	a = ap.parse_args()
	checks = []
	with fake_model(script="fake_model_corpus.py", pace_ms=25) as port, pi_home(port) as home, workdir() as cwd:
		stderr_log = Path(tempfile.mkdtemp(prefix="failure-probe-")) / "stderr.log"
		tty = Tty([str(Path(a.binary).resolve())], pi_env(home, {"PI_TUI_HOST": "pi --mode rpc " + " ".join(MODEL_ARGS)}), str(cwd),
		          cols=COLS, rows=ROWS, stderr=str(stderr_log))
		try:
			ready, text = wait_grid(tty, "fake/fake-model", 60)
			if not ready:
				checks.append(("the client became ready", False, text[-200:]))

			# 1. Double escape cancels a streaming turn, and the client stays usable afterwards.
			tty.send(b"CODE: show the frame function\r")
			streaming, text = wait_grid(tty, "Frame rendering", 15)
			checks.append(("the turn started streaming", streaming, text[-200:]))
			mark = len(tty.buf)
			tty.send(b"\x1b")
			armed, text = wait_grid(tty, "Press esc again to stop", 3)
			checks.append(("the first escape arms the cancel", armed, text[-200:]))
			tty.send(b"\x1b")
			wait_gone(tty, "Press esc again to stop", 3)
			# Wait past the full answer's streaming time: an aborted turn keeps its partial text and never
			# reaches the closing line, while an un-aborted one would have shown it by now.
			deadline = time.perf_counter() + 5
			while time.perf_counter() < deadline:
				tty.pump(0.05)
			text = grid(tty)
			aborted = "Frame rendering" in text and "tui-main-screen.ts" not in text
			checks.append(("the second escape aborts the turn", aborted, text[-400:]))

			# 2. ctrl+c clears the composer and does not exit.
			tty.send(b"draft text")
			typed, text = wait_grid(tty, "draft text", 3)
			checks.append(("the client is usable after an abort", typed, text[-200:]))
			tty.send(b"\x03")
			cleared, text = wait_gone(tty, "draft text", 3)
			checks.append(("ctrl+c does not exit the client", alive(tty.pid)))
			checks.append(("ctrl+c cleared the composer", cleared, text[-200:]))

			# 3. ctrl+c on an empty composer quits, and the terminal is given back.
			tty.send(b"\x03")
			deadline = time.perf_counter() + 5
			while time.perf_counter() < deadline and alive(tty.pid):
				tty.pump(0.05)
			checks.append(("ctrl+c on an empty composer exits", not alive(tty.pid)))
			checks.append(("the terminal is restored on exit", b"\x1b[?1049l" in tty.buf and b"\x1b[?1006l" in tty.buf))
		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			if alive(tty.pid):
				with contextlib.suppress(ProcessLookupError, PermissionError):
					os.kill(tty.pid, signal.SIGKILL)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, 0)
		with contextlib.suppress(OSError):
			import shutil
			shutil.rmtree(stderr_log.parent, ignore_errors=True)

	# 4. A dead host is reported in the transcript and the client keeps the tab (ticket 03).
	with tempfile.TemporaryDirectory() as scratch:
		child = Tty([str(Path(a.binary).resolve())],
		            {**os.environ, "PI_TUI_HOST": "sh -c 'echo {}; exec sleep 30'",
		             "PI_CODING_AGENT_DIR": str(Path(scratch) / "agent"),
		             "XDG_STATE_HOME": str(Path(scratch) / "state")},
		            scratch, cols=COLS, rows=ROWS, stderr=str(Path(scratch) / "cstderr.log"))
		try:
			time.sleep(1.5)
			kids = [int(p) for p in re.findall(r"^(\d+)", os.popen(f"pgrep -P {child.pid} || true").read(), re.M)] if os.popen("which pgrep").read().strip() else []
			for kid in kids:
				with contextlib.suppress(ProcessLookupError):
					os.kill(kid, 9)
			deadline = time.perf_counter() + 6
			while time.perf_counter() < deadline:
				child.pump(0.05)
			checks.append(("a dead host leaves the client up", alive(child.pid)))
			checks.append(("a dead host is reported in the transcript", "the pi host" in screen(child.buf)))
		finally:
			with contextlib.suppress(OSError):
				os.close(child.fd)
			if alive(child.pid):
				with contextlib.suppress(ProcessLookupError, PermissionError):
					os.kill(child.pid, signal.SIGKILL)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(child.pid, 0)

	failed = 0
	for name, ok, *detail in checks:
		print(("ok   " if ok else "FAIL ") + name)
		failed += 0 if ok else 1
		if not ok and detail:
			print("      ", detail[0])
	sys.exit(1 if failed else 0)


if __name__ == "__main__":
	main()
