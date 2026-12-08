#!/usr/bin/env python3
"""`/tree` driven the way a person drives it: Esc Esc, a row, pi's summary question, and the move.

The picker is the client's; the move is pi's own `navigateTree` behind this repository's `builtins/tree-nav`.
This script types two turns in, opens the picker with pi's double escape, filters and searches, picks the
second turn twice — once with `No summary` and once with `Summarize` — and checks that the transcript
behind the panel is the branch the leaf moved to. That last part is what a unit test cannot see: the
pump's refetch is what puts the new branch in the session every frame reads.

    ./smoke_tree.py --binary target/release/rpi

`--host` is the program to run (default `$PI_TUI_HOST`, else `pi`); `--mode rpc`, `-ne`, the tree-nav
extension and the fake model are appended, so a stock `pi` works and no other extension is loaded. The
model streams a word every 15 ms, so a summarised branch takes seconds and the footer's in-flight row is
readable while it runs.

Every check reads the VT100 grid (`vt100.py`), so a row is a row of the screen and not a byte of a diff.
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

COLS, ROWS = 120, 40
EXTENSION = HERE.parent.parent.parent / "builtins" / "tree-nav"
TITLE = "Session Tree"
QUESTION = "Summarize branch?"
NO_SUMMARY = "No summary"
PACE_MS = 60


class Live:
	"""The screen as it is now: the pty's bytes fed into a VT100 grid as they arrive."""

	def __init__(self, tty):
		self.tty = tty
		self.screen = Screen(COLS, ROWS)
		self.fed = 0
		self.sync()

	def sync(self):
		self.screen.feed(self.tty.buf[self.fed:])
		self.fed = len(self.tty.buf)

	def pump(self, timeout):
		read = self.tty.pump(timeout)
		self.sync()
		return read

	def text(self):
		return self.screen.text()

	def find(self, needle):
		return self.screen.find(needle)


def wait_for(live, needle, timeout):
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if live.find(needle) is not None:
			return True
	return False


def wait_until(live, gone, timeout):
	"""Until `gone` is no longer on the screen."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if live.find(gone) is None:
			return True
	return False


def wait_quiet(live, quiet=0.6, limit=60):
	"""Until the screen has not changed for `quiet` seconds. A turn still painting writes something within
	a fraction of a second; nothing does once the run has settled. pi's double escape cancels a run in
	flight instead of opening the tree, so the run must be over before it is pressed."""
	deadline = time.time() + limit
	while time.time() < deadline:
		if not live.pump(quiet):
			return True
	return False


def open_picker(tty, live):
	"""pi's double escape, pressed as a person presses it."""
	wait_quiet(live)
	tty.send(b"\x1b")
	time.sleep(0.08)
	tty.send(b"\x1b")
	return wait_for(live, TITLE, 30)


def picker_stage(live):
	"""Whether the panel is on the rows or on pi's summary question."""
	text = live.text()
	if QUESTION in text:
		return "question"
	if TITLE in text:
		return "rows"
	return "closed"


