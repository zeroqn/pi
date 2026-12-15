#!/usr/bin/env python3
"""Answer "is this instance worth driving?" for a tui verification run, without starting anything.

Reads only: which client and host binaries a run would drive, whether each answers, whether the host
carries this repository's builtins, whether either binary is older than the sources it was built from,
and whether the tools a probe needs (python3, the monty worker, the evidence directory) are reachable.
Exit status 1 if any check fails.

    python3 .agents/skills/verify-pi-tui/tools/doctor.py
    python3 .agents/skills/verify-pi-tui/tools/doctor.py --client target/release/rpi --host results/pi/pi
"""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
TUI = HERE.parents[3]
# A string only this repository's builtins carry (the ask-user-question contributor key).
BUILTIN_MARKER = b"pi-ask-user-question"
SOURCE_DIRS = {"node_modules", "test", "tests", "__tests__", "scripts"}
REQUIRED_PROBES = (
    "harness.py",
    "vt100.py",
    "smoke_host.py",
    "mention_probe.py",
    "smoke_tree.py",
    "smoke_session_picker.py",
    "smoke_questionnaire.py",
    "smoke_dialogs.py",
    "smoke_advisor.py",
    "smoke_config_reload.py",
)

results = []


def check(name, ok, detail, warn_only=False):
    results.append((name, ok, detail, warn_only))


def which(name):
    for directory in os.environ.get("PATH", "").split(os.pathsep):
        candidate = Path(directory) / name
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    return None


def run_version(path, flag="--version"):
    try:
        proc = subprocess.run(
            [str(path), flag],
            capture_output=True,
            text=True,
            timeout=20,
            stdin=subprocess.DEVNULL,
        )
    except (OSError, subprocess.SubprocessError) as error:
        return None, f"did not answer {flag} ({error})"
    text = (proc.stdout or proc.stderr).strip()
    if proc.returncode != 0 or not text:
        return None, f"did not answer {flag} (exit {proc.returncode})"
    return text, ""


def carries_marker(path):
    try:
        with open(path, "rb") as handle:
            while True:
                chunk = handle.read(8 << 20)
                if not chunk:
                    return False
                if BUILTIN_MARKER in chunk:
                    return True
    except OSError:
        return False


def client_sources():
    paths = [TUI / "Cargo.toml", TUI / "Cargo.lock"]
    crates = TUI / "crates"
    if crates.is_dir():
        for root, dirs, files in os.walk(crates):
            dirs[:] = [name for name in dirs if name not in SOURCE_DIRS and not name.startswith(".")]
            for name in files:
                if name.endswith(".rs"):
                    paths.append(Path(root) / name)
    return [path for path in paths if path.is_file()]


def host_sources():
    paths = [TUI / "nix" / "aot-plugins.txt"]
    builtins = TUI.parent / "builtins"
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


def newest(paths):
    if not paths:
        return None, None
    newest_path = max(paths, key=lambda path: path.stat().st_mtime)
    return newest_path, newest_path.stat().st_mtime


def candidate_clients(explicit):
    if explicit:
        return [Path(explicit)]
    return [TUI / "target" / "release" / "rpi", TUI / "result-rpi" / "bin" / "rpi"]


def candidate_hosts(explicit):
    if explicit:
        return [Path(explicit)]
    return [TUI / "results" / "pi" / "pi", TUI / "result-pi" / "bin" / "pi"]


