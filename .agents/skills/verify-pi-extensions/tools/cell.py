#!/usr/bin/env python3
"""Drive one or more code-mode cells through this repository's AOT pi host.

The host is pi in `--mode rpc`; the model is a deterministic local server (`fake_model_cell.py`), so a
run needs no provider, no credentials and no network, and the same cell produces the same events. Each
`--cell` becomes one prompt; the fake model answers it with one `python` tool call and then `DONE`.

    python3 .agents/skills/verify-pi-extensions/tools/cell.py \
        --cell-file .agents/skills/verify-pi-extensions/fixtures/hello.py \
        --marker "MARKER hello"

Write the cell in a file (not in a shell argument): it is Python source with real newlines. A run writes
`evidence.md`, `cell-out.txt`, `events.jsonl`, `host-stderr.txt` and `prompts.txt` into the evidence
directory and exits 0 only when every prompt ran one `python` call without error and every marker was
printed.

`--host` takes the binary to drive (default: the tree's own build, `tui/results/pi/pi`). `--host-arg`
passes one argument to the host, e.g. `--host-arg=--readonly`. The run copies the session files the
host wrote into `sessions/`, so a failed run can be read back afterwards.
"""

import argparse
import datetime
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
HARNESS = REPO / "tui" / "tools" / "harness"
sys.path.insert(0, str(HARNESS))
import harness  # noqa: E402  (pi_home, pi_env, workdir, free_port)

MARK = "CELL:"
TOOL = "python"
DEFAULT_HOSTS = (
    REPO / "tui" / "results" / "pi" / "pi",
    REPO / "tui" / "result-pi" / "bin" / "pi",
)


def pick_host(explicit):
    if explicit:
        return Path(explicit)
    for candidate in DEFAULT_HOSTS:
        if candidate.exists():
            return candidate
    return Path(shutil.which("pi") or "pi")


def start_model(log):
    port = harness.free_port()
    proc = subprocess.Popen(
        [sys.executable, str(HERE / "fake_model_cell.py"), str(port)],
        stdout=log, stderr=subprocess.PIPE,
    )
    deadline = time.time() + 30
    while True:
        try:
            socket.create_connection(("127.0.0.1", port), timeout=0.5).close()
            return port, proc
        except OSError:
            if proc.poll() is not None or time.time() > deadline:
                proc.kill()
                raise SystemExit("the fake model server did not start")


def read_events(proc, deadline, events, out, record):
    """Read one run's records until `agent_settled`; append each event to `events`."""
    while time.time() < deadline:
        line = proc.stdout.readline()
        if not line:
            return False
        try:
            event = json.loads(line)
        except json.JSONDecodeError:
            continue
        events.append(event)
        kind = event.get("type")
        if kind == "tool_execution_start" and event.get("toolName") == TOOL:
            record["calls"] += 1
        if kind == "tool_execution_end" and event.get("toolName") == TOOL:
            result = event.get("result") or {}
            text = "\n".join(part.get("text", "") for part in result.get("content", []) if isinstance(part, dict))
            out.append(text)
            record["errors"] += 1 if event.get("isError") else 0
            record["duration_ms"] = event.get("durationMs")
        if kind == "agent_settled":
            return True
    return False


