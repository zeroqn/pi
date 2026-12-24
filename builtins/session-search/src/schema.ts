/**
 * The plain JSON Schema for `session_search`, shared by the native pi tool and the tool-bridge
 * publication. No property is required at the top level because search and read modes take
 * different arguments; the core validates the combination for the selected mode.
 */
export const SEARCH_PARAMETERS = {
	type: "object",
	properties: {
		query: {
			type: "string",
			description:
				"Text to find in session transcripts (case-insensitive; whitespace is normalized so a phrase can span a newline). Required in search mode.",
		},
		session: {
			type: "string",
			description:
				"Read mode only: a session id (header UUID) or an absolute path to a .jsonl session file under the pi sessions directory.",
		},
		entry_id: {
			type: "string",
			description:
				"Read mode only: the anchor entry id to read around; defaults to the branch leaf.",
		},
		mode: {
			type: "string",
			enum: ["search", "read"],
			default: "search",
			description: '"search" (default) finds matching entries; "read" returns the conversation around one entry.',
		},
		days: {
			type: "number",
			default: 7,
			description:
				"Search mode only: only consider session files modified within this many days; 0 or less means no time limit.",
		},
		cwd: {
			type: "string",
			description:
				'Search mode only: workspace cwd whose sessions are searched (defaults to this session\'s cwd), or "all" for every workspace directory.',
		},
		limit: {
			type: "number",
			default: 10,
			description: "Search mode only: maximum hits returned, clamped to 1..50.",
		},
		include_tools: {
			type: "boolean",
			default: false,
			description:
				"Search mode only: also search toolResult text and toolCall arguments (default false searches user/assistant text and thinking only).",
		},
		regex: {
			type: "boolean",
			default: false,
			description:
				"Search mode only: treat query as a JavaScript regular expression (case-insensitive) instead of literal text.",
		},
		before: {
			type: "number",
			default: 5,
			description: "Read mode only: how many message entries before the anchor to include, clamped to 0..30.",
		},
		after: {
			type: "number",
			default: 5,
			description: "Read mode only: how many message entries after the anchor to include, clamped to 0..30.",
		},
	},
	additionalProperties: false,
} as const;
