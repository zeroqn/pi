/**
 * The base surface is not free text: acceptance check 2 compares an rlm session's `python`
 * tool against recorded hashes, so these constants are pinned here. A change to any of them
 * is a change to what the model sees, and it fails this test on purpose.
 *
 * `.scratch/code-mode/acceptance-baseline.md` holds the same numbers, the three fragments
 * the split removed from the pre-split description, what rlm contributes in their place, and
 * the amendments since: code mode's own guidelines for searching contents, for finding
 * paths, and for listing a directory, then the rename of `find`'s first parameter from `glob`
 * to `pattern` — the name the host function actually binds. Those are why the second
 * guideline test below pins a *whole-array* hash while the first pins the six as of the
 * monty-1.0 amendment, which corrected the description's capability and working-directory
 * clauses and guideline 5's "no generators, inheritance or decorators", and the
 * background-handle amendment of 2026-09-29 — `h.poll()`, `h.output()` and `h.kill()` are host
 * calls and return coroutines, so the description that showed them unawaited taught a model to
 * print `<coroutine external_future(N)>` where a status belongs (measured live, `.scratch/mc-0441`
 * check 14; the package's own `test/prelude.test.ts` always awaited them). Then the data-plane amendment of 2026-09-29 — the description and the fifth guideline said reading many
 * files was *slow* through the kernel and to prefer `await bash("...")`, which was measured on monty 0.0.23
 * (48 ms/file) and is false on 1.0.0 (2.03 ms/file in-process, 2.08 ms/file live) — see
 * `.scratch/code-mode/datapath-1.0.md`. Then the os-subset amendment of 2026-09-29: the description
 * advertises `os` and `pathlib` as present modules with no intra-module caveat, so a cell's first
 * move on a tree is `os.path.isdir`/`os.walk` — both absent from monty's curated `os` (measured
 * live) — and guideline 9 now names them and the replacements. That is a post-split line, so only
 * the whole-array hash moved. Then the await-terminology amendment of 2026-09-30: the description
 * called a file read "one host call each", so a model wrote `await read_text(...)` and learned the
 * truth from `TypeError: 'str' object can't be awaited` (measured live, this session). A read and
 * `os.listdir`/`os.stat` are served by the workspace mount, which no journal records as a host call
 * — the same fact `rsi/src/journal.ts` states — so the surface now says *host function* for the
 * awaited family and mount read for the others. The description, the first six and the whole-array
 * hash move; the snippet does not. Then the pre-import amendment, also on 2026-09-30: the modules the
 * description lists are not bound in a cell until imported (the prelude imports only `os` and `json`),
 * so a description that listed them bare invited `pathlib.Path(ROOT)` and its `NameError` - the
 * description carries the caveat now, and only its hash moves. Then the scratch-destination amendment,
 * also on 2026-09-30: the description named SCRATCH but never told a cell to use it, so a cell that
 * needed a temp path wrote `/tmp/cang-msg.txt` and met the PermissionError the surface never warned
 * about. The clause joins the paragraph that introduces ROOT and SCRATCH, and only the description's
 * hash and length move — guidelines and snippet keep both. Then the await-in-a-plain-def amendment,
 * also on 2026-09-30: a live session defined `def sh(cmd): out = await bash(cmd); return
 * out["stdout"]` — accepted by monty, executed at call time, so the helper returned a `str` — and
 * only the *next* cell failed, at its own caret, with `TypeError: 'str' object can't be awaited`
 * where a model had aimed the `await`. Monty resolves `await` in any scope (a `lambda`, a
 * comprehension and a class body do the same thing, measured), CPython rejects the source at
 * compile time, and monty's own type checker computes that diagnostic and filters it out wholesale
 * (`crates/monty-type-checking/src/type_check.rs`, pending astral-sh/ty#2599). Guideline 5 gained
 * the rule — a helper that awaits a host function must be `async def` — so the first-six and
 * whole-array hashes move, and the description and snippet keep both. Then the tree-guidance
 * amendment, also on 2026-09-30: the os-subset clause was there and a live session still wrote
 * `for dp, dn, fn in os.walk('/workspace')` and reached for `bash("find ...")` when it failed, because
 * the same guideline that named the missing `os.walk` called `walk(path)` "not for a large tree" and
 * priced `bash("ls a b c d e")` as cheaper than five `os.listdir` calls -- the surface's own tree advice
 * pointed at the shell. Guideline 9 now leads with `await find(...)` and `walk(path)` and their costs,
 * names the idioms it replaces (`os.walk`'s loop, `os.path.join`/`isdir`/`getsize`) and keeps bash for
 * what the mount cannot see; the description's list of what monty lacks gains `os.path` and `os.walk`.
 * Guideline 9 is not among the first six, so the first-six hash holds; the description's and the
 * whole-array hash move, and the snippet keeps both of its numbers. Then the same amendment's second iteration,
 * also on 2026-09-30: that rewrite was measured and did not separate the arms (6/12 against 3/12, p = 0.40), and the
 * name it did not stop was `os.path.isdir` -- which it answered with `os.stat(p).st_size` and `exists(path)`, the
 * right facts in the wrong shape. `pathlib.Path` is the like-for-like monty already ships (`is_dir()`, `is_file()`,
 * `exists()`, `.stat().st_size`, `iterdir()`, `/`; no `rglob`/`glob`/`parents`/`home()`), so guideline 9 leads with it
 * and names what it cannot do. The description's clause carries the mapping too, so its hash and length and the
 * whole-array hash move a second time; the first six and the snippet hold. Then the bound amendment of
 * 2026-10-10 -- the tenth guideline, decided in `.scratch/long-work/issues/02-what-the-model-is-told.md`
 * and amended there by 03: a foreground `bash` waits forever unless a `timeout=` is passed, an
 * interrupted turn kills the call's process group, and work whose duration cannot be stated belongs in
 * the background (where `h.poll()` reports `age_ms` against `timeout_s`). It is the one clause on this
 * surface that describes what the *kernel* does rather than what a cell should write, which is why it
 * had to land after the abort's kill did (01) -- a surface sentence describing behaviour the kernel
 * does not have is a lie the model acts on, and this file has that failure in its history
 * (`<coroutine external_future(N)>`, the background-handle amendment of 2026-09-29). Only the
 * whole-array hash and the length move; the first six, the description and the snippet keep theirs.
 * Then the background-lease amendment of 2026-10-17: a background shell with no declared `timeout=`
 * used to be bounded by nothing but the session's end, and a session stays open — a job backgrounded
 * behind a script that blocked in a bare `wait` held a machine for eighteen hours with no notice ever
 * due, because a notice is raised when a handle *finishes* (`.scratch/bg-lease/REPORT.md`, diagnosed
 * from `diag-wait-issue-20261017.tar.gz`). The soft bound announced at an hour and the ten-minute
 * grace that follows it are the kernel's behaviour, so guideline 10 — the one clause on this surface
 * that describes the kernel rather than what a cell should write — carries the rule, and the
 * description's handle list gains `await h.extend(seconds)`. Both hashes move; the first six and the
 * snippet keep theirs.
 * Then the unbounded-foreground-call amendment, later the same day: guideline 10 said *a foreground
 * `bash` waits forever unless you pass `timeout=`* and that was literally true — monty's budget is
 * checked at interpreter checkpoints and its duration backstop compares a time the worker reports on
 * each protocol turn, so a cell parked in a host call reaches neither (measured, one kernel, same 2s
 * budget: a `while True: pass` ended at 2.4s, `await bash("sleep 60")` was still running at 90s). A
 * foreground call now gets `DEFAULT_FOREGROUND_SECONDS` (ten minutes) when the caller declared nothing,
 * and the kernel's own clock ends the cell at the cell's budget and kills what it was waiting on — both
 * of which the model has to know, so guideline 10 carries them. Only the whole-array hash moves; the
 * first six, the description and the snippet keep theirs.
 * Then the monty-1.4 amendment of 2026-10-27, which is the first one to *invert* earlier claims rather
 * than add to them: `match`/`case`, `hashlib`, `os.path`, `os.walk`, `os.scandir`, `Path.glob` and
 * `Path.rglob` all exist at 1.4.0, and every tree primitive answered in the sandbox is one host call for
 * the whole subtree where our `walk()` is one mount read per entry — so guideline 9 had been teaching the
 * expensive primitive as the cheap one. Guideline 6 gained the data-module clause (hashlib/csv/tomllib/
 * decimal rather than `sha256sum`/`awk`/`jq`), so both the first-six and the whole-array hashes move; the
 * description moves with the six new modules, the loss of "no match statements", and the scan's entry cap.
 * The measurement and its probe are `.scratch/toolchain-1.4.0/` (monty-delta.md §2, `probe/`).
 * Then the monty-1.7.0 amendment of 2026-11-26: the beta resolved `await` in any scope, and the final
 * release refuses it outside an `async def` with CPython's own `SyntaxError: 'await' outside async
 * function`, while module-level `await` still runs. Guideline 5's rule is unchanged and its rationale
 * becomes that refusal, so the first-six and the whole-array hashes move; the description and the
 * snippet keep theirs. Measured at the pinned worker by `test/surface-claims.test.ts`.
 *
 * **Then the non-blocking-waits amendment of 2026-12-28** (tickets 02-06): the description's sleep
 * clause becomes the sleep refusal and `notify_after`/`cancel_notify` sentence, and guideline 10 is
 * rewritten to forbid waiting in a cell and to carry the 60-second foreground bash cap. Only the
 * description and the whole-array hash move; the first six and the snippet keep theirs.
 */
