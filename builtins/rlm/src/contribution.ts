/**
 * What rlm contributes to a kernel it does not own (map ticket 01 §4, ticket 03 C4/C5/C9).
 *
 * The three halves that matter, and why each is shaped the way it is:
 *
 *  - **The prelude tail** (`prelude-rlm.ts`): `_Rlm`, `agent_message`, `find_models`. Appended to
 *    code mode's base prelude, and contributed in the same call as the host functions it names —
 *    all-or-nothing, so a cell can never see a name whose host function was rejected. RSI
 *    contributes the `skills`/`skill` half of that tail, which composes after this one.
 *  - **The snippet connector and the delegation guideline.** Code mode's base snippet ends
 *    where rlm's phrase begins (`" and delegation"`), and guideline 7 is verbatim the entry
 *    it has always been, already last in the array — which is why the composed surface is
 *    byte-identical to the pre-split one for both (decision (D) removed only description
 *    fragments that sat mid-sentence; `.scratch/code-mode/acceptance-baseline.md`).
 *  - **Provenance.** Which journals this session replays and which scratch to seed from is
 *    rlm's rule (v1 ticket 13), so rlm answers and code mode reads.
 */
import type { KernelContribution } from "../../host-bridge/src/client";
import { journalSourceOf } from "./children";
import { PRELUDE_TAIL } from "./prelude-rlm";

/** The snippet's last words, verbatim: code mode's half stops where these begin. */
export const SNIPPET_CONNECTOR = " and delegation";

/**
 * Guideline 7 of the pre-split array, plus the join sentence (amended 2026-09-29, `.scratch/rlm-wait`
 * ticket 05: every promise in that last sentence is a decision that map made — it blocks the cell, it
 * defaults to 180 seconds, it returns status/tokens/the final answer, and the children it read stop
 * notifying). The base surface's own hashes do not move: this is rlm's contribution, and
 * `test/surface.test.ts` pins the base's three. What moves is the composed rlm guideline hash in
 * `.scratch/code-mode/acceptance-baseline.md`.
 *
 * A third sentence was added 2026-09-30 (same map, a live two-run probe: a resumed session has no
 * children at all, so `rlm.wait` on an older child's name refuses — `.scratch/rlm-wait/answer-correctness.md`).
 * It states the session scope and the transcript fallback rather than leaving the model to discover
 * the refusal.
 *
 * **Every method here needs `await`** — 2026-10-09, and the live acceptance found it the hard way: a print-mode
 * root session read `rlm.list()` without one, got a coroutine, and its cells failed and had to be re-run.
 * The prelude's `_Rlm` methods each *return* a host function's promise, so only `await rlm.list()` is a list.
 * The guideline's own mentions were fixed to say so (`.scratch/rlm-stop` `tools/live-*`), and
 * `test/guideline.test.ts` now pins the rule: every `rlm.<method>(` on the surface is preceded by `await`.
 *
 * Two sentences were added 2026-10-09 (`.scratch/rlm-stop`), and they are ticket 08's decided pair: the
 * staleness report, whose fields the kernel must actually publish (tickets 05 and 06) before the sentence
 * promises them, and the stop verb (tickets 03 and 04). Each landed in the build slice that made it true,
 * so no sentence here ever names a field or a verb the session does not have. The authority rule ("only a
 * child below this session can be stopped") is deliberately left to the refusal text, which is where a
 * model meets it — the guideline is read by a root, which has no such bound.
 *
 * **Split into three bullets (the delegation-usage amendment).** As one paragraph it had become a
 * reference card: it described every verb and never said when to delegate, so a root spawned only
 * when a skill told it to. Bullets 1 and 2 are the mandate and the join loop prime-agent carries in
 * its mandatory rules; bullet 3 is the mechanics, unchanged in substance and still holding ticket
 * 08's staleness-then-stop pair in order.
 */
