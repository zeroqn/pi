#!/usr/bin/env python3
"""A fake model whose first answer dies after its whole text arrived, so pi retries it.

pi's OpenAI-compatible client throws "Stream ended without finish_reason" for a stream that ends
without the terminal chunk, and `isRetryableAssistantError` retries text matching "ended without".
The assistant message that ends up in pi's raw history therefore carries the complete answer, and
`_prepareRetry` omits it from the projection before the second attempt. Both attempts answer with
the same words, which is the shape a client that mirrors the raw rows renders twice.

    fake_model_retry.py PORT [--pace-ms N]
"""

import json
import socket
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# The answer both attempts give. One line, so a screen that shows it twice is unambiguous.
ANSWER = "The retried answer MARKER-ONE-ONLY: one attempt reaches the screen."


def chunk(delta=None, finish=None, usage=None):
    body = {
        "id": "chatcmpl-retry",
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
    posts = 0
    abbreviations = {}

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
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        Handler.posts += 1
        attempt = Handler.posts
        chunkify = chunk({"role": "assistant", "content": ""})
        words = [chunk({"content": word + " "}) for word in ANSWER.split(" ")]
        out = [chunkify, *words]
        # The first attempt ends here: no finish_reason, no usage, no [DONE]. The second one finishes.
        if attempt > 1:
            out.append(chunk(finish="stop"))
            out.append(chunk(usage={"prompt_tokens": 100, "completion_tokens": 12, "total_tokens": 112}))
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
