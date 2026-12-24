/**
 * The session-search entry: a native `session_search` tool, the same tool published on the tool
 * bridge at module load, and the short `session-search` prompt section that tells a cell both
 * modes exist and how to expand a hit.
 */
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

import { runSearch, type SearchResult } from "./src/core.ts";
import { SEARCH_PARAMETERS } from "./src/schema.ts";

export const SEARCH_OWNER = "session-search";
export const SEARCH_TOOL_NAME = "session_search";
export const SEARCH_SLOT_KEY = "session-search";

export const SEARCH_DESCRIPTION =
	"Search pi session transcripts (user and assistant text, including thinking) for matching text, or use mode \"read\" with session and entry_id to read the surrounding conversation. Defaults to the current cwd and the last 7 days; the current session is excluded.";

export const SEARCH_SNIPPET =
	'session_search: search pi session transcripts, or mode="read" with session and entry_id to expand a hit';

export const SEARCH_GUIDELINES = [
	'Call `await tool("session_search", query=...)` to search pi session transcripts; expand a hit with `await tool("session_search", mode="read", session="<id>", entry_id="<entry_id>")`.',
];

export const SEARCH_SECTION = [
	"`session_search` searches pi session transcripts (default current cwd and last 7 days); call `await tool(\"session_search\", query=...)`.",
	'Expand a hit with `await tool("session_search", mode="read", session="<id>", entry_id="<entry_id>")`.',
].join("\n");

export function isSessionContext(ctx: unknown): boolean {
	const manager = (ctx as { sessionManager?: { getSessionId?: unknown } } | null)?.sessionManager;
	return Boolean(manager) && typeof manager?.getSessionId === "function";
}

const CATALOGUE_ENTRY = {
	name: SEARCH_TOOL_NAME,
	description: SEARCH_DESCRIPTION,
	snippet: SEARCH_SNIPPET,
	parameters: SEARCH_PARAMETERS,
};

export const sessionSearchPublication = {
	owner: SEARCH_OWNER,
	apiVersion: 1,
	catalogue: (ctx: unknown) => (isSessionContext(ctx) ? [CATALOGUE_ENTRY] : []),
	execute: async (
		name: string,
		params: Record<string, unknown>,
		ctx: unknown,
	): Promise<SearchResult> => {
		if (name !== SEARCH_TOOL_NAME) {
			return {
				content: [{ type: "text", text: `session_search: unknown tool "${name}".` }],
				details: {},
				isError: true,
			};
		}
		return runSearch(params, ctx);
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
ownersSlot().set(SEARCH_SLOT_KEY, sessionSearchPublication);

export default function sessionSearch(pi: ExtensionAPI): void {
	pi.registerTool({
		name: SEARCH_TOOL_NAME,
		label: "Session search",
		description: SEARCH_DESCRIPTION,
		promptSnippet: SEARCH_SNIPPET,
		promptGuidelines: SEARCH_GUIDELINES,
		parameters: SEARCH_PARAMETERS,
		execute: async (
			_toolCallId: string,
			params: Record<string, unknown>,
			_signal: unknown,
			_onUpdate: unknown,
			ctx: unknown,
		): Promise<SearchResult> => runSearch(params, ctx),
	} as any);

	pi.on("before_agent_start", (event: unknown) => {
		const sections = (event as { systemPromptOptions?: { sections?: Record<string, unknown> } } | undefined)
			?.systemPromptOptions?.sections;
		if (sections && typeof sections === "object" && !Array.isArray(sections)) {
			sections["session-search"] = SEARCH_SECTION;
		}
		return undefined;
	});
}
