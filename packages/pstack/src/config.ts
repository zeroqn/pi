/**
 * `pstack.jsonc` — the nine roles, their models and their levels.
 *
 * Read **once per session** (index.ts caches it at the first turn), written only by `/pstack`. The shape
 * is the map's decision (ticket *The model-role schema*):
 *
 *   budget   "large" | "medium" | "small" — applied when this file is **written**, not when it is read
 *   roles    one entry per pstack role, holding the effective models and the base levels they came from
 *   ghFlows  "auto" (default: probe `gh`) | "on" | "off" — whether the `gh` PR playbooks run or are skipped
 *
 * `models` is what runs: a spawn passes the string straight to `rlm.spawn(model=)`. `base` is the
 * picker's memory, so a second budget change recomputes from the choice instead of shifting the
 * effective level twice.
 */
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";

/** pstack's nine roles, in the order the section prints them. */
export const ROLE_NAMES = [
	"feature, refactoring",
	"bug-fix",
	"perf-issue",
	"hillclimb",
	"judgment and prose",
	"arena runners",
	"arena cross-judge pool",
	"swarm workers",
	"interrogate reviewers",
] as const;

export type RoleName = (typeof ROLE_NAMES)[number];

/**
 * pstack's five rungs, best first: the order `shift` walks, and the list the picker offers. pi's ladder
 * also carries `off` and `minimal`, which this schema refuses. `max` is its own rung and not a synonym
 * for `xhigh`: a model may map the two to different provider efforts (`deepseek/gpt-6.3-astra` maps
 * `xhigh` to `xhigh` and `max` to `max`), and `xhigh` may be hidden outright (kimi k3.1 pro maps it to
 * `null`, leaving `low`, `high` and `max`).
 */
export const RUNGS = ["max", "xhigh", "high", "medium", "low"] as const;

export type Rung = (typeof RUNGS)[number];

export type Budget = "large" | "medium" | "small";

export const BUDGETS: readonly Budget[] = ["large", "medium", "small"];

export type GhFlows = "auto" | "on" | "off";

export const GH_FLOWS: readonly GhFlows[] = ["auto", "on", "off"];

/** What a role holds: one string per seat. `inherit` means "omit model= and thinking=". */
export type RoleValue = string;

export type Role = { models: RoleValue[]; base?: RoleValue[] };

/** The rungs one model offers, as pi reports them. */
export type Offered = readonly Rung[];

/** `(provider, id) -> rungs`, supplied by the session's registry; `undefined` when it has no such model. */
export type Levels = (provider: string, id: string) => Offered | undefined;

export type PstackConfig = { budget?: Budget; roles?: Partial<Record<RoleName, Role>>; ghFlows?: GhFlows };

export type Loaded = { config: PstackConfig; warnings: string[]; path: string; present: boolean };

const CONFIG_DIR = "pstack";
const CONFIG_FILE = "pstack.jsonc";

export function configPathFor(agentDirPath: string): string {
	return join(agentDirPath, "extension-configs", CONFIG_DIR, CONFIG_FILE);
}

/** JSON with comments: line comments and trailing commas, the convention this repository reads. */
export function stripJsonc(text: string): string {
	let out = "";
	let inString = false;
	for (let index = 0; index < text.length; index += 1) {
		const char = text[index];
		if (inString) {
			out += char;
			if (char === "\\") {
				out += text[index + 1] ?? "";
				index += 1;
			} else if (char === '"') inString = false;
			continue;
		}
		if (char === '"') {
			inString = true;
			out += char;
			continue;
		}
		if (char === "/" && text[index + 1] === "/") {
			while (index < text.length && text[index] !== "\n") index += 1;
			out += "\n";
			continue;
		}
		if (char === "/" && text[index + 1] === "*") {
			index += 2;
			while (index < text.length && !(text[index] === "*" && text[index + 1] === "/")) index += 1;
			index += 1;
			continue;
		}
		out += char;
	}
	return out.replace(/,(\s*[}\]])/g, "$1");
}

