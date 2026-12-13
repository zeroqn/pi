/**
 * pstack on pi — the entry.
 *
 * One package holds four things the map decided: the upstream tree verbatim (`skills/`), the three hidden
 * skills that make it usable here (`ours/`), this entry, and the sync that keeps the first byte-identical.
 *
 * What the entry does, and nothing else:
 *
 *  - flips the block's visibility for two named skills, never editing a file (ticket *Block cost and
 *    explicit-only skills*);
 *  - writes the `pstack` section each turn — the adapter pointer, the mode reminder, the nine roles —
 *    by mutating `systemPromptOptions.sections`, so no forced prompt drops anyone else's section;
 *  - carries `/pstack` (picker, mode, loop, budget) and the `--no-pstack` launch flag;
 *  - arms the counted continuation at `agent_before_settle`;
 *  - gives a spawned child the same two handlers through a host-bridge `childFactories` contribution, and
 *    no prompt text of its own (the handler writes it in the child too, so returning it would double).
 *
 * It adds **no kernel name**: no host function, no prelude line, no pi tool.
 */
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
import {
	API_VERSION as HOST_API_VERSION,
	registerContributor,
	sessionKey as hostSessionKey,
} from "../../builtins/host-bridge/src/convention.ts";
import {
	deriveRoles,
	helpText,
	isLevel,
	parseCommand,
	setRole,
	setRoleFromString,
} from "./src/command.ts";
import { type Budget, type PstackConfig, loadConfig, saveConfig } from "./src/config.ts";
import { registerAliases } from "./src/aliases.ts";
import { DEFAULT_MAX, continuation } from "./src/loop.ts";
import { ADAPTER_SKILL, SECTION, sectionText } from "./src/section.ts";
import {
	type SessionState,
	entriesToPersist,
	forget,
	restoreFrom,
	sessionKey,
	stateFor,
} from "./src/state.ts";
import { applyVisibility } from "./src/visibility.ts";

const OWNER = "pstack";
const LOOP_MESSAGE = "pstack-loop";

type Surface = ExtensionAPI & {
	getFlag?: (name: string) => unknown;
	appendEntry?: (customType: string, data?: unknown) => void;
};

type SessionsContext = {
	sessionManager?: { getEntries?: () => unknown[] };
	modelRegistry?: { find?: (provider: string, id: string) => unknown; getAvailable?: () => unknown[] };
	ui?: {
		notify?: (text: string, level?: string) => void;
		select?: (title: string, options: string[]) => Promise<string | undefined>;
		setStatus?: (key: string, text: string | undefined) => void;
		theme?: { fg?: (name: string, text: string) => string };
	};
};

/** pi's agent directory, honouring the variable pi itself honours. */
function agentDir(): string {
	const override = process.env["PI_CODING_AGENT_DIR"]?.trim();
	if (override) return override;
	return join(process.env["HOME"] ?? process.env["USERPROFILE"] ?? ".", ".pi", "agent");
}

/** Whether a model reference resolves in this session's registry. */
function resolves(ctx: SessionsContext, provider: string, id: string): boolean {
	try {
		return ctx.modelRegistry?.find?.(provider, id) !== undefined;
	} catch {
		return false;
	}
}

/** The registry's models as `provider/id`, for the picker. */
function availableModels(ctx: SessionsContext): string[] {
	let listed: unknown[] = [];
	try {
		listed = (ctx.modelRegistry?.getAvailable?.() as unknown[]) ?? [];
	} catch {
		listed = [];
	}
	const out: string[] = [];
	for (const entry of listed) {
		if (typeof entry !== "object" || entry === null) continue;
		const model = entry as { provider?: unknown; id?: unknown };
		if (typeof model.provider === "string" && typeof model.id === "string") out.push(`${model.provider}/${model.id}`);
	}
	return out.sort();
}

/**
 * The section, written into pi's structured sections. `undefined` is returned on purpose: a returned
 * `systemPrompt` replaces the whole prompt and drops every section another extension wrote.
 */
