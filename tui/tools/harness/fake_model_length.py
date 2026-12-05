#!/usr/bin/env python3
"""A fake model whose first answer stops on `finish_reason: length` with a long way to go.

pi reads that as a recoverable length stop (`isRecoverableLength`: output below the model's
`maxTokens`), omits the attempt from the projection and runs the overflow recovery. Whether that
recovery reaches a `compaction_start` depends on there being enough conversation to summarize, so
this model exists to ask which the client can see.

    fake_model_length.py PORT [--pace-ms N]
"""

import json
import socket
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ANSWER = "The truncated answer MARKER-LENGTH: it ends where the model was cut off."
FOLLOW_UP = " And this is what the recovery added."
# pi's compaction asks the model for a summary of the conversation (`to summarize`, compaction.ts:507).
SUMMARY_ASK = "to summarize"
SUMMARY = "- the conversation so far"


def chunk(delta=None, finish=None, usage=None):
    body = {
        "id": "chatcmpl-length",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "fake-model",
        "choices": [] if usage else [{"index": 0, "delta": delta or {}, "finish_reason": finish}],
    }
    if usage:
        body["usage"] = usage
    return f"data: {json.dumps(body)}\n\n".encode()


def asks_for_a_summary(body):
    return any(
        SUMMARY_ASK in part.get("text", "")
        for message in body.get("messages", [])
        for part in (message.get("content") if isinstance(message.get("content"), list) else [])
        if isinstance(part, dict)
    )


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    attempts = 0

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
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0)) or b"{}"))
        # A summarization request is not an attempt: pi's compaction asks for one before it continues.
        if asks_for_a_summary(body):
            first, text = False, SUMMARY
        else:
            Handler.attempts += 1
            first = Handler.attempts == 1
            text = ANSWER if first else ANSWER + FOLLOW_UP
        out = [chunk({"role": "assistant", "content": ""})]
        for word in text.split(" "):
            out.append(chunk({"content": word + " "}))
        # `length` is recoverable while the output stays under the model's max tokens: pi omits the
        # attempt and runs the overflow recovery.
        out.append(chunk(finish="length" if first else "stop"))
        out.append(chunk(usage={"prompt_tokens": 900, "completion_tokens": 12, "total_tokens": 912}))
        out.append(b"data: [DONE]\n\n")

        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        for piece in out:
            self.wfile.write(f"{len(piece):x}\r\n".encode() + piece + b"\r\n")
            self.wfile.flush()
            time.sleep(PACE)
        self.wfile.write(b"0\r\n\r\n")
        self.wfile.flush()


PACE = 0.0

if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18080
    if "--pace-ms" in sys.argv:
        PACE = float(sys.argv[sys.argv.index("--pace-ms") + 1]) / 1000
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
