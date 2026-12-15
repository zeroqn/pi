#!/usr/bin/env python3
"""The furniture, against a live host: the picker, the palette popup, and the routed built-ins.

The host is `pi --mode rpc` with a scripted model (stock pi or this tree's host), so the checks are
the client's own behaviour over the real protocol:

  - ctrl+l opens the model picker over `get_available_models`; `*` unfolds providers and a model lists
  - typing `/mo` lists `/model` with its description, from the palette's built-in table
  - `/help` runs the client's own keybindings modal
  - `/tree` routes to `get_tree` and opens the Session Tree panel
  - `/usage` opens the token usage modal

    ./furniture_probe.py --binary target/release/rpi [--host results/pi/pi]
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
from vt100 import Screen  # noqa: E402

ANSI = re.compile(rb"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[=>78]")
COLS, ROWS = 120, 40


def rows_of(tty):
	screen = Screen(COLS, ROWS)
	screen.feed(tty.buf)
	return ["".join(cells).rstrip() for cells in screen.grid]


def drain(tty, quiet=0.15, limit=3.0):
	deadline = time.perf_counter() + limit
	while time.perf_counter() < deadline:
		if not tty.pump(quiet):
			return True
	return False


def wait_for(tty, needle, patience=10.0):
	end = time.perf_counter() + patience
	text = ""
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		text = "\n".join(rows_of(tty))
		if needle in text:
			return True, text
	return False, text


def wait_row(tty, predicate, patience=10.0):
	end = time.perf_counter() + patience
	text = ""
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		rows = rows_of(tty)
		text = "\n".join(rows)
		if any(predicate(row) for row in rows):
			return True, text
	return False, text


def wait_gone(tty, needle, patience=5.0):
	end = time.perf_counter() + patience
	text = ""
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		text = "\n".join(rows_of(tty))
		if needle not in text:
			return True, text
	return False, text


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	ap.add_argument("--timeout", type=float, default=30.0)
	a = ap.parse_args()
	checks = []
	with fake_model(script="fake_model_corpus.py") as port, pi_home(port) as home, workdir() as cwd:
		host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
		host = f"{host} {' '.join(MODEL_ARGS)}"
		tty = Tty([str(Path(a.binary).resolve())], pi_env(home, {"PI_TUI_HOST": host}), str(cwd), cols=COLS, rows=ROWS)
		try:
			ready, text = wait_for(tty, "fake/fake-model", 60)
			if not ready:
				checks.append(("the client became ready", False, text[-300:]))

			# 1. the model picker. The list only fills as `get_available_models` answers; providers
			#    start folded, so `*` unfolds them before looking for the model row.
			tty.send(b"\x0c")  # ctrl+l
			opened, text = wait_for(tty, "Enter select", 15)
			checks.append(("ctrl+l opened the model picker", opened and "fake" in text, text[-300:]))
			tty.send(b"*")
			listed, text = wait_row(
				tty, lambda row: "fake-model" in row and "fake/fake-model" not in row, 10
			)
			checks.append(("the picker lists a model", listed, text[-300:]))
			tty.send(b"\x1b")
			wait_gone(tty, "Enter select", 5)

			# 2. the palette popup
			tty.send(b"/mo")
			listed, text = wait_for(tty, "/model", 10)
			checks.append(("/mo lists /model", listed, text[-300:]))
			checks.append(("the popup carries the description", "Switch model" in text, text[-300:]))
			tty.send(b"\x03")  # ctrl+c clears the line while the composer holds text
			drain(tty, 0.2, 1.0)

			# 3. a built-in the client runs itself
			tty.send(b"/help\r")
			seen, text = wait_for(tty, "Keybindings", a.timeout)
			checks.append(("/help ran the keybindings modal", seen and "Quit / clear input" in text, text[-300:]))
			tty.send(b"\x1b")
			wait_gone(tty, "Keybindings", 5)

			# 4. a built-in routed to an RPC command
			tty.send(b"/tree\r")
			seen, text = wait_for(tty, "Session Tree", a.timeout)
			checks.append(("/tree routed to get_tree", seen and "Type to search:" in text, text[-300:]))
			tty.send(b"\x1b")
			wait_gone(tty, "Session Tree", 5)

			tty.send(b"/usage\r")
			seen, text = wait_for(tty, "Token usage", a.timeout)
			checks.append(("/usage showed the token usage modal", seen and "Session total" in text, text[-300:]))

			tty.send(b"\x03\x04")
			time.sleep(0.3)
		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, os.WNOHANG)

	failed = 0
	for name, ok, *detail in checks:
		print(("ok   " if ok else "FAIL ") + name)
		failed += 0 if ok else 1
		if not ok and detail:
			print("      screen:")
			for row in detail[0].splitlines():
				if row.strip():
					print("      |" + row)
	sys.exit(1 if failed else 0)


if __name__ == "__main__":
	main()