function writeSection(
	pi: Surface,
	event: { systemPromptOptions?: { sections?: unknown; skills?: unknown } },
	ctx: SessionsContext,
	state: SessionState,
): void {
	applyVisibility(
		Array.isArray(event.systemPromptOptions?.skills) ? (event.systemPromptOptions?.skills as unknown[]) : [],
		state.mode,
	);
	let loaded = state.loaded ? undefined : loadConfig(agentDir());
	if (!state.loaded) {
		state.loaded = true;
		state.config = loaded?.config ?? {};
		state.warnings = loaded?.warnings ?? [];
	}
	const config: PstackConfig = state.config ?? {};
	const text = sectionText({
		config,
		mode: state.mode,
		resolves: (ref) => resolves(ctx, ref.provider, ref.id),
		warnings: state.warnings ?? [],
	});
	const sections = event.systemPromptOptions?.sections;
	if (sections && typeof sections === "object") {
		(sections as Record<string, string>)[SECTION] = text;
	} else {
		// A host without structured sections: the flag `append` keeps this from being a replacement.
		return;
	}
}

/**
 * The footer row, the same fact `/readonly` puts in the footer in the same shape: a marker and a colour
 * when the mode is on. `· poteto mode off` appears in the muted colour only after `/pstack` turned it off,
 * so the toggle reports what it did and a session nobody armed stays clean. A loop that is armed keeps its
 * own row, because the count moves and the mode does not.
 */
const STATUS_KEY = "pstack";

export const STATUS_ON = "🚀 poteto mode";
/** What the row says after `/pstack` switched the mode off; nothing is written when nobody switched it. */
export const MODE_OFF = "· poteto mode off";

function modeLine(state: SessionState, had: boolean): string | undefined {
	if (state.mode) return STATUS_ON;
	if (state.loop) return `pstack: loop ${state.loop.left}/${state.loop.max}`;
	return had ? MODE_OFF : undefined;
}

/** The accent colour when the mode is on, the muted one when it is off or a loop count is what is left. */
function statusLine(ctx: SessionsContext, state: SessionState, had: boolean): string | undefined {
	const text = modeLine(state, had);
	if (text === undefined) return undefined;
	const colour = ctx.ui?.theme?.fg;
	try {
		return colour === undefined ? text : colour(state.mode ? "accent" : "muted", text);
	} catch {
		return text;
	}
}

