/**
 * The one request `/rpi-tree` takes, and why it is JSON.
 *
 * A command over the RPC wire is a single string (`prompt "/<name> <args>"`, `agent-session.ts:2186`),
 * so the fields a navigation needs — the target entry, whether to summarise the abandoned branch, and
 * the custom instructions when it does — have to travel as one argument. JSON is the shape that keeps
 * them named: an id can contain no space, but a summary instruction can contain anything, and a
 * positional form would have to invent an escaping rule for it.
 *
 *   /rpi-tree {"to":"<entryId>","summarize":false,"instructions":null}
 *
 * Unknown keys are refused rather than ignored: the caller is a program (the `rpi` client), so a key it
 * mistyped is a bug in the caller, and a slider that silently drops it would move the leaf without the
 * summary that was asked for.
 */

/** What a navigation asks pi for. `instructions` is only meaningful with `summarize`. */
export interface TreeRequest {
	to: string;
	summarize: boolean;
	instructions: string | undefined;
}

const KEYS = new Set(["to", "summarize", "instructions"]);

export class TreeRequestError extends Error {}

/** Parse the command's argument string, or throw a message the picker can show as a notice. */
export function parseTreeRequest(args: string): TreeRequest {
	const raw = args.trim();
	if (!raw) {
		throw new TreeRequestError(
			'usage: /rpi-tree {"to":"<entryId>","summarize":false,"instructions":null}',
		);
	}

	let value: unknown;
	try {
		value = JSON.parse(raw);
	} catch (error) {
		throw new TreeRequestError(
			`the request is not JSON (${error instanceof Error ? error.message : String(error)})`,
		);
	}
	if (typeof value !== "object" || value === null || Array.isArray(value)) {
		throw new TreeRequestError("the request must be a JSON object");
	}

	const record = value as Record<string, unknown>;
	for (const key of Object.keys(record)) {
		if (!KEYS.has(key)) {
			throw new TreeRequestError(
				`unknown key "${key}": a navigation takes only ${[...KEYS].map((k) => `"${k}"`).join(", ")}`,
			);
		}
	}

	const to = record.to;
	if (typeof to !== "string" || to.length === 0) {
		throw new TreeRequestError('"to" must be a non-empty entry id');
	}

	const summarize = record.summarize;
	if (summarize !== undefined && typeof summarize !== "boolean") {
		throw new TreeRequestError('"summarize" must be true or false');
	}

	const instructions = record.instructions;
	if (instructions !== undefined && instructions !== null && typeof instructions !== "string") {
		throw new TreeRequestError('"instructions" must be a string, or null');
	}
	if (instructions !== undefined && instructions !== null && summarize !== true) {
		throw new TreeRequestError('"instructions" needs "summarize": true, or pi ignores them');
	}

	return {
		to,
		summarize: summarize === true,
		instructions: typeof instructions === "string" ? instructions : undefined,
	};
}
