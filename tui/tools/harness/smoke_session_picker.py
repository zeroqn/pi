#!/usr/bin/env python3
"""Is `rpi -r` the menu `pi -r` is?

Starts the client on a pty against a scripted model and a throwaway pi home, with two synthetic
sessions in pi's own store — one in the folder the client runs in, one in another project — then drives
the picker with pi's keys and reads **what is on the screen**, replayed into a VT100 grid:

1. the list draws: `Resume Session`, the scope, the sort, this folder's session, and no other project's;
2. the whole-file scan answers a row's message count (`2` messages, written a moment ago) and the text a
   query reaches into;
3. `Tab` draws the other project's session and says the scope is All;
4. `Ctrl+S` sorts by Recent, `Ctrl+N` keeps only named sessions, `Ctrl+P` puts the file path in a row;
5. `Ctrl+D` asks before it removes a row, refuses the row a tab has open, and Esc leaves every file in place.

No session is deleted and nothing the caller owns is written: the store is the script's own temporary
pi home, removed at the end unless `--keep` is given.

    ./smoke_session_picker.py --binary target/debug/rpi
"""

import argparse
import contextlib
import json
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from harness import MODEL_ARGS, Tty, fake_model, pi_env, pi_home  # noqa: E402
from vt100 import Screen  # noqa: E402

COLS = 120
ROWS = 40
PATIENCE = 10.0
CHECKS = []


def check(name, ok, detail=""):
    CHECKS.append((name, ok))
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else "  " + detail))


def rows_of(tty):
    """The screen as the user sees it: the whole pty stream replayed into a grid."""
    screen = Screen(COLS, ROWS)
    screen.feed(tty.buf)
    return ["".join(cells).rstrip() for cells in screen.grid]


def drain(tty, quiet=0.15, limit=3.0):
    """Every byte the client has written, not just what one read returns."""
    deadline = time.perf_counter() + limit
    while time.perf_counter() < deadline:
        if not tty.pump(quiet):
            return True
    return False


def wait_for(tty, needle, patience=PATIENCE):
    """Until {needle} is on the screen, and the screen as the text of that row."""
    end = time.perf_counter() + patience
    while time.perf_counter() < end:
        drain(tty, quiet=0.1, limit=0.2)
        rows = rows_of(tty)
        for row in rows:
            if needle in row:
                return True, "\n".join(rows)
        if needle in "\n".join(rows):
            return True, "\n".join(rows)
    return False, "\n".join(rows)


def wait_until(tty, predicate, patience=PATIENCE):
    """Until {predicate(screen)} holds on the VT100 grid, and the screen then."""
    end = time.perf_counter() + patience
    screen = ""
    while time.perf_counter() < end:
        drain(tty, quiet=0.1, limit=0.2)
        screen = "\n".join(rows_of(tty))
        if predicate(screen):
            return True, screen
    return False, screen


def line_with(text, needle):
    """The screen row holding {needle}, or the whole screen when nothing does."""
    for row in text.splitlines():
        if needle in row:
            return row
    return text


def dir_name_for(path):
    """pi's name for a folder's session directory: `--workspace-pi--`."""
    text = str(path)
    if text[:1] in ("/", "\\"):
        text = text[1:]
    return "--" + text.replace("/", "-").replace("\\", "-").replace(":", "-") + "--"


