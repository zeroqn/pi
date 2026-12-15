# A cell runs

The model answers a prompt by calling `python`, and what the cell prints comes back into the transcript.
The kernel is one persistent monty session per pi session, so a second prompt continues the same
variables, and a host function reached from the cell is what makes the surface more than a REPL.

## Sub-features

- `cell-run` runs Python source as a `python` tool call and returns its stdout to the transcript.
- `cell-host-function` reaches the host from inside the cell (`bash`, `find`, `grep`, `read_image`, plus
  background handles and contributed functions).
- `cell-error-shape` reports a failure in the tool result text with the Python traceback and
  `details.failed: true`, not as a tool error (`isError`).
- `kernel-reuse` keeps the kernel's variables, imports and definitions across prompts in one session.
- `kernel-rotation` replaces the kernel mid-cell when the suspension count reaches the rotation threshold
  (90% of the 100,000 suspension budget): it dumps the suspended snapshot and continues the same cell in a
  fresh checkout.

## How to get to it (user POV)

- Ask pi to compute, inspect or run something; the model decides to call `python`, and the transcript
  shows the cell and its output.
- Run `pi --mode rpc` yourself and send a `prompt`; the `python` tool call and its result arrive as
  `tool_execution_start` / `tool_execution_end` records.
- `pi` on its own TUI shows the same call, because the tool is the same tool.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0, `MONTY_BIN` is set, and the host is newer than `builtins/` (doctor's
  host-newer line is WARN-only: obey the warning and rebuild with `just pi-dev`).
- The fixture cells are at `fixtures/hello.py` and the run has its own evidence directory.

- **Run a cell.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file .agents/skills/verify-pi-extensions/fixtures/hello.py --marker "MARKER hello" --marker MARKER-bash --name hello`.
  The driver prints `PASS`, and `cell-out.txt` holds `MARKER hello 4` followed by `MARKER-bash`.
- **Reach the host.** The second line of `hello.py` is
  `print((await bash('echo MARKER-bash'))['stdout'].strip())`; its `stdout` field is what prints
  `MARKER-bash`, so the marker proves the host answered a call from inside the cell.
- **Read the error shape.** Write a cell that catches its own failure and drive it:

  ```python
  try:
      1/0
  except Exception as error:
      print("MARKER error shape", type(error).__name__)
  ```

  Run `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file error.py --marker "MARKER error shape ZeroDivisionError"`.
  The marker is printed and the tool call itself reported no error. An uncaught cell failure also returns
  its traceback in the tool result without `isError`; catching inside the cell is what lets it print a
  marker.
- **Continue the kernel.** Pass two cell files, `--cell-file one.py --cell-file two.py`, where `two.py`
  prints a variable `one.py` assigned. Both prompts run in one host session and one kernel, so the second
  prints the value. (`--cell-file` and `--cell` are repeatable; markers are checked against the joined
  output of all prompts in the run.)
- **Proof.** `evidence.md` names the host binary and its version, the monty worker, and the checks table;
  `events.jsonl` holds the records; `sessions/` holds the session file the host wrote.
- **Watch the transcript.** In the client, drive one turn with
  `python3 tui/tools/harness/smoke_host.py --binary <abs>/rpi --host <abs>/pi` and read the screen it
  prints: it proves the client handshake and renders the model's answer. `fake_model_corpus.py` has no
  `python` tool branch (its prompt keywords are `CODE`, `BASH` and `PLAIN`), so `smoke_host.py` does not
  show a python cell; use the cell lane for that, or extend the corpus model.

## Gotchas

- A cell that fails does not fail the drive: the kernel returns the traceback in the tool result text and
  sets `details.failed: true` rather than `isError`. `cell.py` therefore passes even for an uncaught
  failure; catch the error inside the cell when you need a marker the cell prints.
- `await` in a plain `def` is a `SyntaxError` at monty 1.7.0 (`'await' outside async function`), while
  module-level `await` and `await` inside an `async def` are accepted. Every helper that awaits a host
  function must be `async def`.
- A host call's result exists only in Python until the cell prints or returns it. A non-final
  `await bash(...)` contributes nothing to the transcript or `cell-out.txt`; a final expression is
  rendered as `# => {...}` by the kernel, so that value does appear.
- Monty refuses source that starts with indentation. Write cells flush left.
- A set `MONTY_BIN` that is missing or protocol-mismatched makes preflight report
  `the python kernel is not running: …` and no cell runs. With `MONTY_BIN` unset, preflight leaves
  resolution to the monty client's fallback; `doctor.py` checks the dev shell's pinned worker, so keep it
  set there.
- The worker and the `@pydantic/monty` client speak a pinned protocol range; a worker the client's range
  excludes is refused at the handshake with a message naming both versions.
- Rotation is not cheap to drive: it needs a cell that suspends near the budget. There is no fixture
  for it in this skill, so it is unverified in this map until one is added.