export const RLM_GUIDELINES: string[] = [
	// The mandate and the trigger (the delegation-usage amendment): the guideline used to describe the
	// surface and never say when to reach for it, so a root delegated only when something outside the
	// prompt — a skill — told it to. This bullet is that instruction.
	"You are the root of an agent tree: work that is independent and substantial belongs in a child, not in your context. Delegate by default when a sub-task is a multi-file investigation, a second implementation to compare, an independent verification, or anything whose reading would otherwise fill your own context — `await rlm.spawn(name=..., prompt=...)` admits it and returns immediately, and the child runs in its own session and kernel. Do a single known lookup, edit, or command inline; delegate what you can state as a task.",
	// What a child runs on (2026-12-10): `thinking=` was accepted from the first version and reached no
	// child at all — `children.ts` never read it — and `model=` was taught nowhere, so a root spawned
	// children on whatever pi's settings said. The two facts a root gets wrong are stated here: the level
	// is refused rather than clamped, and an unnamed model is the settings default, not this session's.
	"Choose what a child runs on: `await rlm.spawn(name=..., prompt=..., model='provider/id', thinking='high')` takes pi's model reference, with a `:<level>` suffix as an alternative — `thinking=` wins over that suffix, and an unknown level is refused by name instead of being clamped silently. With neither given the child runs on the model and level in settings — the default model, not this session's — so name a model when the work needs a particular one; `await find_models(query)` lists the references this host has.",
	// The loop and the fan-in tactic (prime-agent's mandatory rules: "start independent workers without
	// waiting for each other sequentially" and "have children write files and read those files").
	"Reach for delegation without being asked, and fan out: spawn every independent piece before awaiting any of them, end the turn, then collect with `await rlm.wait(names)` after the completion notices arrive — it returns each finished child's status, tokens and final answer without waiting, and marks those notices read. A child still running makes `await rlm.wait(names)` refuse; use `await rlm.poll(id)` or `await rlm.list()` for status, and `await notify_after(seconds, label)` for a timed check-in. Have children write their result to a file and read that file, so the detail stays out of your context.",
	// The mechanics. Ticket 08's staleness-then-stop pair is preserved verbatim and in order
	// (`test/guideline.test.ts`), and every `rlm.<method>(` stays preceded by `await`.
	//
	// Amended 2026-11-22 (a kernel rebuild, measured with the real host functions): a journal rebuild
	// restores a handle as the dict the host returned, so its status is stale, and a cell killed after
	// `rlm.spawn` returned leaves a child with no handle in the next kernel. Both are readable live
	// through `list`/`poll`, which the model did not know to reach for.
	//
	// Amended again the same day (`.scratch/child-record/`): the spawner now writes an `rlm-spawn` entry,
	// so a restarted session lists its earlier children — as `gone`, with their transcripts — instead of
	// an empty list. The sentence that said a resumed session "has none" would have become false.
	"`await rlm.poll(id)` reads one child's status; `await rlm.list()` shows the children and their tokens; `await rlm.tree_cost()` totals what the whole tree has spent. Children belong to the session that spawned them, so a resumed or a forked session lists its earlier children as `gone`, with the transcript to read: they ended with the process that ran them, and an answer comes from that transcript rather than from a poll. After a kernel rebuild, a handle you kept is a snapshot of what the host returned then. A cell that died at a host call may have left a child whose handle never arrived. `await rlm.list()` names every child this session still has, and `await rlm.poll(name)` reads live status — so list before concluding that a missing handle means a missing child. A child that goes quiet past its declared expectation or the stale threshold sends one quiet notice, naming how long it has been quiet, what it is waiting on, and its last note; the same state is readable through `await rlm.poll(id)` and `await rlm.list()`. `await rlm.stop(id, reason=...)` ends an unwanted child and everything below it, releasing the session and keeping its record and transcript; `await rlm.remove(id)` forgets the record.",
];

export type ProvenanceInputs = {
	startReason?: string;
	previousSessionFile?: string;
	parentSessionFile?: string;
	isChild: boolean;
};

export function rlmContribution(options: {
	owner?: string;
	/** The delegation surface, bound to this session (root manager or the child's context). */
	hostFns: Record<string, (...args: unknown[]) => Promise<unknown>>;
	/** Notices are rlm's machinery; code mode raises them (ticket 03, C2). */
	onNotice: (notice: { key: string; content: string; customType?: string; cancelled?: () => boolean }) => void;
	provenance: ProvenanceInputs;
}): KernelContribution {
	return {
		owner: options.owner ?? "rlm",
		// The delegation surface, and nothing else. The learned-skill host functions and their
		// prelude lines are RSI's own contribution now (map ticket 04), and `onHostCall` — which
		// existed only to feed RSI — is gone from the contract with it.
		hostFns: options.hostFns,
		prelude: PRELUDE_TAIL,
		snippet: SNIPPET_CONNECTOR,
		guidelines: RLM_GUIDELINES,
		onNotice: options.onNotice,
		provenance: (_ctx: unknown, own: { sessionFile?: string; firstIndex?: number }) => {
			const source = journalSourceOf({
				ownSessionFile: own?.sessionFile,
				ownFirstIndex: own?.firstIndex,
				startReason: options.provenance.startReason,
				previousSessionFile: options.provenance.previousSessionFile,
				parentSessionFile: options.provenance.parentSessionFile,
				isChild: options.provenance.isChild,
			});
			if (!source) return { journals: [] };
			return { journals: source.files, seedScratchFrom: source.seedFrom };
		},
	};
}
