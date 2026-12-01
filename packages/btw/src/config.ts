/**
 * config — the house config convention, for the two knobs the side thread kept out of the TUI.
 *
 * `<agentDir>/extension-configs/btw/btw.jsonc` — JSONC, optional, malformed content is a warning in the
 * session record rather than a failure (the loader shape `rsi/config.ts`, `ask-user-question/config.ts`
 * and `advisor/config.ts` already use). Three knobs survive upstream's `pi-btw.json`:
 *
 *   model          the side thread's model, `"provider/model-id"` (the older `"provider:modelId"` is still
 *                  read). Absent means the session's active model.
 *   thinkingLevel  `"off" | "minimal" | … | "max"`. Absent means the session's active level.
 *   guidance       overrides for the prose the model is given.
 *
 * Upstream's other knobs were the TUI's (layout, side-pane ratio, copy-on-select, key overrides,
 * remembering a thinking-level change made in the workspace). They have no meaning where the port kept
 * no workspace, so they are not read at all rather than read and ignored.
 *
 * Never throws: a missing file is a first run, and unreadable or malformed content is a warning plus the
 * default. A side thread that refuses to open over a stray comma is worse than one on the default model.
 */
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";

import { getAgentDir } from "@earendil-works/pi-coding-agent";

/** The levels upstream allowed, "off" included: upstream sends no `reasoning` at "off". */
export const BTW_THINKING_LEVELS = ["off", "minimal", "low", "medium", "high", "xhigh", "max"] as const;
export type BtwThinkingLevel = (typeof BTW_THINKING_LEVELS)[number];

/** The prose the model is given, overridable per field. */
export interface GuidanceFields {
	description?: string;
	promptSnippet?: string;
	promptGuidelines?: string[];
}

export interface BtwConfig {
	model?: string;
	thinkingLevel?: BtwThinkingLevel;
	guidance?: GuidanceFields;
}

export interface LoadedConfig {
	config: BtwConfig;
	warnings: string[];
}

const CONFIG_DIR_NAME = "btw";
const CONFIG_FILE_NAME = "btw.jsonc";
const WARN_PREFIX = "btw:";

/** Path of the config file inside an agent directory. */
export function configPathFor(agentDir: string): string {
	return path.join(agentDir, "extension-configs", CONFIG_DIR_NAME, CONFIG_FILE_NAME);
}

/** pi's own agent directory, with pi's environment override honoured first (`PI_CODING_AGENT_DIR`). */
export function agentDir(): string {
	const override = process.env["PI_CODING_AGENT_DIR"]?.trim();
	if (override) return override;
	try {
		return getAgentDir();
	} catch {
		return path.join(os.homedir(), ".pi", "agent");
	}
}

/**
 * `"provider/model-id"` (upstream's form) or `"provider:modelId"` (the older form `advisor` still reads).
 * Rejects anything with whitespace or control characters, and an empty half.
 */
export function parseModelReference(reference: string): { provider: string; modelId: string } | undefined {
	if (/[\s\p{Cc}]/u.test(reference)) return undefined;
	const slash = reference.indexOf("/");
	if (slash > 0 && slash < reference.length - 1) {
		return { provider: reference.slice(0, slash), modelId: reference.slice(slash + 1) };
	}
	const colon = reference.indexOf(":");
	if (colon > 0 && colon < reference.length - 1) {
		return { provider: reference.slice(0, colon), modelId: reference.slice(colon + 1) };
	}
	return undefined;
}

function isBtwThinkingLevel(value: unknown): value is BtwThinkingLevel {
	return typeof value === "string" && (BTW_THINKING_LEVELS as readonly string[]).includes(value);
}

