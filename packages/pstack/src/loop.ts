/**
 * The loop guard: a counted continuation at pi's own settle boundary.
 *
 * `/pstack loop on [max]` arms it for this session; the guard fires in `agent_before_settle`, appends a
 * reminder naming the goal and the remaining count, and asks pi for one more turn. A cell cannot host a
 * loop (ticket *The tool substitution table*), and this is the pi boundary that can.
 *
 * pi suppresses a requested continuation when the run was aborted while the handler ran, so an abort is
 * safe by construction. The bound is what keeps an unconditional `continue` from spinning.
 */
export const DEFAULT_MAX = 8;

export type LoopState = { max: number; left: number; goal: string };

/** The cap a `/pstack loop on` argument settles on: a positive integer, else the default. */
export function parseMax(args: string): { max: number; problem?: string } {
	const trimmed = args.trim();
	if (trimmed.length === 0) return { max: DEFAULT_MAX };
	const value = Number(trimmed);
	if (!Number.isInteger(value) || value <= 0) {
		return { max: DEFAULT_MAX, problem: `"${trimmed}" is not a positive integer; using ${DEFAULT_MAX}` };
	}
	return { max: Math.min(value, 100) };
}

/**
 * The entry the guard appends, or `undefined` when nothing should continue.
 *
 * One continuation per call: the caller decrements. The reminder restates the goal, because a model that
 * has been running for hours has the goal several compactions away.
 */
export function continuation(loop: LoopState): { content: string; left: number } | undefined {
	if (loop.left <= 0) return undefined;
	const left = loop.left - 1;
	const goal = loop.goal.trim().length > 0 ? loop.goal.trim() : "the task you were given";
	return {
		left,
		content:
			`pstack loop: ${left} continuation(s) left. Continue ${goal}. ` +
			"Do not stop while work that the goal names remains; when it is done, say so plainly and stop.",
	};
}
