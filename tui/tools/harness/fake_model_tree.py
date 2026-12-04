#!/usr/bin/env python3
"""A deterministic model for `smoke_tree.py`: plain prose, never a tool call.

The tree smoke needs two things a tool-calling model cannot give it. It needs each turn to be one
assistant message, so a tree row is one turn and a search finds exactly one entry. And it needs a
*summarised* branch move to succeed: pi refuses a branch summary whose answer holds a tool call
(`Branch summarization attempted to call a tool`), and its summariser sends no tools, so this model
answers a request without tools with `SUMMARY-DONE` and every other request with `TURN-DONE <n>`.

Usage: fake_model_tree.py PORT [--pace-ms N]
"""

import json
import os
import socket
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PACE = 0.0


def chunk(delta=None, finish=None):
	body = {
		"id": "chatcmpl-tree",
		"object": "chat.completion.chunk",
		"created": 0,
		"model": "fake-model",
		"choices": [{"index": 0, "delta": delta or {}, "finish_reason": finish}],
	}
	return f"data: {json.dumps(body)}\n\n".encode()


class Handler(BaseHTTPRequestHandler):
	protocol_version = "HTTP/1.1"

	def setup(self):
		super().setup()
		# (Nagle would hold the small SSE writes until the client's delayed ACK.)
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
		turns = sum(1 for message in request.get("messages", []) if message.get("role") == "user")
		# The summariser sends no tools and wants prose; a turn may carry the session's tools. With
		# TREE_SUMMARY_TOOL set, the summary answers with a tool call instead — pi refuses that
		# (`Branch summarization attempted to call a tool`), which is how `smoke_tree.py --summary-refusal`
		# proves the client says so rather than claiming the move.
		out = [chunk({"role": "assistant", "content": ""})]
		if not request.get("tools") and os.environ.get("TREE_SUMMARY_TOOL"):
			args = json.dumps({"path": "fixture/agent-session.ts"})
			out.append(chunk({"tool_calls": [{"index": 0, "id": "call_summary", "type": "function",
			                                  "function": {"name": "read", "arguments": ""}}]}))
			for i in range(0, len(args), 8):
				out.append(chunk({"tool_calls": [{"index": 0, "function": {"arguments": args[i:i + 8]}}]}))
			out.append(chunk(finish="tool_calls"))
		else:
			answer = "SUMMARY-DONE" if not request.get("tools") else f"TURN-DONE {turns}"
			for word in answer.split(" "):
				out.append(chunk({"content": word + " "}))
			out.append(chunk({"content": "\n\n"}))
			out.append(chunk(finish="stop"))
		out.append(b"data: [DONE]\n\n")
		self.send_response(200)
		self.send_header("Content-Type", "text/event-stream")
		self.send_header("Cache-Control", "no-cache")
		self.send_header("Transfer-Encoding", "chunked")
		self.end_headers()
		if PACE:
			for piece in out:
				self.wfile.write(f"{len(piece):x}\r\n".encode() + piece + b"\r\n")
				self.wfile.flush()
				time.sleep(PACE)
			self.wfile.write(b"0\r\n\r\n")
			self.wfile.flush()
			return
		self.wfile.write(b"".join(b"%x\r\n" % len(part) + part + b"\r\n" for part in out) + b"0\r\n\r\n")
		self.wfile.flush()


PACE = (float(sys.argv[sys.argv.index("--pace-ms") + 1]) / 1000 if "--pace-ms" in sys.argv else 0.0)
port = int(sys.argv[1])
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