/** Read the config, merging it over the defaults. Never throws. */
export function loadConfig(agentDirPath: string = agentDir()): LoadedConfig {
	const warnings: string[] = [];
	const config: BtwConfig = {};
	const file = configPathFor(agentDirPath);

	let raw: string;
	try {
		raw = fs.readFileSync(file, "utf8");
	} catch {
		return { config, warnings }; // a missing file is a first run, not a problem
	}

	let parsed: unknown;
	try {
		parsed = JSON.parse(stripJsonc(raw));
	} catch (error) {
		warnings.push(
			`${WARN_PREFIX} ignoring ${file} (invalid JSONC: ${error instanceof Error ? error.message : String(error)})`,
		);
		return { config, warnings };
	}
	if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
		warnings.push(`${WARN_PREFIX} ignoring ${file} (expected a JSON object)`);
		return { config, warnings };
	}

	const source = parsed as Record<string, unknown>;
	if ("model" in source) {
		const value = source["model"];
		if (typeof value === "string" && parseModelReference(value)) {
			config.model = value;
		} else {
			warnings.push(`${WARN_PREFIX} ignoring model (expected "provider/model-id")`);
		}
	}
	if ("thinkingLevel" in source) {
		const value = source["thinkingLevel"];
		if (isBtwThinkingLevel(value)) {
			config.thinkingLevel = value;
		} else {
			warnings.push(`${WARN_PREFIX} ignoring thinkingLevel (expected one of ${BTW_THINKING_LEVELS.join(" | ")})`);
		}
	}
	if ("guidance" in source) {
		if (typeof source["guidance"] !== "object" || source["guidance"] === null) {
			warnings.push(`${WARN_PREFIX} ignoring guidance (expected an object)`);
		} else {
			const guidance = validateGuidanceFields(source["guidance"]);
			if (Object.keys(guidance).length > 0) config.guidance = guidance;
		}
	}

	return { config, warnings };
}

/**
 * Keep the guidance fields that are the right shape and drop the rest, per field — a bad `description`
 * must not cost the guidelines their override. Same rule as `ask-user-question/config.ts`.
 */
export function validateGuidanceFields(guidance: unknown): GuidanceFields {
	if (typeof guidance !== "object" || guidance === null || Array.isArray(guidance)) return {};
	const source = guidance as Record<string, unknown>;
	const out: GuidanceFields = {};
	const description = source["description"];
	if (typeof description === "string" && description.trim().length > 0) out.description = description;
	const snippet = source["promptSnippet"];
	if (typeof snippet === "string" && snippet.trim().length > 0) out.promptSnippet = snippet;
	const guidelines = source["promptGuidelines"];
	if (Array.isArray(guidelines)) {
		const lines = guidelines.filter((line): line is string => typeof line === "string" && line.trim().length > 0);
		if (lines.length > 0) out.promptGuidelines = lines;
	}
	return out;
}

/** Strip `//` and `/* *\/` comments outside strings, and trailing commas before a closer. */
function stripJsonc(text: string): string {
	let out = "";
	let inString = false;
	let inLine = false;
	let inBlock = false;
	for (let i = 0; i < text.length; i++) {
		const ch = text[i];
		const next = text[i + 1];
		if (inLine) {
			if (ch === "\n") {
				inLine = false;
				out += ch;
			}
			continue;
		}
		if (inBlock) {
			if (ch === "*" && next === "/") {
				inBlock = false;
				i++;
			}
			continue;
		}
		if (inString) {
			out += ch;
			if (ch === "\\") {
				out += next ?? "";
				i++;
			} else if (ch === '"') {
				inString = false;
			}
			continue;
		}
		if (ch === '"') {
			inString = true;
			out += ch;
			continue;
		}
		if (ch === "/" && next === "/") {
			inLine = true;
			i++;
			continue;
		}
		if (ch === "/" && next === "*") {
			inBlock = true;
			i++;
			continue;
		}
		out += ch;
	}
	// Trailing commas: `,` followed only by whitespace and a closer.
	return out.replace(/,([ \t\r\n]*)([}\]])/g, "$1$2");
}