export default async function pstack(pi: ExtensionAPI): Promise<void> {
	const surface = pi as Surface;
	const moduleDir = resolve(new URL(".", import.meta.url).pathname);
	const packageDir = existsSync(join(moduleDir, "skills")) ? moduleDir : resolve(moduleDir, "..");

	registerContributor({
		key: "pi-pstack",
		owner: OWNER,
		apiVersion: HOST_API_VERSION,
		// The prompt text is written by the handler this registration installs in the child too, so the
		// composition root must not write it as well.
		session: () => ({}),
		childFactories: () => [(childPi: unknown) => install(childPi as Surface, join(packageDir, "skills"))],
	});

	surface.registerFlag?.("no-pstack", {
		description: "Start with pstack's poteto mode off",
		type: "boolean",
		default: false,
	} as never);

	install(surface, join(packageDir, "skills"));

	async function handleCommand(args: string, rawCtx: unknown): Promise<void> {
		const ctx = rawCtx as SessionsContext;
		const key = sessionKey({ sessionManager: (rawCtx as SessionsContext).sessionManager } as never);
		const state = stateFor(key);
		const notify = (text: string, level = "info"): void => {
			try {
				ctx.ui?.notify?.(text, level);
			} catch {
				/* a notice must never fail a command */
			}
		};
		const verb = parseCommand(args);
		if (verb.kind === "help" || verb.kind === "unknown") {
			if (verb.kind === "unknown") notify(`pstack: unknown "${verb.text}"\n${helpText()}`, "warning");
			else notify(helpText());
			return;
		}
		if (verb.kind === "show") {
			const loaded = loadConfig(agentDir());
			notify(`pstack: ${loaded.path}\n${JSON.stringify(loaded.config, null, 2)}`);
			return;
		}
		if (verb.kind === "toggle" || verb.kind === "mode") {
			const on = verb.kind === "toggle" ? !state.mode : verb.on;
			state.mode = on;
			surface.appendEntry?.("pstack-mode", { on });
			ctx.ui?.setStatus?.(STATUS_KEY, statusLine(ctx, state, true));
			notify(on ? "pstack mode on: poteto style applies to every turn." : "pstack mode off.");
			return;
		}
		if (verb.kind === "loop") {
			if (verb.problem) notify(`pstack: ${verb.problem}`, "warning");
			if (!verb.on) {
				state.loop = undefined;
				surface.appendEntry?.("pstack-loop", { max: 0, left: 0, goal: "" });
				ctx.ui?.setStatus?.(STATUS_KEY, statusLine(ctx, state, true));
				notify("pstack loop off.");
				return;
			}
			const max = verb.max ?? DEFAULT_MAX;
			state.loop = { max, left: max, goal: state.goal ?? "" };
			surface.appendEntry?.("pstack-loop", { ...state.loop });
			ctx.ui?.setStatus?.(STATUS_KEY, statusLine(ctx, state, true));
			notify(`pstack loop on: at most ${max} continuation(s) when a turn ends with work left.`);
			return;
		}
		if (verb.kind === "budget") {
			const loaded = loadConfig(agentDir());
			const next = deriveRoles(loaded.config, verb.budget);
			saveConfig(agentDir(), next);
			notify(`pstack: budget ${verb.budget}; every role re-derived. It reaches the next session.`);
			return;
		}
		if (verb.kind === "roles-show") {
			const loaded = loadConfig(agentDir());
			const role = loaded.config.roles?.[verb.role];
			notify(role ? `${verb.role}=${role.models.join(", ")}` : `${verb.role}: unset (inherits the session model)`);
			return;
		}
		if (verb.kind === "roles-set") {
			const loaded = loadConfig(agentDir());
			const budget = loaded.config.budget ?? "large";
			const outcome = setRoleFromString(loaded.config, verb.role, verb.model, budget);
			if (!outcome.ok) {
				notify(`pstack: ${outcome.problem}`, "warning");
				return;
			}
			const file = saveConfig(agentDir(), outcome.next);
			const known = availableModels(ctx).includes(outcome.effective.split(":")[0] ?? "");
			notify(
				`pstack: ${verb.role} -> ${outcome.effective} (budget ${budget}). Written to ${file}; it reaches the next session.` +
					(known ? "" : " This session's registry does not know that model, and the section will say so."),
			);
			return;
		}
		// The picker: `/pstack roles` with no argument.
		const available = availableModels(ctx);
		if (available.length === 0) {
			notify("pstack: this session has no models to pick from.", "warning");
			return;
		}
		const loaded = loadConfig(agentDir());
		let config = loaded.config;
		const budget: Budget = config.budget ?? "large";
		const role = await ctx.ui?.select?.("pstack: choose a role", [
			"done",
			"feature, refactoring",
			"bug-fix",
			"perf-issue",
			"hillclimb",
			"judgment and prose",
			"arena runners",
			"arena cross-judge pool",
			"swarm workers",
			"interrogate reviewers",
		]);
		if (role === undefined || role === "done") {
			notify("pstack: nothing changed.");
			return;
		}
		const model = await ctx.ui?.select?.(`pstack: model for ${role}`, available);
		if (model === undefined) {
			notify("pstack: nothing changed.");
			return;
		}
		const level = await ctx.ui?.select?.(`pstack: level for ${role} (base; the budget may lower it)`, [
			"xhigh",
			"high",
			"medium",
			"low",
		]);
		if (level === undefined || !isLevel(level)) {
			notify("pstack: nothing changed.");
			return;
		}
		const slash = model.indexOf("/");
		config = setRole(config, role as never, { provider: model.slice(0, slash), id: model.slice(slash + 1) }, level, budget);
		const file = saveConfig(agentDir(), config);
		notify(`pstack: ${role} -> ${model}:${level} (base). Written to ${file}; it reaches the next session.`);
	}

	/** The two handlers, installed on this session and on any child a contributor composes. */
	function install(target: Surface, skillsDir: string): void {
		target.on("session_start", (_event: unknown, rawCtx: ExtensionContext) => {
			const ctx = rawCtx as unknown as SessionsContext;
			const key = sessionKey(ctx);
			const state = stateFor(key);
			const entries = (ctx.sessionManager?.getEntries?.() ?? []) as Array<{ type?: unknown; customType?: unknown; data?: unknown }>;
			restoreFrom(key, entries);
			registerAliases(key, skillsDir, () => stateFor(key).mode === true);
			const flag = target.getFlag?.("no-pstack");
			if (flag === true) state.mode = false;
			// The mode is on unless a `/pstack off` entry or a `--no-pstack` launch said otherwise, so the row
			// follows the mode: a session in it gets one, a session out of it leaves none, because an off row
			// at session start is chrome.
			const row = statusLine(ctx, state, false);
			if (row !== undefined) ctx.ui?.setStatus?.(STATUS_KEY, row);
			return undefined;
		});

		target.on("before_agent_start", (event: unknown, rawCtx: ExtensionContext) => {
			const ctx = rawCtx as unknown as SessionsContext;
			const key = sessionKey(ctx);
			const state = stateFor(key);
			const prompt = (event as { prompt?: unknown }).prompt;
			if (typeof prompt === "string" && prompt.trim().length > 0) state.goal = prompt.trim().slice(0, 400);
			// Re-registered each turn on purpose: the provider slot is keyed by session and replaced, and
			// a `/reload` or a resumed session must find the names again. The mode is read at `list()`
			// time, so this registration is the same object whichever handler runs first.
			registerAliases(key, skillsDir, () => stateFor(key).mode === true);
			writeSection(target, event as never, ctx, state);
			return undefined;
		});

		target.on("agent_before_settle", (event: any, rawCtx: ExtensionContext) => {
			// The boundary event carries a context *preview* (entries and messages), not the extension
			// context: the session key and `ctx.ui` are the second handler argument.
			const ctx = rawCtx as unknown as SessionsContext;
			const key = sessionKey(ctx as never);
			const state = stateFor(key);
			if (!state.loop) return undefined;
			const next = continuation(state.loop);
			if (!next) {
				state.loop = undefined;
				target.appendEntry?.("pstack-loop", { max: 0, left: 0, goal: "" });
				ctx.ui?.setStatus?.(STATUS_KEY, statusLine(ctx, state, false));
				return undefined;
			}
			state.loop = { ...state.loop, left: next.left };
			target.appendEntry?.("pstack-loop", { ...state.loop });
			ctx.ui?.setStatus?.(STATUS_KEY, statusLine(ctx, state, false));
			const entries = Array.isArray(event?.entries) ? [...event.entries] : [];
			entries.push({ type: "custom_message", customType: LOOP_MESSAGE, content: next.content, display: false });
			return { entries, continue: true };
		});

		target.on("session_shutdown", (event: unknown, rawCtx: ExtensionContext) => {
			const ctx = rawCtx as unknown as SessionsContext;
			const key = sessionKey(ctx);
			try {
				forget(key);
			} catch {
				/* a session on its way out does not need our hygiene */
			}
			// A host that rebinds the session for a new one clears its own footer, and one that only reloads
			// extensions clears it too — but the context here is the outgoing session, which is a `session` and
			// a `resume` as well. So a switch or a quit says nothing, while a reload keeps this row; it goes
			// when pi clears the rest of the footer and the next `session_start` writes the new session's row.
			const reason = (event as { reason?: unknown } | undefined)?.reason;
			if (reason === "new" || reason === "resume" || reason === "quit") {
				try {
					ctx.ui?.setStatus?.(STATUS_KEY, undefined);
				} catch {
					/* a session on its way out does not need our hygiene */
				}
			}
			return undefined;
		});

		target.registerCommand?.("pstack", {
			description: "pstack: pick role models, toggle the mode, arm the loop",
			handler: async (args: string, ctx: unknown) => handleCommand(args, ctx),
		} as never);
	}
}

export { ADAPTER_SKILL, SECTION };
export { entriesToPersist, hostSessionKey };
