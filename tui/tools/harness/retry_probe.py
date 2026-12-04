#!/usr/bin/env python3
"""A retried turn draws one answer, and the host's own log is where the two attempts are.

pi retries a stream that ended without `finish_reason`; the attempt that died keeps its place in
pi's raw history and is omitted from the projection (`_omitRecoveryAttempt`). The client's mirror
is the projection, so the screen must show the answer once, and the client's own log must hold one
row, while pi's log holds two plus the context edit that omits the first.

    ./retry_probe.py --binary target/release/rpi

Three checks, each read from an artefact rather than from a claim:

1. pi's raw session log holds both attempts and a `context_edit` whose replacement is null.
2. the settled screen holds the answer once (the VT100 grid, not the byte stream).
3. the client's own session log holds the answer once.
"""

import argparse
import contextlib
import json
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

COLS, ROWS = 110, 30
MARKER = "MARKER-ONE-ONLY"
PROMPT = "RETRY-PROBE\r"
# pi's retry sleeps `baseDelayMs` (2000) first, and the answer streams a word every 15 ms.
PATIENCE = 90


def count(text, needle):
	return text.count(needle)


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	a = ap.parse_args()
	checks = []
	scratch = Path(tempfile.mkdtemp(prefix="retry-probe-"))
	state = scratch / "state"
	try:
		with fake_model(script="fake_model_retry.py", pace_ms=15) as port, pi_home(port) as home, workdir() as cwd:
			tty = Tty(
				[a.binary],
				pi_env(home, {"PI_TUI_HOST": "pi --mode rpc " + " ".join(MODEL_ARGS), "XDG_STATE_HOME": str(state)}),
				str(cwd),
				cols=COLS,
				rows=ROWS,
				stderr=str(scratch / "stderr.log"),
			)
			screen = Screen(COLS, ROWS)
			fed = 0
			try:
				def sync():
					nonlocal fed
					screen.feed(tty.buf[fed:])
					fed = len(tty.buf)

				def pump(seconds):
					deadline = time.perf_counter() + seconds
					while time.perf_counter() < deadline:
						tty.pump(0.05)
						sync()

				# Wait until the host has answered `get_state`: the footer names the model by then, and a
				# prompt sent while pi is still starting is one pi holds in the editor instead of running.
				deadline = time.perf_counter() + 60
				while time.perf_counter() < deadline and "fake/fake-model" not in screen.text():
					pump(0.1)
				pump(1.0)
				tty.send(PROMPT.encode())
				# The answer, then the retry: two attempts and a 2 s sleep, so wait for the whole thing.
				deadline = time.perf_counter() + PATIENCE
				while time.perf_counter() < deadline:
					pump(0.2)
					if screen.text().count(MARKER) >= 1:
						break
				pump(3.0)
				text = screen.text()
				checks.append(("the screen shows the answer once", count(text, MARKER) == 1, text))

				# pi's raw log: both attempts, and the edit that omits the first.
				pi_rows = [json.loads(line) for line in "".join(
					p.read_text(errors="replace") for p in (home / "sessions").rglob("*.jsonl")
				).splitlines() if line.strip()]
				attempts = [
					e for e in pi_rows
					if e.get("type") == "message" and e.get("message", {}).get("role") == "assistant"
					and MARKER in json.dumps(e.get("message", {}).get("content", ""))
				]
				edits = [e for e in pi_rows if e.get("type") == "context_edit" and e.get("replacement") is None]
				checks.append(("pi logged both attempts", len(attempts) == 2, attempts))
				checks.append(("pi omitted one attempt from the projection", len(edits) >= 1, edits))

				# The client's own log: one answer in the live file, and the attempt it took back parked in
				# the archive, which is where a log that had to drop a row keeps what it dropped.
				logs = [p for p in state.rglob("*.jsonl")]
				live = [p for p in logs if "archive" not in p.parts]
				archived = [p for p in logs if "archive" in p.parts]
				answers = [
					row for p in live for row in map(json.loads, filter(str.strip, p.read_text(errors="replace").splitlines()))
					if row.get("t") == "msg" and row.get("d", {}).get("role") == "assistant"
					and MARKER in json.dumps(row.get("d", {}))
				]
				taken_back = [
					row for p in archived for row in map(json.loads, filter(str.strip, p.read_text(errors="replace").splitlines()))
					if row.get("t") == "msg" and row.get("d", {}).get("role") == "assistant"
					and MARKER in json.dumps(row.get("d", {}))
				]
				checks.append(("the client's log holds one answer", len(answers) == 1, [str(p) for p in live]))
				checks.append(("the attempt it dropped is in the archive", len(taken_back) >= 1, [str(p) for p in archived]))
			finally:
				with contextlib.suppress(OSError):
					os.close(tty.fd)
				with contextlib.suppress(ChildProcessError, OSError):
					os.waitpid(tty.pid, os.WNOHANG)
	finally:
		pass

	failed = 0
	for name, ok, *detail in checks:
		print(("ok   " if ok else "FAIL ") + name)
		failed += 0 if ok else 1
		if not ok and detail:
			print("      ", str(detail[0])[:2000])
	sys.exit(1 if failed else 0)


if __name__ == "__main__":
	main()
