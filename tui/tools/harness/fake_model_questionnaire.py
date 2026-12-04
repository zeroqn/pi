#!/usr/bin/env python3
"""A deterministic model for `smoke_questionnaire.py`: one cell that asks, one that declines.

    ASKCELL  a `python` call whose cell asks a single-select and a multi-select question, then prints
             `CELLANSWER <cancelled> <answers>`.
    BACKCELL a `python` call whose cell asks two single-select questions: the walk's back step and its menu
             need two of the same kind, and the printed line shows the answers after a revision.
    CANCEL   a `python` call whose cell asks one question and prints the same line, for the two runs that
             answer it with the cancel chord: one with Esc, one with Ctrl-C.

Every other prompt is prose, so the harness can drive a second turn after either one. Streamed as one
write: the questionnaire's timing is the client's and the host's, not the model's.
"""

import json
import socket
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ASK = """r = await ask_user_question(questions=[
  {"question": "Which storage engine?", "header": "Store", "options": [
    {"label": "SQLite", "description": "One file, no server."},
    {"label": "Postgres", "description": "A real server."}]},
  {"question": "Which features?", "header": "Features", "multiSelect": True, "options": [
    {"label": "WAL", "description": "write-ahead log"},
    {"label": "Backup", "description": "nightly dumps"},
    {"label": "Metrics", "description": "prometheus"}]},
])
print("CELLANSWER", r["cancelled"], [a["answer"] for a in r["answers"]])"""

BACK = """r = await ask_user_question(questions=[
  {"question": "Which storage engine?", "header": "Store", "options": [
    {"label": "SQLite", "description": "One file, no server."},
    {"label": "Postgres", "description": "A real server."}]},
  {"question": "Which report?", "header": "Report", "options": [
    {"label": "Daily", "description": "one a day"},
    {"label": "Weekly", "description": "one a week"}]},
])
print("CELLANSWER", r["cancelled"], [a["answer"] for a in r["answers"]])"""

CANCEL = """r = await ask_user_question(questions=[
  {"question": "Which storage engine?", "header": "Store", "options": [
    {"label": "SQLite", "description": "One file, no server."},
    {"label": "Postgres", "description": "A real server."}]},
])
print("CELLANSWER", r["cancelled"], [a["answer"] for a in r["answers"]])"""


def chunk(delta=None, finish=None, usage=None):
	body = {
		"id": "chatcmpl-questionnaire",
		"object": "chat.completion.chunk",
		"created": 0,
		"model": "fake-model",
		"choices": [] if usage else [{"index": 0, "delta": delta or {}, "finish_reason": finish}],
	}
	if usage:
		body["usage"] = usage
	return f"data: {json.dumps(body)}\n\n".encode()


class Handler(BaseHTTPRequestHandler):
	protocol_version = "HTTP/1.1"

	def setup(self):
		super().setup()
		self.connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

	def log_message(self, *args):
		pass

	def do_GET(self):
		body = json.dumps({"object": "list", "data": [{"id": "fake-model", "object": "model"}]}).encode()
		self.send_response(200)
		self.send_header("Content-Type", "application/json")
		self.send_header("Content-Length", str(len(body)))
		self.end_headers()
		self.wfile.write(body)

	def do_POST(self):
		size = int(self.headers.get("Content-Length", 0))
		request = json.loads(self.rfile.read(size) or b"{}")
		prompt, turn, tool_text = "", 0, ""
		for message in request.get("messages", []):
			if message.get("role") == "user":
				prompt = json.dumps(message.get("content"))[:4000]
				turn = 0
			elif message.get("role") == "tool":
				turn += 1
				tool_text = json.dumps(message.get("content"))[:400]
		out = [chunk({"role": "assistant", "content": ""})]
		cell = (
			ASK
			if "ASKCELL" in prompt
			else BACK
			if "BACKCELL" in prompt
			else CANCEL
			if "CANCEL" in prompt
			else None
		)
		if turn == 0 and cell is not None:
			args = json.dumps({"code": cell})
			out.append(chunk({"tool_calls": [{"index": 0, "id": "call_python", "type": "function",
			                                  "function": {"name": "python", "arguments": ""}}]}))
			for i in range(0, len(args), 6):
				out.append(chunk({"tool_calls": [{"index": 0, "function": {"arguments": args[i:i + 6]}}]}))
			out.append(chunk(finish="tool_calls"))
		elif "LONG" in prompt:
			# Forty rows of prose: a transcript longer than the viewport, so a question that takes rows
			# from it would have to scroll it. `smoke_questionnaire.py` measures that.
			lines = "\n".join(f"LONG-ANSWER-{i + 1:02d} a line the transcript was showing" for i in range(40))
			out.append(chunk({"content": lines}))
			out.append(chunk(finish="stop"))
		else:
			out.append(chunk({"content": "TURN-DONE " + tool_text}))
			out.append(chunk(finish="stop"))
		out.append(chunk(usage={"prompt_tokens": 1000, "completion_tokens": 10, "total_tokens": 1010}))
		out.append(b"data: [DONE]\n\n")
		self.send_response(200)
		self.send_header("Content-Type", "text/event-stream")
		self.send_header("Cache-Control", "no-cache")
		self.send_header("Transfer-Encoding", "chunked")
		self.end_headers()
		self.wfile.write(b"".join(b"%x\r\n" % len(part) + part + b"\r\n" for part in out) + b"0\r\n\r\n")
		self.wfile.flush()


port = int(sys.argv[1])
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
