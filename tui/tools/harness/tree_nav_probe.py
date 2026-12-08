#!/usr/bin/env python3
"""The tree navigation as the client sends it: one command prompt that moves pi's leaf in place.

`navigate_tree` is not on pi's RPC command list, but `--mode rpc` binds it to the extension surface and a
command handler finishes before the `prompt` response is written. This probe drives that wire directly —
no client, no pty — so the host half of the picker is proven on its own:

    ./tree_nav_probe.py --host pi

It checks five things: the extension's command is listed, the answer of a navigation is `handled` (the
completion signal the client waits for), the leaf moved and the session file did not, the message list
collapsed to the new branch, and a navigation asked for while a run streams is refused with a notice
instead of throwing into nothing.
"""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, fake_model, pi_env, pi_home, workdir  # noqa: E402

TREE_COMMAND = "rpi-tree"
EXTENSION = HERE.parent.parent.parent / "builtins" / "tree-nav"


class Wire:
	"""pi's JSONL in both directions: requests with ids on stdin, responses and events on stdout."""

	def __init__(self, argv, env, cwd, stderr=subprocess.DEVNULL):
		self.proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
		                             stderr=stderr, cwd=str(cwd), env=env, text=True, bufsize=1)
		self.messages = queue.Queue()
		self.events = []
		threading.Thread(target=self._read, daemon=True).start()

	def _read(self):
		for line in self.proc.stdout:
			try:
				self.messages.put(json.loads(line))
			except json.JSONDecodeError:
				continue

	def ask(self, rid, timeout=120, **command):
		command["id"] = rid
		self.proc.stdin.write(json.dumps(command) + "\n")
		self.proc.stdin.flush()
		deadline = time.time() + timeout
		while True:
			left = deadline - time.time()
			if left <= 0:
				raise SystemExit(f"no answer to {command['type']} in {timeout}s")
			try:
				message = self.messages.get(timeout=left)
			except queue.Empty:
				raise SystemExit(f"no answer to {command['type']} in {timeout}s")
			if message.get("type") == "response" and message.get("id") == rid:
				return message
			self.events.append(message)

	def event(self, kind, timeout):
		"""The next event of `kind`, from the ones already seen or the next to arrive."""
		for i, message in enumerate(self.events):
			if message.get("type") == kind:
				return self.events.pop(i)
		deadline = time.time() + timeout
		while True:
			left = deadline - time.time()
			if left <= 0:
				return None
			message = self.messages.get(timeout=left)
			if message.get("type") == kind:
				return message
			if message.get("type") == "response":
				# Keep answers nobody is waiting for, so a later ask can still find its own.
				self.events.append(message)
				continue
			self.events.append(message)

	def settle(self, timeout=120):
		"""Until pi says the run is over."""
		if self.event("agent_settled", timeout) is None:
			raise SystemExit("pi never settled")
		# (A settling stream can have buffered events behind it; the next ask drains them anyway.)

	def close(self):
		try:
			pid, status = self.proc.poll(), None
			if pid is None:
				self.proc.stdin.write("/quit\n")
				self.proc.stdin.flush()
				self.proc.wait(timeout=10)
		except (OSError, subprocess.TimeoutExpired):
			self.proc.kill()


def walk(nodes):
	"""Every node of the tree, depth first, in the order pi's selector lists them."""
	out = []
	for node in nodes:
		out.append(node)
		out.extend(walk(node.get("children") or []))
	return out


def text_of(entry):
	"""The entry's own text, as the picker draws it."""
	message = entry.get("message") or {}
	content = message.get("content")
	if isinstance(content, str):
		return content
	if isinstance(content, list):
		return "".join(part.get("text") or "" for part in content if isinstance(part, dict))
	return ""