def main():
    ap = argparse.ArgumentParser(description="Drive code-mode cells through the repository's pi host.")
    ap.add_argument("--cell", action="append", default=[], help="cell source, inline (repeatable)")
    ap.add_argument("--cell-file", action="append", default=[], help="cell source from a file (repeatable)")
    ap.add_argument("--marker", action="append", default=[], help="string the collected output must contain (repeatable)")
    ap.add_argument("--host", help="the pi host to drive (default: tui/results/pi/pi, else pi on PATH)")
    ap.add_argument("--host-arg", action="append", default=[], help="extra argument for the host (repeatable)")
    ap.add_argument("--out", help="evidence directory (default .scratch/verify/<stamp>-<name>)")
    ap.add_argument("--name", help="a short name for the run, used in the default evidence directory")
    ap.add_argument("--timeout", type=float, default=180.0, help="seconds to wait for one prompt to settle")
    ap.add_argument("--rpc-json", help="write every RPC record to this file instead of events.jsonl")
    args = ap.parse_args()

    cells = list(zip([f"<inline {n}>" for n in range(1, len(args.cell) + 1)], args.cell))
    cells += [(path, Path(path).read_text()) for path in args.cell_file]
    if not cells:
        raise SystemExit("nothing to drive: pass --cell or --cell-file")
    markers = list(args.marker)
    host = pick_host(args.host)
    stamp = datetime.datetime.now().strftime("%Y-%m-%dT%H-%M-%S")
    if args.name:
        name = args.name
    elif cells[0][0].startswith("<"):
        name = "cell"
    else:
        name = Path(cells[0][0]).stem
    out = Path(args.out) if args.out else REPO / ".scratch" / "verify" / f"{stamp}-{name}"
    out.mkdir(parents=True, exist_ok=True)

    model_log = open(out / "model-stderr.txt", "w")
    port, model = start_model(model_log)
    evidence = {
        "host": str(host),
        "revision": "",
        "host_version": "",
        "monty": os.environ.get("MONTY_BIN", ""),
        "prompts": [path for path, _ in cells],
        "markers": markers,
    }
    try:
        with harness.pi_home(port) as home, harness.workdir() as cwd:
            env = harness.pi_env(home)
            argv = [str(host), "--mode", "rpc", "--model", "fake/fake-model", *args.host_arg]
            proc = subprocess.Popen(argv, cwd=str(cwd), env=env, stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            events, collected, records = [], [], []
            try:
                for index, (path, source) in enumerate(cells, start=1):
                    prompt = MARK + source
                    proc.stdin.write(json.dumps({"id": f"prompt-{index}", "type": "prompt", "message": prompt}).encode() + b"\n")
                    proc.stdin.flush()
                    record = {"prompt": path, "calls": 0, "errors": 0, "settled": False, "duration_ms": None,
                              "outputs": []}
                    before = len(collected)
                    record["settled"] = read_events(proc, time.time() + args.timeout, events, collected, record)
                    record["outputs"] = collected[before:]
                    records.append(record)
            finally:
                proc.stdin.close()
                try:
                    proc.wait(timeout=30)
                except subprocess.TimeoutExpired:
                    proc.kill()
                stderr = proc.stderr.read().decode("utf-8", "replace")
            sessions = home / "sessions"
            if sessions.is_dir():
                shutil.copytree(sessions, out / "sessions", dirs_exist_ok=True)
    finally:
        model.terminate()
        model.wait()
        model_log.close()

    (Path(args.rpc_json) if args.rpc_json else out / "events.jsonl").write_text(
        "".join(json.dumps(event, ensure_ascii=False) + "\n" for event in events))
    (out / "cell-out.txt").write_text("\n\n".join(text for text in collected) + "\n")
    (out / "host-stderr.txt").write_text(stderr)
    (out / "prompts.txt").write_text("".join(f"--- {path}\n{source}\n" for path, source in cells))
    try:
        evidence["host_version"] = subprocess.run([str(host), "--version"], capture_output=True, text=True,
                                                  timeout=20).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        evidence["host_version"] = ""

    try:
        head = subprocess.run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"], capture_output=True,
                              text=True, timeout=20).stdout.strip()
        dirty = subprocess.run(["git", "-C", str(REPO), "status", "--porcelain"], capture_output=True,
                               text=True, timeout=20).stdout.strip()
        evidence["revision"] = head + ("+dirty" if dirty else "")
    except (OSError, subprocess.SubprocessError):
        evidence["revision"] = ""

    joined = "\n".join(collected)
    checks = []
    for record in records:
        where = record["prompt"]
        checks.append((f"{where}: one `python` call", record["calls"] == 1, f"{record['calls']} call(s)"))
        checks.append((f"{where}: no tool error", record["errors"] == 0, f"{record['errors']} error(s)"))
        checks.append((f"{where}: settled", record["settled"], "agent_settled" if record["settled"] else "timed out"))
    for marker in markers:
        checks.append((f"marker {marker!r}", marker in joined, "printed" if marker in joined else "missing"))

    passed = all(ok for _, ok, _ in checks)
    lines = [
        f"# Cell drive — {'PASS' if passed else 'FAIL'}",
        "",
        f"- when: {stamp}",
        f"- host: `{evidence['host']}` ({evidence['host_version'] or 'version unknown'})",
        f"- revision: `{evidence['revision'] or 'unknown'}`",
        f"- monty: `{evidence['monty'] or '(not set — the kernel may not start)'}`",
        f"- arguments: `{' '.join(argv)}`",
        f"- evidence: `{out}`",
        "",
        "| check | result | observed |",
        "| --- | --- | --- |",
    ]
    lines += [f"| {name_} | {'PASS' if ok else 'FAIL'} | {seen} |" for name_, ok, seen in checks]
    lines += ["", "## The cell", ""]
    lines += [f"### {path}\n\n```python\n{source}```\n" for path, source in cells]
    lines += ["## The cell's output", "", "```text", joined.strip(), "```", ""]
    if stderr.strip():
        lines += ["## The host's stderr (tail)", "", "```text", "\n".join(stderr.strip().splitlines()[-30:]), "```", ""]
    (out / "evidence.md").write_text("\n".join(lines))

    print(f"{'PASS' if passed else 'FAIL'} {out}")
    for name_, ok, seen in checks:
        print(f"  {'ok  ' if ok else 'FAIL'} {name_}: {seen}")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
