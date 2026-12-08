#!/usr/bin/env python3
"""An attempt pi omits leaves the client's transcript alone, and pi's own log is where it lives.

pi drops an attempt from its projection with a `context_edit` whose replacement is null: a retryable
stream failure does it (`_prepareRetry`), and so does the recovery it runs when a response overflowed
or stopped short (`_checkCompaction`, before a compaction that may not happen at all). The attempt
keeps its place in pi's raw history, so the client's mirror — which is the projection — must not draw
it, and the screen must show one answer.

    ./omission_probe.py --binary target/release/rpi                     # a stream that died mid-answer
    ./omission_probe.py --binary target/release/rpi \
        --script fake_model_length.py --marker MARKER-LENGTH --expect 0 --attempts 1

Checks, each read from an artefact rather than from a claim:

1. the settled screen holds the answer `--expect` times (the VT100 grid, not the byte stream): once
   when pi retries and answers again, never when the recovery omits the attempt and continues nowhere;
2. pi's raw log holds `--attempts` rows with the marker;
3. pi's raw log holds the `context_edit` that omits one;
4. the client's own log holds the answer `--expect` times.
The client's archive is reported when it exists: an omission that lands before the dropped row ever
reached disk leaves none, so its presence is evidence and not a check.
"""

import argparse
import contextlib
import json
import os
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home, workdir  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS, ROWS = 110, 30
# The answer each fake model gives twice: the retry model ends its first stream without
# `finish_reason`, the length model stops on `finish_reason: length`.
MARKER = "MARKER-ONE-ONLY"
LENGTH_MARKER = "MARKER-LENGTH"
PROMPT = "RETRY-PROBE\r"
# pi's retry sleeps `baseDelayMs` (2000) first, and an answer streams a word every 15 ms.
PATIENCE = 90


def rows_of(path, kind="msg"):
	return [
		row for row in map(json.loads, filter(str.strip, path.read_text(errors="replace").splitlines()))
		if row.get("t") == kind
	]


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	# The host the client drives. A release is verified against the host that release ships, which is not
	# whatever `pi` happens to be on this machine's PATH; every other probe takes one for the same reason.
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi")
	ap.add_argument("--script", default="fake_model_retry.py")
	ap.add_argument("--marker", default=MARKER)
	ap.add_argument("--patience", type=float, default=PATIENCE)
	ap.add_argument("--expect", type=int, default=1, help="occurrences of the marker in a transcript")
	ap.add_argument("--attempts", type=int, default=2, help="rows with the marker in pi's raw log")
	ap.add_argument("--keep", action="store_true", help="keep pi's own session log, for a probe that has to be explained")
	a = ap.parse_args()
	# The two scenarios are a set: the length model logs its attempt once and never redraws the answer, so the
	# retry scenario's expectations read as four failures against it. A run that names the length script and
	# leaves all three flags alone gets the length scenario, with one line saying so; any flag set by hand is
	# respected, because a caller measuring something else may want a different marker.
	if Path(a.script).name == "fake_model_length.py" and (a.marker, a.expect, a.attempts) == (MARKER, 1, 2):
		a.marker, a.expect, a.attempts = LENGTH_MARKER, 0, 1
		print("length scenario: --marker MARKER-LENGTH --expect 0 --attempts 1 (pass them to override)")
	host = a.host if "--mode" in a.host else f"{a.host} --mode rpc"
	host = f"{host} {' '.join(MODEL_ARGS)}"
	marker = a.marker
	checks = []
	scratch = Path(tempfile.mkdtemp(prefix="omission-probe-"))
	state = scratch / "state"
	try:
		with fake_model(script=a.script, pace_ms=15) as port, pi_home(port) as home, workdir() as cwd:
			tty = Tty(
				[a.binary],
				pi_env(home, {"PI_TUI_HOST": host, "XDG_STATE_HOME": str(state)}),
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
				# The answer, then the omission, then the recovery's own answer.
				deadline = time.perf_counter() + a.patience
				while time.perf_counter() < deadline:
					pump(0.2)
					if marker in screen.text():
						break
				pump(3.0)
				text = screen.text()
				checks.append((f"the screen shows the answer {a.expect} times", text.count(marker) == a.expect, text))

				# pi's own log: both attempts, and the edit that omits one.
				if a.keep:
					kept = scratch / "sessions"
					kept.mkdir(exist_ok=True)
					for path in (home / "sessions").rglob("*.jsonl"):
						(kept / path.name).write_text(path.read_text(errors="replace"))
					print(f"kept: {kept}")
				pi_rows = [
					json.loads(line)
					for path in (home / "sessions").rglob("*.jsonl")
					for line in path.read_text(errors="replace").splitlines()
					if line.strip()
				]
				attempts = [
					row for row in pi_rows
					if row.get("type") == "message" and row.get("message", {}).get("role") == "assistant"
					and marker in json.dumps(row.get("message", {}).get("content", ""))
				]
				edits = [
					row for row in pi_rows
					if row.get("type") == "context_edit" and row.get("replacement") is None
				]
				checks.append((f"pi logged {a.attempts} of them", len(attempts) == a.attempts, attempts))
				checks.append(("pi omitted one attempt from the projection", len(edits) >= 1, edits))

				# The client's own log: one answer in the live file, and the attempt it took back parked in
				# the archive, which is where a log that had to drop a row keeps what it dropped.
				logs = list(state.rglob("*.jsonl"))
				live = [path for path in logs if "archive" not in path.parts]
				archived = [path for path in logs if "archive" in path.parts]
				answers = [
					row for path in live for row in rows_of(path)
					if row.get("d", {}).get("role") == "assistant" and marker in json.dumps(row.get("d", {}))
				]
				taken_back = [
					row for path in archived for row in rows_of(path)
					if row.get("d", {}).get("role") == "assistant" and marker in json.dumps(row.get("d", {}))
				]
				checks.append((f"the client's log holds {a.expect}", len(answers) == a.expect, [str(p) for p in live]))
				# The archive is where a log keeps a row it had to drop, so it is evidence and not a
				# requirement: an omission that lands before the row ever reached disk leaves none.
				if taken_back:
					print(f"note: the dropped attempt is in {archived[0].parent}", file=sys.stderr)
			finally:
				with contextlib.suppress(OSError):
					os.close(tty.fd)
				with contextlib.suppress(ChildProcessError, OSError):
					os.waitpid(tty.pid, os.WNOHANG)
	finally:
		print("scratch:", scratch)

	failed = 0
	for name, ok, *detail in checks:
		print(("ok   " if ok else "FAIL ") + name)
		failed += 0 if ok else 1
		if not ok and detail:
			print("      ", str(detail[0])[:3000])
	sys.exit(1 if failed else 0)


if __name__ == "__main__":
	main()