export function isRoleName(value: unknown): value is RoleName {
	return typeof value === "string" && (ROLE_NAMES as readonly string[]).includes(value);
}

export function isRung(value: unknown): value is Rung {
	return typeof value === "string" && (RUNGS as readonly string[]).includes(value);
}

/**
 * The rung a base level lands on under a budget: 0, 1 or 2 steps down, never below `low`.
 *
 * `offered` is what the model actually offers, and it keeps the walk honest. pi clamps a level a model
 * hides to the nearest one it offers, and pi's own clamp searches **upward** first: kimi k3.1 pro hides
 * `xhigh` and offers `max`, so a `budget medium` write of `xhigh` would arrive as `max` — a budget that
 * raises effort. A hidden rung therefore lands on the offered rung nearest the target, never above the
 * base, and a gap that straddles the target keeps the higher rung: the budget asked for a step the model
 * cannot take, so `high` with a `medium` target stays `high` rather than skipping two rungs to `low`.
 */
export function shift(base: Rung, budget: Budget | undefined, offered?: Offered): Rung {
	const steps = budget === "medium" ? 1 : budget === "small" ? 2 : 0;
	const at = Math.min(RUNGS.length - 1, RUNGS.indexOf(base) + steps);
	/** The tuple index is typed as the element type; `at` is bounded by the line above. */
	const target = RUNGS[at] as Rung;
	if (!offered || offered.includes(target)) return target;
	// The offered rungs at or below the base: a budget may only move a seat down, and the base itself is a
	// candidate, so a model with no lower rung keeps its own level instead of landing on a hidden one.
	const floor = RUNGS.indexOf(base);
	const candidates: number[] = [];
	for (let index = floor; index < RUNGS.length; index += 1) {
		if (offered.includes(RUNGS[index] as Rung)) candidates.push(index);
	}
	if (candidates.length === 0) return target;
	let best = candidates[0] as number;
	for (const index of candidates) {
		const distance = Math.abs(index - at);
		const bestDistance = Math.abs(best - at);
		// Nearest the target, and the higher rung on a tie (a smaller index is the higher effort).
		if (distance < bestDistance || (distance === bestDistance && index < best)) best = index;
	}
	return RUNGS[best] as Rung;
}

/** A model string's parts: `provider/id[:level]`, or `inherit`. */
export type ModelRef =
	| { kind: "inherit" }
	| { kind: "model"; provider: string; id: string; level?: string };

export function parseModelRef(value: string): ModelRef | undefined {
	const trimmed = value.trim();
	if (trimmed.length === 0) return undefined;
	if (trimmed === "inherit") return { kind: "inherit" };
	const colon = trimmed.lastIndexOf(":");
	const head = colon > trimmed.indexOf("/") ? trimmed.slice(0, colon) : trimmed;
	const level = colon > trimmed.indexOf("/") ? trimmed.slice(colon + 1) : undefined;
	const slash = head.indexOf("/");
	if (slash <= 0 || slash === head.length - 1) return undefined;
	return { kind: "model", provider: head.slice(0, slash), id: head.slice(slash + 1), level };
}

function validateRole(name: RoleName, value: unknown, warnings: string[]): Role | undefined {
	if (typeof value !== "object" || value === null) {
		warnings.push(`pstack: ignoring role "${name}" (expected an object with models)`);
		return undefined;
	}
	const record = value as Record<string, unknown>;
	const models = record["models"];
	if (!Array.isArray(models) || models.length === 0) {
		warnings.push(`pstack: ignoring role "${name}" (models must be a non-empty array)`);
		return undefined;
	}
	const cleaned: RoleValue[] = [];
	for (const entry of models) {
		if (typeof entry !== "string" || parseModelRef(entry) === undefined) {
			warnings.push(`pstack: ignoring role "${name}" (bad model "${String(entry)}"; expected provider/id[:level] or inherit)`);
			return undefined;
		}
		cleaned.push(entry.trim());
	}
	const base = record["base"];
	if (base === undefined) return { models: cleaned };
	if (!Array.isArray(base) || base.length !== cleaned.length) {
		warnings.push(`pstack: ignoring base for role "${name}" (expected ${cleaned.length} entries)`);
		return { models: cleaned };
	}
	const cleanedBase: RoleValue[] = [];
	for (const entry of base) {
		if (entry === "inherit" || isRung(entry)) cleanedBase.push(entry as RoleValue);
		else {
			warnings.push(`pstack: ignoring base for role "${name}" (bad level "${String(entry)}")`);
			return { models: cleaned };
		}
	}
	return { models: cleaned, base: cleanedBase };
}