def write_session(dir_path, cwd, prompt, stamp, tail_id, named=None, answers=1):
    """One of pi's session files: a header, a prompt, then {answers} answers."""
    dir_path.mkdir(parents=True, exist_ok=True)
    path = dir_path / f"{stamp}_01a50000-0000-7000-8000-00000000{tail_id}.jsonl"
    lines = [json.dumps({"type": "session", "version": 3, "id": "01a50000", "timestamp": stamp, "cwd": str(cwd)})]
    lines.append(
        json.dumps(
            {
                "type": "message",
                "id": "u1",
                "parentId": None,
                "timestamp": stamp,
                "message": {"role": "user", "content": [{"type": "text", "text": prompt}]},
            }
        )
    )
    for index in range(answers):
        lines.append(
            json.dumps(
                {
                    "type": "message",
                    "id": f"a{index}",
                    "parentId": "u1",
                    "timestamp": stamp,
                    "message": {"role": "assistant", "content": [{"type": "text", "text": "an answer to it"}]},
                }
            )
        )
    if named:
        lines.append(
            json.dumps({"type": "session_info", "id": "n1", "parentId": "u1", "timestamp": stamp, "name": named})
        )
    path.write_text("\n".join(lines) + "\n")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", default="target/debug/rpi")
    parser.add_argument("--keep", action="store_true", help="leave the temporary pi home in place")
    parser.add_argument("--dump", action="store_true", help="print the screen after every step")
    args = parser.parse_args()
    binary = os.path.abspath(args.binary)

    root = Path(tempfile.mkdtemp(prefix="rpi-picker-"))
    folder = root / "proj"
    other = root / "elsewhere"
    folder.mkdir()
    other.mkdir()

    with fake_model() as port, pi_home(port) as home:
        sessions = home / "sessions"
        here = write_session(
            sessions / dir_name_for(folder), folder, "the current project session", "2026-12-09T10-00-00-000Z", "01"
        )
        there = write_session(
            sessions / dir_name_for(other),
            other,
            "another project's session",
            "2026-12-09T11-00-00-000Z",
            "02",
            named="named over there",
        )
        env = pi_env(home, {"PI_TUI_HOST": "pi --mode rpc " + " ".join(MODEL_ARGS)})
        tty = Tty([binary, "-r"], env, str(folder), cols=COLS, rows=ROWS)
        try:
            ok, screen = wait_for(tty, "Resume Session")
            check("the first frame is the session list", ok)
            # The first frame may already be counting the whole files: pi's own selector shows the same
            # `Loading 2/4` there, and the state line comes back when the read is done.
            header_now = line_with(screen, "Resume Session")
            check(
                "the header names the state, or the read it is doing",
                ("Current Folder" in header_now and "Sort: Threaded" in header_now)
                or "Loading" in header_now,
                header_now,
            )
            check(
                "this folder's session is a row",
                "the current project session" in screen,
                line_with(screen, "Sessions"),
            )
            check(
                "the other project's session is not",
                "another project's session" not in screen and "named over there" not in screen,
            )
            check(
                "the border lists the keys",
                "tab scope" in screen and "sort" in screen and "delete" in screen,
                line_with(screen, "tab scope"),
            )
            # The whole-file scan answers the row's count and its text: two messages, written a moment
            # ago, so the row reads `… 2 now`.
            ok, screen = wait_for(tty, "2 ")
            check("a row carries the scan's message count", ok, line_with(screen, "the current project"))
            check(
                "and the header goes back to its state",
                "Sort: Threaded" in line_with(screen, "Resume Session"),
                line_with(screen, "Resume Session"),
            )
            if args.dump:
                print("\n".join(rows_of(tty)))

            tty.send(b"\t")
            ok, screen = wait_for(tty, "All")
            check("Tab draws every project", "another project's session" in screen or "named over there" in screen, line_with(screen, "Resume Session"))
            check("and says the scope is All", "\u25c9 All" in screen, line_with(screen, "Resume Session"))

            tty.send(b"\x13")  # Ctrl+S
            ok, screen = wait_for(tty, "Recent")
            check("Ctrl+S cycles the sort to Recent", ok, line_with(screen, "Resume Session"))

            tty.send(b"\x0e")  # Ctrl+N
            ok, screen = wait_for(tty, "Named")
            check("Ctrl+N asks for named sessions only", ok, line_with(screen, "Resume Session"))
            ok, screen = wait_until(
                tty,
                lambda text: "named over there" in text and "the current project session" not in text,
            )
            check(
                "and keeps the one row that has a name",
                ok,
                screen if not ok else line_with(screen, "named over there"),
            )

            tty.send(b"\x10")  # Ctrl+P
            ok, screen = wait_until(tty, lambda text: "path (on)" in text and "sessions/" in text)
            check("Ctrl+P puts the file path in the row", ok, line_with(screen, "named over there"))

            tty.send(b"\t")  # back to this folder
            tty.send(b"\x0e")  # back to every name
            ok, screen = wait_for(tty, "Current Folder")
            check("Tab returns to this folder", ok, line_with(screen, "Resume Session"))

            # Ctrl+D asks before it removes anything, and Esc answers nothing.
            tty.send(b"\x04")
            ok, screen = wait_for(tty, "Delete session?")
            check("Ctrl+D asks before it deletes", ok, line_with(screen, "Delete"))
            tty.send(b"\x1b")  # Esc
            drain(tty)
            check("the question closes on Esc", "Delete session?" not in "\n".join(rows_of(tty)))
            check("nothing was removed", here.exists() and there.exists())

            # The row a tab resumes is the row it will not delete: Enter opens it, `/resume` lists it again as
            # the tab's own session, and `Ctrl+D` there refuses instead of asking.
            tty.send(b"\r")
            ok, screen = wait_for(tty, "an answer to it")
            check("Enter resumes the row under the cursor", ok, line_with(screen, "Resume Session"))
            tty.send(b"/resume\r")
            ok, screen = wait_for(tty, "Resume Session")
            check("/resume lists the sessions again", ok)
            tty.send(b"\x04")  # Ctrl+D
            ok, screen = wait_for(tty, "Cannot delete")
            check("Ctrl+D refuses the session this tab has open", ok, line_with(screen, "Resume Session"))
            tty.send(b"\x1b")  # Esc
            drain(tty)
            check("and the resumed session's file is still there", here.exists())
        finally:
            if args.dump:
                print("\n--- final screen ---")
                print("\n".join(rows_of(tty)))
            with contextlib.suppress(OSError):
                tty.quit(timeout=5)
            if args.keep:
                print(f"kept {home}")
            shutil.rmtree(home, ignore_errors=True)
            shutil.rmtree(root, ignore_errors=True)

    failed = [name for name, ok in CHECKS if not ok]
    print(f"\n{len(CHECKS) - len(failed)}/{len(CHECKS)} checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
