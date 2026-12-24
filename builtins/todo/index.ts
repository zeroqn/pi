/**
 * The todo entry: a native `todowrite` tool, the same tool published on the tool bridge at
 * module load, the `todo` prompt section, and transcript-backed restore on session start/tree.
 */
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

import { runWrite, restoreSession, type TodoResult } from "./src/core.ts";
import { TODO_PARAMETERS } from "./src/schema.ts";

export const TODO_OWNER = "todo";
export const TODO_TOOL_NAME = "todowrite";
export const TODO_SLOT_KEY = "todo";

export const TODO_DESCRIPTION =
	"Manage the session task list. Call with todos=[...] to replace the complete list; include pending, in_progress, completed, and cancelled tasks that should remain visible.";

export const TODO_SNIPPET = "Manage a task list to track multi-step progress";

export const TODO_GUIDELINES = [
	"Use `await tool(\"todowrite\", todos=[...])` for non-trivial work spanning 3+ steps, multiple tasks, or a verify/fix loop; skip it for single-step work.",
	"Pass the COMPLETE updated todo list every time. The tool replaces the prior list rather than appending to it, so include pending, in_progress, completed, and cancelled tasks that should remain visible.",
	"When starting a task, mark exactly one todo `in_progress` before doing the work. Mark items `completed` immediately when done; use `cancelled` only for work that is no longer needed.",
	"Never mark a todo completed if verification is failing, implementation is partial, or an unresolved blocker remains. Keep it `in_progress` and add or update a todo for the blocker instead.",
];

export const TODO_SECTION = TODO_GUIDELINES.join("\n");

export function isSessionContext(ctx: unknown): boolean {
	const manager = (ctx as { sessionManager?: { getSessionId?: unknown } } | null)?.sessionManager;
	return Boolean(manager) && typeof manager?.getSessionId === "function";
}

const CATALOGUE_ENTRY = {
	name: TODO_TOOL_NAME,
	description: TODO_DESCRIPTION,
	snippet: TODO_SNIPPET,
	parameters: TODO_PARAMETERS,
};

export const todoPublication = {
	owner: TODO_OWNER,
	apiVersion: 1,
	catalogue: (ctx: unknown) => (isSessionContext(ctx) ? [CATALOGUE_ENTRY] : []),
	execute: async (name: string, params: Record<string, unknown>, ctx: unknown): Promise<TodoResult> => {
		if (name !== TODO_TOOL_NAME) {
			return {
				content: [{ type: "text", text: `todowrite: unknown tool "${name}". No state changed.` }],
				details: {},
				isError: true,
			};
		}
		return runWrite(params, ctx);
	},
};

const OWNERS_SYMBOL = Symbol.for("pi-tool-bridge:owners");

function ownersSlot(): Map<string, unknown> {
	const holder = globalThis as Record<symbol, unknown>;
	const existing = holder[OWNERS_SYMBOL];
	if (existing instanceof Map) return existing as Map<string, unknown>;
	const created = new Map<string, unknown>();
	holder[OWNERS_SYMBOL] = created;
	return created;
}

// Publish at module load so the name is present before any session composes, including children.
ownersSlot().set(TODO_SLOT_KEY, todoPublication);

export default function todo(pi: ExtensionAPI): void {
	pi.registerTool({
		name: TODO_TOOL_NAME,
		label: "Todos",
		description: TODO_DESCRIPTION,
		promptSnippet: TODO_SNIPPET,
		promptGuidelines: TODO_GUIDELINES,
		parameters: TODO_PARAMETERS,
		execute: async (
			_toolCallId: string,
			params: Record<string, unknown>,
			_signal: unknown,
			_onUpdate: unknown,
			ctx: unknown,
		): Promise<TodoResult> => runWrite(params, ctx),
	} as any);

	pi.on("session_start", (_event: unknown, ctx: unknown) => {
		restoreSession(ctx);
		return undefined;
	});

	pi.on("session_tree", (_event: unknown, ctx: unknown) => {
		restoreSession(ctx);
		return undefined;
	});

	pi.on("before_agent_start", (event: unknown) => {
		const sections = (event as { systemPromptOptions?: { sections?: Record<string, unknown> } } | undefined)
			?.systemPromptOptions?.sections;
		if (sections && typeof sections === "object" && !Array.isArray(sections)) {
			sections.todo = TODO_SECTION;
		}
		return undefined;
	});
}
