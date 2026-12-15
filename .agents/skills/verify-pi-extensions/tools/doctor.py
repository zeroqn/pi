#!/usr/bin/env python3
"""Answer "is this instance worth driving?" for a verification run, without starting anything.

Reads only: which host binary a run would drive, whether that binary carries this repository's builtins,
whether it is newer than the sources it was built from, which client exists, and whether the two
external tools a cell needs (the monty worker, and `zg`) are reachable. Exit status 1 if any check
fails, so a script can gate on it.

    python3 .agents/skills/verify-pi-extensions/tools/doctor.py
    python3 .agents/skills/verify-pi-extensions/tools/doctor.py --host tui/result-pi/bin/pi
"""

import argparse
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
TUI = REPO / "tui"

# A string only this repository's builtins carry: the host marks its sessions with the owner key.
BUILTIN_MARKER = b"pi-ask-user-question"
# Every non-test source under builtins/ can feed the compiled host, plus the manifest that selects entries.
# Tests, node_modules and scratch directories are excluded so a test edit does not claim a stale host.
SOURCE_DIRS = {"node_modules", "test", "tests", "__tests__", "scripts"}

results = []


def check(name, ok, detail, warn_only=False):
    results.append((name, ok, detail, warn_only))


def source_files():
    paths = [TUI / "nix" / "aot-plugins.txt"]
    builtins = REPO / "builtins"
    if builtins.is_dir():
        for root, dirs, files in os.walk(builtins):
            dirs[:] = [name for name in dirs if name not in SOURCE_DIRS and not name.startswith(".")]
            for name in files:
                if not name.endswith((".ts", ".tsx", ".js", ".mjs", ".cjs")):
                    continue
                if ".test." in name or ".spec." in name:
                    continue
                paths.append(Path(root) / name)
    return [path for path in paths if path.is_file()]


def newest_source():
    paths = source_files()
    if not paths:
        return None, None
    newest = max(paths, key=lambda path: path.stat().st_mtime)
    return newest, newest.stat().st_mtime


def candidate_hosts(explicit):
    if explicit:
        return [Path(explicit)]
    return [TUI / "results" / "pi" / "pi", TUI / "result-pi" / "bin" / "pi"]


def which(name):
    for directory in os.environ.get("PATH", "").split(os.pathsep):
        candidate = Path(directory) / name
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    return None


def main():
    ap = argparse.ArgumentParser(description="Read-only readiness check for a verification run.")
    ap.add_argument("--host", help="the host binary a run would drive")
    args = ap.parse_args()

    check("repository", (REPO / "builtins").is_dir() and (TUI / "nix" / "aot-plugins.txt").is_file(),
          str(REPO))

    hosts = candidate_hosts(args.host)
    host = next((path for path in hosts if path.is_file()), None)
    if host is None:
        host = which("pi")
    check("host binary", bool(host) and os.access(host, os.X_OK),
          str(host) if host else "no tui/results/pi/pi, no tui/result-pi/bin/pi, and no pi on PATH")

    version = ""
    if host:
        try:
            version = subprocess.run([str(host), "--version"], capture_output=True, text=True, timeout=20,
                                     stdin=subprocess.DEVNULL).stdout.strip()
        except (OSError, subprocess.SubprocessError) as error:
            version = f"did not answer --version ({error})"
    check("host answers --version", bool(version) and "did not answer" not in version, version or "no host")

    carries = False
    if host and version and "did not answer" not in version:
        try:
            carries = BUILTIN_MARKER in Path(host).read_bytes()
        except OSError:
            carries = False
    check("host carries this repository's builtins", carries,
          "marker found in the binary" if carries else
          "a stock pi has no code-mode: pass --host, or rebuild with `just pi-dev`")

    source, when = newest_source()
    if host and source and Path(host).is_file():
        stale = Path(host).stat().st_mtime < when
        check("host is newer than its sources", not stale,
              f"{source.relative_to(TUI.parent)} edited after the host was built — rebuild with `just pi-dev`"
              if stale else f"newest source: {source.relative_to(TUI.parent)}", warn_only=True)

    client = next((path for path in (TUI / "target" / "release" / "rpi", TUI / "result-rpi" / "bin" / "rpi")
                   if path.is_file()), which("rpi"))
    answered = False
    if client:
        try:
            answered = subprocess.run([str(client), "--help"], capture_output=True, text=True, timeout=20,
                                      stdin=subprocess.DEVNULL).returncode == 0
        except (OSError, subprocess.SubprocessError):
            answered = False
    check("client for the visual features", bool(client) and answered,
          f"{client} answers --help" if answered else "no rpi: run `just rpi-dev`, or skip the pty features",
          warn_only=True)

    monty = os.environ.get("MONTY_BIN", "")
    monty_version = ""
    if monty and Path(monty).is_file():
        try:
            monty_version = subprocess.run([monty, "--version"], capture_output=True, text=True, timeout=20,
                                           stdin=subprocess.DEVNULL).stdout.strip()
        except (OSError, subprocess.SubprocessError) as error:
            monty_version = str(error)
    check("monty worker for the kernel", bool(monty_version) and "Error" not in monty_version,
          f"{monty} ({monty_version})" if monty_version else
          "MONTY_BIN is unset or the file is missing: the shell's pinned kernel worker is unavailable")

    check("zg for the zvec features", which("zg") is not None, str(which("zg") or "not on PATH"), warn_only=True)

    skill_file = REPO / ".agents" / "skills" / "verify-pi-extensions" / "SKILL.md"
    inside = Path.cwd().resolve().is_relative_to(REPO.resolve())
    check("this skill is discovered from here", skill_file.is_file() and inside,
          "cwd is inside the repository and the project skill exists" if skill_file.is_file() and inside
          else "start the session inside extensions/; project skills also need project trust", warn_only=True)

    evidence = REPO / ".scratch" / "verify"
    try:
        evidence.mkdir(parents=True, exist_ok=True)
        probe = evidence / ".doctor-probe"
        probe.write_text("")
        probe.unlink()
        writable = True
    except OSError:
        writable = False
    check("evidence directory is writable", writable, str(evidence))

    width = max(len(name) for name, *_ in results)
    failed = 0
    for name, ok, detail, warn_only in results:
        if not ok and not warn_only:
            failed += 1
        state = "PASS" if ok else ("WARN" if warn_only else "FAIL")
        print(f"{state}  {name.ljust(width)}  {detail}")
    print("\nhost: " + (str(host) if host else "-"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
