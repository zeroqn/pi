#!/usr/bin/env python3
"""The questionnaire's answer round trip, driven the way a user drives it.

`ask_user_question` is a code-mode host function: a cell suspends on it, the extension asks through pi's
dialog sub-protocol (`extension_ui_request`), and the cell resumes with the answer. This script types a
prompt that makes the model call `python` with a cell that asks, answers the two dialogs the client draws,
and checks that the cell printed its result — so the round trip is proven through the client, not through a
bare RPC harness that answers the wire directly.

    ./smoke_questionnaire.py --binary target/release/rpi

`--host` is the program to run (default `$PI_TUI_HOST`, else `pi`); `--mode rpc` and the fake model are
appended. The host must carry code-mode, host-bridge and ask-user-question — the AOT host this checkout
builds does, which is what the dev shell puts in `PI_TUI_HOST`.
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


def screen(buf):
	return ANSI.sub(b" ", buf).decode("utf-8", "replace")


def wait_for(tty, needle, timeout, since=0):
	"""Wait for text on the screen (written after `since`)."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		tty.pump(0.05)
		if needle in screen(tty.buf[since:]):
			return True
	return False


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	a = ap.parse_args()
	host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
	host = f"{host} {' '.join(MODEL_ARGS)}"
	with fake_model(script="fake_model_questionnaire.py") as port, pi_home(port) as home, workdir() as cwd:
		# The run happens in a throwaway project directory, so the binary is named absolutely.
		tty = Tty([os.path.abspath(a.binary)], pi_env(home, {"PI_TUI_HOST": host}), str(cwd), cols=120, rows=40)
		checks = []
		try:
			if not wait_for(tty, "Ask pi to", 60):
				raise SystemExit("the client painted nothing: " + " ".join(screen(tty.buf).split())[-300:])

			# 1. A cell asks a single-select question: the client draws the question and every option.
			start = len(tty.buf)
			tty.send(b"ASKCELL\r")
			ok = wait_for(tty, "Which storage engine?", 60, start)
			rendered = screen(tty.buf[start:])
			ok = ok and "Type something." in rendered and "Postgres — A real server." in rendered
			checks.append(("select dialog shows the question and its options", ok))
			if not ok:
				checks.append(("the rest of the run", False))
				raise SystemExit(report(checks, screen(tty.buf)[-800:]))

			# 2. Answer it (Postgres is the second row, so the answer is not the default), and the cell's
			#    next question is a multi-select one: pi's fallback asks it through `input`, with the option
			#    table and the instruction line in the dialog's title.
			mark = len(tty.buf)
			tty.send(b"\x1b[B")
			time.sleep(0.15)
			tty.send(b"\r")
			ok = wait_for(tty, "Which features?", 60, mark)
			rendered = screen(tty.buf[mark:])
			ok = ok and "Metrics — prometheus" in rendered and "numbers of all that apply" in rendered
			checks.append(("multi-select dialog shows its options and the instruction", ok))
			if not ok:
				checks.append(("the rest of the run", False))
				raise SystemExit(report(checks, screen(tty.buf)[-800:]))

			# 3. Answer with two indices, and the cell resumes with both answers.
			mark = len(tty.buf)
			tty.send(b"1,2\r")
			ok = wait_for(tty, "CELLANSWER False ['Postgres', 'WAL, Backup']", 60, mark)
			checks.append(("the cell resumed with both answers", ok))

			# 4. Declining is data, not a hang: Esc on the question cancels the questionnaire and the cell
			#    returns with `cancelled: True`.
			tty.settle(1.0, time.time() + 30)
			mark = len(tty.buf)
			tty.send(b"CANCEL\r")
			if not wait_for(tty, "Which storage engine?", 60, mark):
				checks.append(("the second cell's dialog", False))
			else:
				tty.send(b"\x1b")
				ok = wait_for(tty, "CELLANSWER True []", 60, mark)
				checks.append(("Esc cancels the questionnaire and the cell returns", ok))
		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, os.WNOHANG)

	sys.exit(report(checks, screen(tty.buf)[-1200:]))


def report(checks, tail):
	failed = 0
	for name, ok in checks:
		print(f"{'ok  ' if ok else 'FAIL'} {name}")
		if not ok:
			failed += 1
	if failed:
		print("   screen:", " ".join(tail.split())[-600:])
	return 1 if failed else 0


if __name__ == "__main__":
	main()
