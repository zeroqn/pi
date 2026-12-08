#!/usr/bin/env python3
"""The questionnaire's round trip, driven the way a user drives it.

`ask_user_question` is a code-mode host function: a cell suspends on it, and the extension asks for the
questionnaire through pi's extension-UI sub-protocol. A client that draws pi's own window takes the whole set
over `custom_request` (kind `questionnaire`) and answers it as one result; a client that does not know the kind
cancels, and the extension falls back to one `select`/`input` dialog per question.

This script types a prompt that makes the model call `python` with a cell that asks, drives the window by
keystrokes, and checks that the cell printed its result — so the round trip is proven through the client.

    ./smoke_questionnaire.py --binary target/release/rpi

`--host` is the program to run (default `$PI_TUI_HOST`, else `pi`); `--mode rpc` and the fake model are
appended. The host must carry code-mode, host-bridge and ask-user-question, and pi's `ui.request` — the AOT
host this checkout builds does, which is what the dev shell puts in `PI_TUI_HOST`.

Every check reads the screen the user sees, replayed into a VT100 grid (`vt100.py`) rather than scraped from
the stream: the client paints diffs, so one word can arrive in several writes, and a row only answers "what is
on it now" once the grid has applied the cursor moves around it.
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
# What the status row says once the host has answered the handshake: `fake/fake-model` from the probe's own
# `--model`. A row reading `none/no-model` is a client that has not connected.
MODEL_NAME = "fake/fake-model"
# Where the client's own stderr goes: its driver logs the connect failure there, and a probe that fails needs
# it (the transcript notice says what went wrong in prose; the log says what the process did).
STDERR_LOG: Path | None = None
# The transcript rows the window floats over: a long answer's markers, and the words on each of them.
LONG_ANSWER = re.compile(r"LONG-ANSWER-\d+")
BEHIND = "transcript was showing"
# The tab strip's own marks: an unanswered question, and one that has an answer.
UNANSWERED = "▢"
ANSWERED = "■"
# A row of the window no other source on screen spells: the typed-answer row.
TYPED_ROW = "Type something."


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

	def row_of(self, needle):
		return self.screen.find(needle)


def wait_for(live, needle, timeout):
	"""Until `needle` is on the screen."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if live.find(needle) is not None:
			return True
	return False


def wait_for_any(live, needles, timeout):
	"""Until any one of `needles` is on the screen."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if any(live.find(needle) is not None for needle in needles):
			return True
	return False


def wait_all(live, *needles, timeout=20):
	"""Until the whole screen holds every one of `needles`: a repaint takes several writes, so one snapshot
	can catch a frame halfway through painting."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		text = live.text()
		if all(needle in text for needle in needles):
			return True
	return False