def check(checks, name, ok, live=None):
	checks.append((name, ok))
	if not ok:
		raise SystemExit(report(checks, live.text() if live else ""))


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	ap.add_argument("--summary-refusal", action="store_true",
	                help="the model answers the branch summariser with a tool call, so pi refuses the move; "
	                     "the run then proves the client says so instead of claiming the leaf moved")
	a = ap.parse_args()
	if a.summary_refusal:
		# The fake model inherits this process's environment (`harness.fake_model`).
		os.environ["TREE_SUMMARY_TOOL"] = "1"
	host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
	# A stock pi loads exactly one extension: the picker needs `get_tree` (an RPC command), and the move
	# needs the command this repository's tree-nav registers.
	host = f"{host} -ne -e {EXTENSION} {' '.join(MODEL_ARGS)}"
	with fake_model(script="fake_model_tree.py", pace_ms=PACE_MS) as port, pi_home(port) as home, workdir() as cwd:
		tty = Tty([os.path.abspath(a.binary)], pi_env(home, {"PI_TUI_HOST": host}), str(cwd), cols=COLS, rows=ROWS)
		live = Live(tty)
		checks = []
		try:
			if not wait_for(live, "Ask pi to", 60):
				raise SystemExit("the client painted nothing: " + " ".join(live.text().split())[-300:])

			# 1. Two turns, so the tree has a branch to move off and a branch to move to.
			tty.send(b"TREE-ONE\r")
			check(checks, "the first turn is answered", wait_for(live, "TURN-DONE 1", 90), live)
			tty.send(b"TREE-TWO\r")
			check(checks, "the second turn is answered", wait_for(live, "TURN-DONE 2", 90), live)

			# 2. Esc Esc opens the picker: pi's `doubleEscapeAction`, whose default is the tree.
			check(checks, f"Esc Esc opens `{TITLE}`", open_picker(tty, live), live)
			live.pump(0.5)
			text = live.text()
			check(checks, "the rows are the session's entries, both turns among them",
			      "TREE-ONE" in text and "TREE-TWO" in text, live)
			check(checks, "the panel draws pi's search line and its counter",
			      "Type to search:" in text and re.search(r"\(\d+/\d+\)", text) is not None, live)

			# 3. The filters are pi's chords: Ctrl+A widens to every entry and tags the counter, Ctrl+D is
			#    back to the default.
			tty.send(b"\x01")
			check(checks, "Ctrl+A widens the filter and tags the counter", wait_for(live, "[all]", 15), live)
			tty.send(b"\x04")
			check(checks, "Ctrl+D is the default filter again", wait_until(live, "[all]", 15) and picker_stage(live) == "rows", live)

			# 4. Typed characters narrow the rows; Esc clears the query without closing the panel. The query
			#    is lowercase because pi spends a shifted capital on its own chords (`shift+t` label times,
			#    `shift+l` label), so a capital never reaches the search — our panel has the same limit.
			tty.send(b"tree-two")
			check(checks, "a query narrows the rows to the one entry it matches", wait_for(live, "(1/1)", 20), live)
			tty.send(b"\x1b")
			check(checks, "Esc clears the query and the panel stays open",
			      wait_until(live, "(1/1)", 15) and picker_stage(live) == "rows", live)

			# 5. Esc on an empty query closes it.
			tty.send(b"\x1b")
			check(checks, "Esc closes the picker", wait_until(live, TITLE, 15) and picker_stage(live) == "closed", live)

			# 6. Open again, find the second turn by search, and pick it: pi's summary question comes first,
			#    and Esc on it goes back to the rows as pi re-shows the selector.
			if not open_picker(tty, live):
				check(checks, "the picker opens again", False, live)
			live.pump(0.5)
			tty.send(b"tree-two")
			if not wait_for(live, "(1/1)", 20):
				check(checks, "the query narrows to the second turn", False, live)
			tty.send(b"\r")
			check(checks, "a pick asks pi's summary question first",
			      wait_for(live, QUESTION, 30) and NO_SUMMARY in live.text() and "Summarize with custom prompt" in live.text(), live)
			tty.send(b"\x1b")
			check(checks, "Esc on the question goes back to the rows",
			      wait_until(live, QUESTION, 15) and picker_stage(live) == "rows", live)

			# 7. Pick again and answer `No summary`: the leaf moves, and the transcript behind the panel is
			#    the branch it moved to — the second turn's answer is gone, the first turn's is not.
			tty.send(b"\r")
			if not wait_for(live, QUESTION, 30):
				check(checks, "the question is asked again", False, live)
			tty.send(b"\r")
			ok = wait_for(live, "Navigated to selected point", 90)
			check(checks, "the navigation lands with pi's own status", ok, live)
			# The refetch's answer lands a moment after the flash, so the check waits for the row to go.
			check(checks, "the transcript is the branch the leaf moved to, not the one it left",
			      wait_until(live, "TURN-DONE 2", 15) and live.find("TURN-DONE 1") is not None, live)
			check(checks, "the picked user row's text is back in the composer", "TREE-TWO" in live.text(), live)

			# 8. A summarised move: pick the first turn and answer `Summarize`. The branch summary streams,
			#    so the footer's in-flight row is on screen for seconds, and pi writes a branch summary.
			if not open_picker(tty, live):
				check(checks, "the picker opens on the moved leaf", False, live)
			live.pump(0.5)
			tty.send(b"tree-one")
			if not wait_for(live, "(1/1)", 20):
				check(checks, "the query narrows to the first turn", False, live)
			tty.send(b"\r")
			if not wait_for(live, QUESTION, 30):
				check(checks, "a second pick asks the question again", False, live)
			tty.send(b"\x1b[B")
			live.pump(0.2)
			tty.send(b"\r")
			check(checks, "the footer says the navigation is in flight while the summary streams",
			      wait_for(live, "rewinding", 60), live)
			if a.summary_refusal:
				# pi's command surface answers `handled` whether the handler moved the leaf or refused, so
				# the host's notice is the outcome: the client must repeat it, not claim the move.
				check(checks, "a refused move is spoken, not claimed",
				      wait_for(live, "the tree navigation failed", 90), live)
				live.pump(1.0)
				check(checks, "and no success is flashed over it",
				      live.find("Navigated to selected point") is None, live)
			else:
				check(checks, "and it lands when the summary is written",
				      wait_for(live, "Navigated to selected point", 90), live)
				# 9. The summary pi wrote is in the tree, as its own row.
				if not open_picker(tty, live):
					check(checks, "the picker opens after a summarised move", False, live)
				live.pump(0.5)
				check(checks, "pi's branch summary is a row of the tree",
				      wait_for(live, "branch summary", 20), live)
		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, os.WNOHANG)

	sys.exit(report(checks, " ".join(live.text().split())[-1200:]))


def report(checks, tail):
	failed = 0
	for name, ok in checks:
		print(f"{'ok  ' if ok else 'FAIL'} {name}")
		if not ok:
			failed += 1
	if failed:
		print("   screen:", " ".join(tail.split())[-800:])
	return 1 if failed else 0


if __name__ == "__main__":
	main()
