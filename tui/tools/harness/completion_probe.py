#!/usr/bin/env python3
"""Completion against a real tree: `@` lists files, Tab inserts, a quoted path survives a space.

The candidates come from the client's own file index for the working directory (the same walk the
`@`-mention list and the file picker share), so the probe needs no host: an empty replay answers the
driver's handshake, and the pty drives the composer.

    ./completion_probe.py --binary target/release/rpi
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
from harness import Tty  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS, ROWS = 100, 30
MODEL = {
	"id": "fake-model", "name": "fake-model", "api": "openai-completions", "provider": "fake",
	"reasoning": False, "input": ["text"], "contextWindow": 200000, "maxTokens": 8192,
	"cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0},
}


def handshake_lines(messages):
	"""The four responses the driver's handshake asks for, so a replay paints without startup warnings."""
	return [
		json.dumps({"type": "noop"}),
		json.dumps({"id": "c1", "type": "response", "command": "get_state", "success": True,
		            "data": {"model": MODEL, "thinkingLevel": "off", "isStreaming": False,
		             "isCompacting": False, "sessionId": "01a50000",
		             "messageCount": len(messages), "pendingMessageCount": 0}}),
		json.dumps({"id": "c2", "type": "response", "command": "get_available_models", "success": True,
		            "data": {"models": [MODEL]}}),
		json.dumps({"id": "c3", "type": "response", "command": "get_messages", "success": True,
		            "data": {"messages": messages}}),
		json.dumps({"id": "c4", "type": "response", "command": "get_commands", "success": True,
		            "data": {"commands": []}}),
	]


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


def wait_for(tty, needle, patience=8.0):
	end = time.perf_counter() + patience
	rows = []
	while time.perf_counter() < end:
		drain(tty, quiet=0.1, limit=0.2)
		rows = rows_of(tty)
		if any(needle in row for row in rows):
			return True, "\n".join(rows)
	return False, "\n".join(rows)


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--binary", required=True)
	a = ap.parse_args()
	checks = []
	with tempfile.TemporaryDirectory() as scratch:
		tree = Path(scratch) / "tree"
		(tree / "src").mkdir(parents=True)
		(tree / "src" / "model.rs").write_text("x", encoding="utf-8")
		(tree / "src" / "markdown.rs").write_text("x", encoding="utf-8")
		(tree / "docs").mkdir()
		(tree / "docs" / "my file.txt").write_text("x", encoding="utf-8")
		(tree / ".hidden.rs").write_text("x", encoding="utf-8")
		fixture = Path(scratch) / "replay.jsonl"
		fixture.write_text("\n".join(handshake_lines([])) + "\n", encoding="utf-8")

		env = os.environ.copy()
		env["PI_TUI_REPLAY"] = str(fixture)
		env["PI_TUI_REPLAY_PACE_MS"] = "80"
		env["PI_CODING_AGENT_DIR"] = str(Path(scratch) / "agent")
		env["XDG_STATE_HOME"] = str(Path(scratch) / "state")
		tty = Tty([str(Path(a.binary).resolve())], env, str(tree), cols=COLS, rows=ROWS)
		try:
			if not wait_for(tty, "fake/fake-model", 10)[0]:
				sys.exit("the replay never completed the handshake")

			# 1. `@` alone lists the working directory's own entries, directories first and hidden entries
			#    included as pi does; nested files come from the index once a prefix is typed.
			tty.send(b"@")
			opened, text = wait_for(tty, "src/", 5)
			checks.append(("@ opens the popup", opened and "docs/" in text, text[-300:]))
			checks.append(("hidden entries are listed", ".hidden.rs" in text, text[-300:]))
			tty.send(b"\x03")  # ctrl+c clears the composer
			drain(tty, 0.2, 1.0)

			# 2. A prefix reaches nested files from the index, narrows to the file, and Tab inserts the @
			#    mention without sending.
			tty.send(b"@src")
			nested, text = wait_for(tty, "model.rs", 10)
			checks.append(("a nested file is offered", nested, text[-300:]))
			tty.send(b"/mo")
			narrowed, text = wait_for(tty, "model.rs", 8)
			checks.append(("a prefix narrows to the file", narrowed, text[-300:]))
			tty.send(b"\t")
			inserted, text = wait_for(tty, "@src/model.rs", 5)
			checks.append(("Tab inserted an @ mention", inserted, text[-300:]))
			tty.send(b"\x03")
			drain(tty, 0.2, 1.0)

			# 3. A path with a space is inserted inside quotes.
			tty.send(b'@"docs/my')
			offered, text = wait_for(tty, "my file.txt", 8)
			checks.append(("a quoted token survives a space", offered and "my" in text and "docs" in text, text[-300:]))
			tty.send(b"\t")
			quoted, text = wait_for(tty, '@"docs/my file.txt"', 5)
			checks.append(("the insert is quoted", quoted, text[-300:]))

			os.write(tty.fd, b"\x03\x04")
			time.sleep(0.2)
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