def wait_row(live, *needles, timeout=20):
	"""Until one row holds every one of `needles`: the tab strip draws its mark and its label apart."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if any(all(needle in line for needle in needles) for line in live.screen.lines()):
			return True
	return False


BRAILLE = "\u2800\u2801\u2802\u2803\u2804\u2805\u2806\u2807\u2808\u2809\u280a\u280b\u280c\u280d\u280e\u280f"


def wait_idle(live, timeout=120):
	"""Until the client's status row has no spinner for a moment: a turn is running while the loader animates,
	and a prompt typed then is queued rather than sent."""
	deadline = time.time() + timeout
	quiet_since = None
	while time.time() < deadline:
		live.pump(0.1)
		spinning = any(
			any(ch in line for ch in BRAILLE) and "[BUILD]" in line for line in live.screen.lines()
		)
		if spinning:
			quiet_since = None
		elif quiet_since is None:
			quiet_since = time.time()
		elif time.time() - quiet_since >= 0.8:
			return True
	return False


def wait_gone(live, needle, timeout):
	"""Until `needle` has left the screen."""
	deadline = time.time() + timeout
	while time.time() < deadline:
		live.pump(0.05)
		if live.find(needle) is None:
			return True
	return False


def check(checks, name, ok, live=None):
	checks.append((name, ok))
	if not ok:
		raise SystemExit(report(checks, live))


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	a = ap.parse_args()
	host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
	host = f"{host} {' '.join(MODEL_ARGS)}"
	with fake_model(script="fake_model_questionnaire.py") as port, pi_home(port) as home, workdir() as cwd:
		global STDERR_LOG
		STDERR_LOG = Path(tempfile.mkdtemp(prefix="questionnaire-probe-")) / "client-stderr.log"
		# The search extension's daemon is not what these checks are about, and starting it is a source of
	 # startup stalls on a runner without its CLI (`zg: daemon unreachable (Executable not found in
	 # $PATH: "zg")` stalled Gate 3 for 4 m 01 s on 2026-12-08). Implicit indexing off keeps the gate about
	 # the window the channel carries.
		env = pi_env(home, {"PI_TUI_HOST": host, "ZVEC_GREP_PI_AUTOINDEX": "0"})
		# The client's own log, at `info`: its driver writes the connect failure there.
		env.setdefault("RUST_LOG", "info")
		tty = Tty(
			[os.path.abspath(a.binary)],
			env,
			str(cwd),
			cols=COLS,
			rows=ROWS,
			stderr=str(STDERR_LOG),
		)
		live = Live(tty)
		checks = []
		try:
			# A host rebuilt a moment ago compiles its extensions on the first run (measured at 56 s), and on a
			# two-core runner with a cold cache that can be several minutes: run 48016428036 spent 4 m 01 s here
			# and still showed the host's own `[BUILD]` row, so the bound is a cold-start budget, not a liveness
			# bound.
			# Ready means the host answered `get_state`, which the status row shows as a real model — not that one
			# particular placeholder is on screen. The placeholder cycles ("Ask pi to refactor a module…", "…create a
			# helm chart…") and a run on 2026-12-08 sat here for 4 m 01 s with `fake/fake-model` already in the row.
			started = time.time()
			if not wait_for_any(live, ["Ask pi to", MODEL_NAME], 420):
				print("the client painted nothing in 420 s; the screen said:")
				for line in live.screen.lines():
					if line.strip():
						print("   ", line.rstrip())
				if STDERR_LOG is not None and STDERR_LOG.exists():
					print("   client stderr:")
					for line in STDERR_LOG.read_text(errors="replace").splitlines()[-20:]:
						print("   ", line)
				raise SystemExit(1)

			ready_at = round(time.time() - started, 1)
			# 1. Two questions of the same kind, so an answer can be revised: answer both, walk back with `←`,
			#    change the first, and the result carries the revision. This runs first because it is the one
			#    thing that must start on an idle client: a prompt typed while a turn runs is queued, and a
			#    queued prompt waits for a completion that has already happened.
			tty.send(b"BACKCELL\r")
			if not wait_for(live, "Which storage engine?", 120):
				check(checks, "the third cell's window", False, live)
			# The window itself, not a walked dialog: pi's own overlay carries a tab strip and a typed-answer
			# row, and a host without the generic channel answers with one `select` per question. This is the
			# check a release gate needs to name, because it is the one the channel carries.
			check(checks, "the whole set arrives as pi's window, not walked dialogs",
			      wait_all(live, TYPED_ROW, UNANSWERED))
			tty.send(b"\x1b[B")
			time.sleep(0.2)
			tty.send(b"\r")
			if not wait_for(live, "Which report?", 30):
				check(checks, "and the second question of its set", False, live)
			tty.send(b"\x1b[B")
			time.sleep(0.2)
			tty.send(b"\r")
			check(checks, "the walk reaches Submit", wait_for(live, "Ready to send?", 30), live)
			tty.send(b"\x1b[D\x1b[D\x1b[D")  # Submit -> Report -> Store
			time.sleep(0.2)
			check(checks, "`←` walks back over the answered questions", wait_for(live, "Which storage engine?", 20), live)
			# The tab keeps the row the user last had there (Postgres, from the `↓` before), so the revision
			# is one `↑` away. Answering it again replaces what it held: Submit reports the new pick, and
			# sending from there returns it with the answer the other question kept.
			tty.send(b"\x1b[A")
			time.sleep(0.2)
			tty.send(b"\r")
			check(checks, "an answer changed after walking back is the one the review shows",
			      wait_all(live, "Ready to send?", "Store: SQLite"), live)
			tty.send(b"\r")
			# Store was revised to SQLite, and Report stayed Weekly — the row its tab still had, which is what
			# an answer already given is: a revision changes the question it is made on and nothing else.
			check(checks, "the cell resumed with the revised answer",
			      wait_for(live, "CELLANSWER False ['SQLite', 'Weekly']", 60), live)
			# 2. Forty rows of prose fill the transcript past its viewport, so a window that took rows from it
			#    would have to scroll it.
			tty.send(b"LONG\r")
			check(checks, "a forty-row answer fills the transcript past its viewport",
			      wait_for(live, "LONG-ANSWER-40", 60), live)

			# 3. The cell asks, and the window must not move the transcript: a row the transcript was
			#    showing keeps its row, because the window floats over the newest rows.
			tty.send(b"ASKCELL\r")
			before, seen = live.screen.lines(), None
			deadline = time.time() + 60
			while time.time() < deadline:
				live.pump(0.03)
				now = live.screen.lines()
				if any(UNANSWERED in line and "Store" in line for line in now):
					seen = now
					break
				before = now
			live.pump(0.3)  # settle the frame: a repaint is several writes, and one snapshot can catch it half way
			after = live.screen.lines()
			row_of = lambda rows, needle: next((i for i, line in enumerate(rows) if needle in line), None)
			needle = next((m for line in after for m in LONG_ANSWER.findall(line)), None)
			ok = needle is not None and row_of(after, needle) == row_of(before, needle)
			check(checks, f"the window does not move the transcript ({needle} keeps its row)", ok, live)

			# 4. And the window covers what it floats over. A Paragraph writes only the cells its own text
			#    reaches, so a dialog that does not clear first leaves the transcript's rows running on past
			#    every line it draws — the first user test saw exactly that, and this is what proves it gone.
			top = next((i for i, line in enumerate(after) if "┌" in line), None)
			ok = top is not None and BEHIND in "\n".join(before[top:]) and BEHIND not in "\n".join(after[top:])
			check(checks, "the window covers the rows behind it instead of painting over them", ok, live)

			# 3. pi's window: one tab per question, the question under it, its options, and the Submit tab.
			store = wait_row(live, UNANSWERED, "Store", timeout=20)
			features = wait_row(live, UNANSWERED, "Features", timeout=20)
			submit = wait_row(live, "Submit", timeout=20)
			check(checks, "the window carries a tab per question and a Submit tab",
			      store and features and submit, live)
			check(checks, "the question and its options are drawn",
			      wait_all(live, "Which storage engine?", "Postgres", "A real server.", TYPED_ROW), live)

			# 4. `←`/`→` switch the questions, and the tab that is open says where it is.
			tty.send(b"\x1b[C")
			check(checks, "`→` moves to the next question", wait_all(live, "Which features?", "Metrics"), live)
			tty.send(b"\x1b[D")
			check(checks, "`←` moves back to the one before it", wait_for(live, "Which storage engine?", 20), live)

			# 5. An answered question's tab is marked, and the walk moves on by itself: `↓` to Postgres, then
			#    Enter answers it and the next question comes up.
			tty.send(b"\x1b[B")
			time.sleep(0.2)
			tty.send(b"\r")
			check(checks, "a single-select answer advances to the next question",
			      wait_for(live, "Which features?", 30), live)
			check(checks, "and the tab it left is marked answered",
			      wait_row(live, ANSWERED, "Store", timeout=20), live)

			# 6. A multi-select question toggles in place: Space on WAL, then Enter on `Next`.
			tty.send(b" ")
			check(checks, "Space toggles a multi-select option", wait_for(live, "[✓] WAL", 20), live)
			tty.send(b"\x1b[B\x1b[B\x1b[B")  # WAL -> Backup -> Metrics -> Type something. -> Next is one more
			tty.send(b"\x1b[B")
			time.sleep(0.2)
			tty.send(b"\r")
			check(checks, "Enter on Next advances to the Submit tab", wait_for(live, "Ready to send?", 30), live)

			check(checks, "Submit is ticked once every question has an answer",
			      wait_row(live, "✓", "Submit", timeout=20), live)
			# 7. The Submit tab reviews the set, and `n` writes the shared note.
			check(checks, "the Submit tab reviews each answer",
			      wait_all(live, "Postgres", "WAL", "Features"), live)
			tty.send(b"n")
			check(checks, "`n` opens the shared note editor", wait_for(live, "note>", 20), live)
			tty.send(b"shipped")
			tty.send(b"\r")
			check(checks, "Enter keeps the note", wait_for(live, "note: shipped", 20), live)

			# 8. `Ctrl+]` folds the window to one row, so the transcript behind it can be read; the fold is not
			#    an answer.
			tty.send(b"\x1d")
			check(checks, "Ctrl+] folds the window to one row",
			      wait_for(live, "question hidden", 20) and wait_gone(live, "Ready to send?", 10), live)
			tty.send(b"\x1d")
			check(checks, "Ctrl+] brings it back", wait_for(live, "Ready to send?", 20), live)

			# 9. Enter on Submit sends the whole result, and the cell resumes with every answer, in order.
			tty.send(b"\r")
			check(checks, "the cell resumed with every answer",
			      wait_for(live, "CELLANSWER False ['Postgres', 'WAL']", 60), live)
			check(checks, "the answers the user gave are the ones the model saw",
			      "Postgres" in live.text() and "WAL" in live.text(), live)

			# 10. Esc on a question declines: the cell returns cancelled, with the answers already given.
			live.pump(2.0)
			tty.send(b"CANCEL\r")
			if not wait_for(live, "Which storage engine?", 60):
				check(checks, "the second cell's window", False, live)
			tty.send(b"\x1b")
			check(checks, "Esc cancels the questionnaire and the cell returns",
			      wait_for(live, "CELLANSWER True []", 60), live)

			# 11. Ctrl-C is the other half of the cancel chord: `tui.select.cancel` binds `escape` and `ctrl+c`
			#     alike, and the extension routes its whole window through that binding, so the client must
			#     decline on either — and carry the answer the user already gave.
			live.pump(2.0)
			tty.send(b"CANCEL\r")
			if not wait_for(live, "Which storage engine?", 60):
				check(checks, "the third cell's window", False, live)
			tty.send(b"\r")
			time.sleep(0.3)
			tty.send(b"\x03")
			check(checks, "Ctrl-C cancels the questionnaire too, with the answer already given",
			      wait_for(live, "CELLANSWER True ['SQLite']", 60), live)

		finally:
			with contextlib.suppress(OSError):
				os.close(tty.fd)
			with contextlib.suppress(ChildProcessError, OSError):
				os.waitpid(tty.pid, os.WNOHANG)

	print(f"      (the client was ready {ready_at}s after the probe started)")
	sys.exit(report(checks, live))


def report(checks, live=None):
	failed = 0
	for name, ok in checks:
		print(f"{'ok  ' if ok else 'FAIL'} {name}")
		if not ok:
			failed += 1
	if failed and live is not None:
		# Every row, not a tail: the client's own failure is a transcript notice (`connect::failure_notice`,
		# naming the host command and why it did not answer), and a 600-character tail of a forty-row grid cut
		# it away in every run that needed it.
		print("   screen:")
		for line in live.screen.lines():
			if line.strip():
				print("   ", line.rstrip())
	if failed and STDERR_LOG is not None and STDERR_LOG.exists():
		# The client's own stderr: its driver logs the connect failure there, which the screen only says in prose.
		print("   client stderr (last 12 lines):")
		for line in STDERR_LOG.read_text(errors="replace").splitlines()[-12:]:
			print("   ", line)
	return 1 if failed else 0


if __name__ == "__main__":
	main()