def main():
    ap = argparse.ArgumentParser(description="Read-only readiness check for a tui verification run.")
    ap.add_argument("--client", help="the rpi binary a run would drive")
    ap.add_argument("--host", help="the pi host binary a run would drive")
    args = ap.parse_args()

    check(
        "tui workspace",
        (TUI / "tools" / "harness").is_dir() and (TUI / "Cargo.toml").is_file(),
        str(TUI),
    )

    clients = candidate_clients(args.client)
    client = next((path for path in clients if path.is_file()), None)
    if client is None:
        client = which("rpi")
    client_detail = str(client) if client else "no target/release/rpi, no result-rpi/bin/rpi, and no rpi on PATH"
    check("client binary", bool(client) and os.access(client, os.X_OK), client_detail)
    client_version = ""
    if client:
        client_version, error = run_version(client, "--version")
        check(
            "client answers --version",
            bool(client_version),
            client_version or error,
        )
    else:
        check("client answers --version", False, "no client binary")

    if client and client_version:
        newest_path, when = newest(client_sources())
        if newest_path and when:
            stale = Path(client).stat().st_mtime < when
            check(
                "client is newer than its sources",
                not stale,
                f"{newest_path.relative_to(TUI)} edited after the client was built — rebuild with `just rpi-dev`"
                if stale
                else f"newest source: {newest_path.relative_to(TUI)}",
                warn_only=True,
            )

    hosts = candidate_hosts(args.host)
    host = next((path for path in hosts if path.is_file()), None)
    if host is None:
        host = which("pi")
    check(
        "host binary",
        bool(host) and os.access(host, os.X_OK),
        str(host) if host else "no results/pi/pi, no result-pi/bin/pi, and no pi on PATH",
    )
    host_version = ""
    if host:
        host_version, error = run_version(host, "--version")
        check("host answers --version", bool(host_version), host_version or error)
    else:
        check("host answers --version", False, "no host binary")

    if host and Path(host).resolve() == (TUI / "results" / "pi" / "pi").resolve():
        expected = TUI / "results" / "pi"
        package_dir = os.environ.get("PI_PACKAGE_DIR", "")
        matches = bool(package_dir) and Path(package_dir).resolve() == expected.resolve()
        check(
            "PI_PACKAGE_DIR for the checkout host",
            matches,
            f"PI_PACKAGE_DIR={package_dir}" if matches else
            f"PI_PACKAGE_DIR is {package_dir or 'unset'}; the checkout host expects {expected} — enter `nix develop`",
            warn_only=True,
        )

    carries = bool(host) and carries_marker(host)
    check(
        "host carries this repository's builtins",
        carries,
        "marker found in the binary" if carries else
        "a stock pi lacks code-mode and ask-user-question: pass the tree or shell host, or rebuild with `just pi-dev`",
        warn_only=True,
    )

    if host and host_version:
        newest_path, when = newest(host_sources())
        if newest_path and when:
            stale = Path(host).stat().st_mtime < when
            check(
                "host is newer than its sources",
                not stale,
                f"{newest_path.relative_to(TUI.parent)} edited after the host was built — rebuild with `just pi-dev`"
                if stale
                else f"newest source: {newest_path.relative_to(TUI.parent)}",
                warn_only=True,
            )

    missing = [name for name in REQUIRED_PROBES if not (TUI / "tools" / "harness" / name).is_file()]
    check(
        "harness probes exist",
        not missing,
        "all mapped probes present" if not missing else "missing: " + ", ".join(missing),
    )

    python = shutil.which("python3")
    check("python3 for the probes", python is not None, python or "python3 is not on PATH")

    monty = os.environ.get("MONTY_BIN", "")
    monty_version = ""
    monty_error = "MONTY_BIN is unset or the file is missing"
    if monty and Path(monty).is_file():
        monty_version, monty_error = run_version(monty, "--version")
    check(
        "monty worker for the kernel",
        bool(monty_version),
        f"{monty} ({monty_version})" if monty_version else monty_error,
    )

    zg = which("zg")
    check(
        "zg for host startup",
        zg is not None,
        str(zg) if zg else "not on PATH: host extension startup may stall while looking for it",
        warn_only=True,
    )

    pi_on_path = which("pi")
    check(
        "pi on PATH for probes without --host",
        pi_on_path is not None,
        str(pi_on_path) if pi_on_path else "not on PATH: enter `nix develop` or put results/pi first on PATH",
        warn_only=True,
    )

    skill_file = TUI / ".agents" / "skills" / "verify-pi-tui" / "SKILL.md"
    try:
        inside = Path.cwd().resolve().is_relative_to(TUI.resolve())
    except OSError:
        inside = False
    check(
        "this skill is discovered from here",
        skill_file.is_file() and inside,
        "cwd is inside extensions/tui and the project skill exists"
        if skill_file.is_file() and inside
        else "start the session inside extensions/tui/; project skills also need project trust",
        warn_only=True,
    )

    evidence = TUI / ".scratch" / "verify-tui"
    writable = False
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
    print("\nclient: " + (str(client) if client else "-"))
    print("host:   " + (str(host) if host else "-"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