/** Read the file. Never throws: a missing file is unconfigured, a broken one is a warning. */
export function loadConfig(agentDirPath: string): Loaded {
	const file = configPathFor(agentDirPath);
	const warnings: string[] = [];
	let raw: string;
	try {
		raw = readFileSync(file, "utf8");
	} catch {
		return { config: {}, warnings, path: file, present: false };
	}
	let parsed: unknown;
	try {
		parsed = JSON.parse(stripJsonc(raw));
	} catch (error) {
		warnings.push(`pstack: ignoring ${file} (invalid JSONC: ${error instanceof Error ? error.message : String(error)})`);
		return { config: {}, warnings, path: file, present: true };
	}
	if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
		warnings.push(`pstack: ignoring ${file} (expected a JSON object)`);
		return { config: {}, warnings, path: file, present: true };
	}
	const source = parsed as Record<string, unknown>;
	const config: PstackConfig = {};
	const budget = source["budget"];
	if (budget !== undefined) {
		if (BUDGETS.includes(budget as Budget)) config.budget = budget as Budget;
		else warnings.push(`pstack: ignoring budget "${String(budget)}" (valid: ${BUDGETS.join(", ")})`);
	}
	const ghFlows = source["ghFlows"];
	if (ghFlows !== undefined) {
		if (GH_FLOWS.includes(ghFlows as GhFlows)) config.ghFlows = ghFlows as GhFlows;
		else warnings.push(`pstack: ignoring ghFlows "${String(ghFlows)}" (valid: ${GH_FLOWS.join(", ")})`);
	}
	const roles = source["roles"];
	if (roles !== undefined) {
		if (typeof roles !== "object" || roles === null || Array.isArray(roles)) {
			warnings.push("pstack: ignoring roles (expected an object)");
		} else {
			const kept: Partial<Record<RoleName, Role>> = {};
			for (const [name, value] of Object.entries(roles as Record<string, unknown>)) {
				if (!isRoleName(name)) {
					warnings.push(`pstack: ignoring unknown role "${name}"`);
					continue;
				}
				const role = validateRole(name, value, warnings);
				if (role) kept[name] = role;
			}
			config.roles = kept;
		}
	}
	return { config, warnings, path: file, present: true };
}

/** Write the file, creating its directory. Only `/pstack` calls this. */
export function saveConfig(agentDirPath: string, config: PstackConfig): string {
	const file = configPathFor(agentDirPath);
	mkdirSync(dirname(file), { recursive: true });
	writeFileSync(file, `${JSON.stringify(config, null, "\t")}\n`, { encoding: "utf8", mode: 0o600 });
	return file;
}

/** The roles whose stored level disagrees with `shift(base, budget)`: the stale-budget state. */
export function staleRoles(config: PstackConfig): RoleName[] {
	const out: RoleName[] = [];
	const roles = config.roles ?? {};
	for (const name of ROLE_NAMES) {
		const role = roles[name];
		if (!role?.base) continue;
		for (let index = 0; index < role.models.length; index += 1) {
			const ref = parseModelRef(role.models[index] ?? "");
			const base = role.base[index];
			if (!ref || ref.kind !== "model" || base === undefined || base === "inherit") continue;
			if (ref.level !== shift(base as Rung, config.budget)) {
				out.push(name);
				break;
			}
		}
	}
	return out;
}
