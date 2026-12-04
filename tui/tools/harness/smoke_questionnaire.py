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

Every check reads the screen the user sees, replayed into a VT100 grid (`vt100.py`) rather than scraped
from the stream: the client paints diffs, so one word can arrive in several writes, and a row only answers
"what is on it now" once the grid has applied the cursor moves around it.
"""

import argparse
import contextlib
import os
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home, workdir  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS, ROWS = 120, 40
# The fallback appends this row to every `select`, and no other source on screen spells it: the cell's own
# code lists its options, never this one. So its row is the card and nothing else.
CARD_ROW = "Type something."
# The multi-select question travels through `ui.input` with the option table in its title, and this line is
# only in the fallback's instruction.
INPUT_LINE = "numbers of all that apply"


class Live:
	"""The screen as it is now: the pty's bytes fed into a VT100 grid as they arrive, so a question about a
	row is a question about what the user sees, not about the bytes that came before it."""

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
	"""Until `needle` is on the screen."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if live.find(needle) is not None:
			return True
	return False


def check(checks, name, ok, live=None):
	checks.append((name, ok))
	if not ok:
		raise SystemExit(report(checks, live.text() if live else ""))


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	a = ap.parse_args()
	host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
	host = f"{host} {' '.join(MODEL_ARGS)}"
	with fake_model(script="fake_model_questionnaire.py") as port, pi_home(port) as home, workdir() as cwd:
		# The run happens in a throwaway project directory, so the binary is named absolutely.
		tty = Tty([os.path.abspath(a.binary)], pi_env(home, {"PI_TUI_HOST": host}), str(cwd), cols=COLS, rows=ROWS)
		live = Live(tty)
		checks = []
		try:
			if not wait_for(live, "Ask pi to", 60):
				raise SystemExit("the client painted nothing: " + " ".join(live.text().split())[-300:])

			# 1. Forty rows of prose fill the transcript past its viewport, so a question that took rows
			#    from the panel would have to scroll it.
			tty.send(b"LONG\r")
			check(checks, "a forty-row answer fills the transcript past its viewport",
			      wait_for(live, "LONG-ANSWER-40", 60), live)

			# 2. A cell asks, and the question must not move the transcript: a row the transcript was
			#    showing keeps its row, because the card floats over the newest rows instead of taking
			#    panel rows. Only a row or two of new content may land above it; a band would move it by
			#    ten or more, or scroll it off the screen.
			tty.send(b"ASKCELL\r")
			last, seen = live.screen.lines(), None
			deadline = time.time() + 60
			while time.time() < deadline:
				live.pump(0.03)
				now = live.screen.lines()
				if any(CARD_ROW in line for line in now):
					seen = now
					break
				last = now
			row_before = next((i for i, line in enumerate(last) if "LONG-ANSWER-20" in line), None)
			row_after = next((i for i, line in enumerate(seen or []) if "LONG-ANSWER-20" in line), None)
			ok = row_before is not None and row_after is not None and 0 <= row_before - row_after <= 2
			check(checks, f"the question does not move the transcript (row {row_before} -> {row_after})", ok, live)

			# 3. The card shows the question and every option.
			text = live.text()
			check(checks, "select dialog shows the question and its options",
			      "Which storage engine?" in text and "Postgres — A real server." in text and CARD_ROW in text, live)

			# 4. The card floats over the transcript's newest rows. Ctrl+] folds it to one row, and the
			#    rows it covered are on screen again.
			tty.send(b"\x1d")
			check(checks, "Ctrl+] folds the dialog to one row",
			      wait_for(live, "question hidden", 20) and "Postgres — A real server." not in live.text(), live)

			# 5. Folded, only the fold chord and the cancel keys reach the dialog: Enter must answer nothing,
			#    or the user would answer a question that is not on screen.
			tty.send(b"\r")
			live.pump(3.0)
			check(checks, "Enter answers nothing while the dialog is folded",
			      CARD_ROW not in live.text() and INPUT_LINE not in live.text(), live)

			# 6. The same chord brings the card back, in the encoding a Kitty terminal sends (`CSI 93;5u`,
			#    Ctrl+] itself) rather than the legacy byte of step 4.
			tty.send(b"\x1b[93;5u")
			check(checks, "Ctrl+] brings the dialog back", wait_for(live, CARD_ROW, 20), live)

			# 7. Answer it (Postgres is the second row, so the answer is not the default), and the cell's
			#    next question is a multi-select one: pi's fallback asks it through `input`, with the option
			#    table and the instruction line in the dialog's title.
			tty.send(b"\x1b[B")
			time.sleep(0.15)
			tty.send(b"\r")
			ok = wait_for(live, INPUT_LINE, 60)
			check(checks, "multi-select dialog shows its options and the instruction",
			      ok and "Metrics — prometheus" in live.text(), live)

			# 8. The same chord folds the `input` popup, which covers the middle of the screen: the question
			#    leaves the screen, and folding it away is not answering it.
			tty.send(b"\x1d")
			ok = wait_for(live, "question hidden", 20)
			check(checks, "Ctrl+] folds the input popup", ok and INPUT_LINE not in live.text(), live)
			tty.send(b"\x1d")
			check(checks, "Ctrl+] brings the input popup back", wait_for(live, INPUT_LINE, 20), live)

			# 9. Answer with two indices, and the cell resumes with both answers.
			tty.send(b"1,2\r")
			check(checks, "the cell resumed with both answers",
			      wait_for(live, "CELLANSWER False ['Postgres', 'WAL, Backup']", 60), live)

			# 10. Declining is data, not a hang: Esc on the question cancels the questionnaire and the cell
			#     returns with `cancelled: True`.
			for _ in range(30):
				# A turn still painting writes something within a second; nothing does once it is done.
				if not live.pump(1.0):
					break
			tty.send(b"CANCEL\r")
			if not wait_for(live, CARD_ROW, 60):
				check(checks, "the second cell's dialog", False, live)
			tty.send(b"\x1b")
			check(checks, "Esc cancels the questionnaire and the cell returns",
			      wait_for(live, "CELLANSWER True []", 60), live)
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
		print("   screen:", " ".join(tail.split())[-600:])
	return 1 if failed else 0


if __name__ == "__main__":
	main()