import { describe, expect, it } from "bun:test";
import { createHash } from "node:crypto";
import { BASE_DESCRIPTION, BASE_GUIDELINES, BASE_SNIPPET } from "../src/surface";

const sha = (text: string) => createHash("sha256").update(text, "utf8").digest("hex");

describe("the base surface (acceptance check 2)", () => {
	it("keeps the pre-split description, minus the three rlm fragments, corrected for monty 1.4", () => {
		expect(sha(BASE_DESCRIPTION)).toBe("3d8f520b43a6b8edca5c19087552388462c76e64336cdcd2b613b6d4b24eb548");
		expect(BASE_DESCRIPTION).toContain("put throwaway files there rather than under /tmp");
		expect(BASE_DESCRIPTION).not.toContain("rlm.spawn");
		expect(BASE_DESCRIPTION).not.toContain("agent_message");
	});

	it("keeps the pre-split snippet, ending where rlm's connector begins", () => {
		expect(BASE_SNIPPET).toBe("Run Python in a persistent kernel with host-bridged shell, search, image reads");
	});

	it("keeps the first six guidelines, in order (as of the monty-1.7.0 amendment)", () => {
		expect(sha(BASE_GUIDELINES.slice(0, 6).join("\n"))).toBe("901b679b7b6585c76de707eacf07751cc3091a3010e22bbad03ee1ec679f45df");
		expect(BASE_GUIDELINES[0]).toStartWith("Use python for work that is stateful");
	});

	// The four deliberate additions since the split: search, find, list, and -- since
	// `.scratch/long-work` -- bounding what you cannot predict. They are here rather than in a
	// contribution because they route what code mode owns, and they are pinned because they are what
	// the model reads: a cell that never sees them reaches for bash, or waits forever for a command
	// that had no business being in the foreground.
	it("carries the four added guidelines, the only lines since the split", () => {
		expect(BASE_GUIDELINES.length).toBe(10);
		expect(sha(BASE_GUIDELINES.join("\n"))).toBe("733b86bf2a6f8d212d8c42249f0f454ad5a7f266abca4dcca66a1a74d91339ff");
		expect(BASE_GUIDELINES[6]).toStartWith("In python, search file contents with");
		expect(BASE_GUIDELINES[7]).toStartWith("In python, find paths with");
		expect(BASE_GUIDELINES[8]).toStartWith("In python, path tests are `os.path.isdir(p)`");
		expect(BASE_GUIDELINES[9]).toStartWith("In python, never wait inside a cell");
	});
});