def main():
	ap = argparse.ArgumentParser()
	ap.add_argument("--host", default=os.environ.get("PI_TUI_HOST") or "pi",
	                help="the pi command (default $PI_TUI_HOST, else pi); --mode rpc and the extension are added")
	ap.add_argument("--extension", default=str(EXTENSION))
	ap.add_argument("--pace-ms", type=float, default=0,
	                help="stream one event every N ms, so the streaming refusal is reachable")
	ap.add_argument("--stderr", help="a file for the host's standard error")
	a = ap.parse_args()
	host = a.host.split()
	if "--mode" not in host:
		host += ["--mode", "rpc"]
	# The run happens in a throwaway project directory, so the host is named absolutely.
	host[0] = os.path.abspath(host[0]) if os.path.exists(host[0]) else host[0]
	argv = host + ["-ne", "-e", os.path.abspath(a.extension)] + MODEL_ARGS
	checks = []

	def check(name, ok, detail=""):
		checks.append((name, ok))
		if not ok:
			raise SystemExit(report(checks, detail))
		return ok

	with fake_model(pace_ms=a.pace_ms) as port, pi_home(port) as home, workdir() as cwd:
		# The host's own diagnosis goes to a file, not to the terminal, when one is named.
		err = open(a.stderr, "w") if a.stderr else subprocess.DEVNULL
		wire = Wire(argv, pi_env(home, {"PI_TUI_HOST": " ".join(argv)}), cwd, err)
		try:
			# 1. The command the client sends is the command the host lists.
			commands = wire.ask("c1", type="get_commands")["data"]["commands"]
			names = {c["name"]: c["source"] for c in commands}
			check(f"get_commands lists {TREE_COMMAND} as an extension command",
			      names.get(TREE_COMMAND) == "extension", str(names))

			# 2. Two prompts, so the tree has a branch to move off: entries for the first turn are behind
			#    the second one's.
			wire.ask("p1", type="prompt", message="first turn")
			wire.settle()
			first = wire.ask("p2", type="prompt", message="second turn")
			# `started` is pi's answer to an ordinary prompt; `handled` is what a command answers, and that
			# difference is the client's completion signal for the navigation below.
			check("an ordinary prompt starts the model instead of being handled as a command",
			      first["data"]["disposition"] == "started", json.dumps(first))
			wire.settle()
			last = wire.ask("a1", type="get_last_assistant_text")["data"]["text"]
			check("the second turn's answer is the one on the leaf", "(prompt 2)" in (last or ""), str(last))

			# 3. The tree, and the earliest user entry behind the leaf.
			tree = wire.ask("t1", type="get_tree")["data"]
			nodes = walk(tree["tree"])
			users = [n for n in nodes if (n["entry"].get("message") or {}).get("role") == "user"]
			before = wire.ask("s1", type="get_state")["data"]
			messages_before = len(wire.ask("m1", type="get_messages")["data"]["messages"])
			check(f"the tree nests {len(nodes)} entries and names a leaf", tree["leafId"] is not None and len(nodes) > 2,
			      json.dumps([n["entry"]["type"] for n in nodes]))
			check("two user entries are behind the leaf", len(users) >= 2, str(len(users)))
			target = users[0]["entry"]["id"]

			# 4. The navigation: a prompt for the command, answered `handled`, the leaf moved, the file kept.
			answer = wire.ask("n1", type="prompt",
			                  message=f'/{TREE_COMMAND} {{"to":"{target}","summarize":false,"instructions":null}}')
			check("a navigation answers `handled`, which is the client's completion signal",
			      answer["data"]["disposition"] == "handled", json.dumps(answer))
			after = wire.ask("t2", type="get_tree")["data"]
			state = wire.ask("s2", type="get_state")["data"]
			messages_after = len(wire.ask("m2", type="get_messages")["data"]["messages"])
			# pi moves the leaf to the user row's **parent**: the row itself goes back to the editor, which is
			# the whole shape of a rewind (`agent-session.ts: "User message: leaf = parent"`).
			parent = users[0]["entry"].get("parentId")
			check(f"the leaf moved to the picked user row's parent ({str(tree['leafId'])[:8]} -> {str(after['leafId'])[:8]})",
			      after["leafId"] == parent, json.dumps({"leaf": after["leafId"], "parent": parent, "target": target}))
			check("the session file is the same file", state.get("sessionFile") == before.get("sessionFile"),
			      f"{before.get('sessionFile')} -> {state.get('sessionFile')}")
			check(f"the transcript collapsed to the new branch ({messages_before} -> {messages_after} messages)",
			      messages_after < messages_before, str(messages_after))

			# 5. The refusal: a navigation asked for while a run streams answers with a notice, because a
			#    thrown error would be the only thing that reached the person who picked the row.
			if a.pace_ms:
				wire.ask("p3", type="prompt", message="third turn")
				wire.event("agent_start", 60)
				refused = wire.ask("n2", type="prompt",
				                   message=f'/{TREE_COMMAND} {{"to":"{target}","summarize":false}}')
				check("a navigation during a stream still answers `handled` (a command, not a message)",
				      refused["data"]["disposition"] == "handled", json.dumps(refused))
				notice = wire.event("extension_ui_request", 30)
				said = (notice or {}).get("message") or (notice or {}).get("title") or ""
				check("and it is spoken as a notice, not thrown", "still finishing" in said, json.dumps(notice))
				wire.settle()
		finally:
			wire.close()

	sys.exit(report(checks, ""))


def report(checks, detail):
	failed = 0
	for name, ok in checks:
		print(f"{'ok  ' if ok else 'FAIL'} {name}")
		if not ok:
			failed += 1
	if failed and detail:
		print("   detail:", detail[:800])
	return 1 if failed else 0


if __name__ == "__main__":
	main()
