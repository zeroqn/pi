#!/usr/bin/env python3
"""A deterministic OpenAI-compatible model that runs the cell a prompt names.

Prompt form: the prompt ends with `CELL:` and then Python source. The model answers that prompt with
one `python` tool call whose `code` argument is exactly the source, and answers the tool's result with
`DONE`. Any prompt without the marker gets prose only, so a harness can drive a second turn.

    fake_model_cell.py PORT
"""
import json, socket, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MARK = "CELL:"
TOOL = "python"


def chunk(delta=None, finish=None, usage=None):
    body = {"id": "chatcmpl-cell", "object": "chat.completion.chunk", "created": 0, "model": "fake-model",
            "choices": [] if usage else [{"index": 0, "delta": delta or {}, "finish_reason": finish}]}
    if usage:
        body["usage"] = usage
    return f"data: {json.dumps(body)}\n\n".encode()


def text_of(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "".join(p.get("text", "") for p in content if isinstance(p, dict))
    return ""


def last_user(messages):
    prompt = ""
    for m in messages:
        if m.get("role") == "user":
            prompt = text_of(m.get("content"))
    return prompt


def tool_turns_since(messages):
    n = 0
    for m in messages:
        if m.get("role") == "user":
            n = 0
        elif m.get("role") == "tool":
            n += 1
    return n


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def setup(self):
        super().setup()
        self.connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    def log_message(self, *a):
        pass

    def do_GET(self):
        body = json.dumps({"object": "list", "data": [{"id": "fake-model", "object": "model"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        req = json.loads(raw or b"{}")
        messages = req.get("messages", [])
        prompt = last_user(messages)
        out = [chunk({"role": "assistant", "content": ""})]
        idx = prompt.find(MARK)
        if idx >= 0 and tool_turns_since(messages) == 0:
            cell = prompt[idx + len(MARK):]
            args = json.dumps({"code": cell})
            out.append(chunk({"tool_calls": [{"index": 0, "id": "call_cell", "type": "function",
                                              "function": {"name": TOOL, "arguments": ""}}]}))
            for i in range(0, len(args), 64):
                out.append(chunk({"tool_calls": [{"index": 0, "function": {"arguments": args[i:i + 64]}}]}))
            out.append(chunk(finish="tool_calls"))
        else:
            out.append(chunk({"content": "DONE"}))
            out.append(chunk(finish="stop"))
        out.append(chunk(usage={"prompt_tokens": 100, "completion_tokens": 10, "total_tokens": 110}))
        out.append(b"data: [DONE]\n\n")
        payload = b"".join(f"{len(p):x}\r\n".encode() + p + b"\r\n" for p in out) + b"0\r\n\r\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        self.wfile.write(payload)
        self.wfile.flush()


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18080
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
