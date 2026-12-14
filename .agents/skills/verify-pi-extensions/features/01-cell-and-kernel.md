# A cell runs

The model answers a prompt by calling `python`, and what the cell prints comes back into the transcript.
The kernel is one persistent monty session per session, so a second prompt continues the same variables,
and a host function reached from the cell is what makes the surface more than a REPL.

## Sub-features

- `cell-run` runs Python source as a `python` tool call and returns its stdout to the transcript.
- `cell-host-function` reaches the host from inside the cell (`bash`, `find`, `grep`, `read_image`).
- `cell-error-shape` reports a failure as the tool's own result, with the Python traceback in the text.
- `kernel-reuse` keeps the kernel's variables and imports across prompts in one session.
- `kernel-rotation` replaces the kernel mid-cell when the suspension budget nears its ceiling.

## How to get to it (user POV)

- Ask pi to compute, inspect or run something; the model decides to call `python`, and the transcript
  shows the cell and its output.
- Run `pi --mode rpc` yourself and send a `prompt`; the `python` tool call and its result arrive as
  `tool_execution_start` / `tool_execution_end` records.
- `pi` on its own TUI shows the same call, because the tool is the same tool.

## Driving it with cell.py

Preconditions:

- `tools/doctor.py` exits 0, `MONTY_BIN` is set, and the host is newer than `builtins/`.
- The fixture cells are at `fixtures/hello.py` and the run has its own evidence directory.

- **Run a cell.** Run
  `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file .agents/skills/verify-pi-extensions/fixtures/hello.py --marker "MARKER hello" --marker MARKER-bash --name hello`.
  The driver prints `PASS`, and `cell-out.txt` holds `MARKER hello 4` followed by `MARKER-bash`.
- **Reach the host.** The second line of `hello.py` is `await bash('echo MARKER-bash')`; its `stdout`
  field is what prints `MARKER-bash`, so the marker proves the host answered a call from inside the cell.
- **Read the error shape.** Write a cell that catches its own failure and drive it:

  ```python
  try:
      1/0
  except Exception as error:
      print("MARKER error shape", type(error).__name__)
  ```

  Run `python3 .agents/skills/verify-pi-extensions/tools/cell.py --cell-file error.py --marker "MARKER error shape ZeroDivisionError"`.
  The marker is printed and the tool call itself reported no error.
- **Continue the kernel.** Pass two cell files,
  `--cell-file one.py --cell-file two.py`, where `two.py` prints a variable `one.py` assigned. Both
  markers are printed: the second prompt ran in the same kernel.
- **Proof.** `evidence.md` names the host binary and its version, the monty worker, and the checks table;
  `events.jsonl` holds the records; `sessions/` holds the session file the host wrote.
- **Watch the cell block.** In the client, drive one turn with
  `python3 tui/tools/harness/smoke_host.py --binary <abs>/rpi --host <abs>/pi` and read the screen it
  prints: the transcript shows the answer the host produced.

## Gotchas

- A cell that fails does not fail the drive: `cell.py` asserts the tool call returned without
  `isError`, so a proof of the error shape must catch the error inside the cell and print a marker.
- `await` outside an `async def` is a `SyntaxError` at the current worker (monty 1.7.0), and a host call
  left un-awaited is a coroutine that prints nothing. Every helper that awaits must be `async def`.
- A host call's result exists only in Python until the cell prints it. `await bash(...)` on its own line
  puts nothing in the transcript, or in `cell-out.txt`.
- Monty refuses source that starts with indentation. Write cells flush left.
- Without `MONTY_BIN` the tool reports `the python kernel is not running: …` and no cell runs; the
  doctor's monty line is the precondition, not a formality.
- The worker and the `@pydantic/monty` client speak a pinned protocol range; a worker the client's range
  excludes is refused at the handshake with a message naming both versions.
- Rotation is not cheap to drive: it needs a cell that suspends near the budget. There is no fixture
  for it, so it is unverified in this map.
