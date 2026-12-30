/**
 * pstack on pi — the entry.
 *
 * One package holds four things the map decided: the upstream tree verbatim (`skills/`), the hidden
 * skills that make it usable here (`ours/`), this entry, and the sync that keeps the first byte-identical.
 *
 * What the entry does, and nothing else:
 *
 *  - adjusts skill visibility for this workflow without editing a file (ticket *Block cost and
 *    explicit-only skills*);
 *  - writes the `pstack` section each turn — the adapter pointer, the mode reminder, the nine roles —
 *    by mutating `systemPromptOptions.sections`, so no forced prompt drops anyone else's section;
 *  - carries `/pstack` (picker, mode, loop, budget) and the `--no-pstack` launch flag;
 *  - arms the counted continuation at `agent_before_settle`;
 *  - gives a spawned child the same handlers through a host-bridge `childFactories` contribution, and
 *    no prompt text of its own (the handler writes it in the child too, so returning it would double).
 *
 * It adds **no kernel name**: no host function, no prelude line, no pi tool.
 */
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
import {
	API_VERSION as HOST_API_VERSION,
	type ChildRequest,
	detectsChild,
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
import { RUNGS, type Budget, type Levels, type PstackConfig, type Rung, loadConfig, saveConfig } from "./src/config.ts";
import { type ModelLike, offeredRungs } from "./src/levels.ts";
import { readAlias, registerAliases } from "./src/aliases.ts";
import { makeGhDetector } from "./src/gh.ts";
import { DEFAULT_MAX, continuation } from "./src/loop.ts";
import { ADAPTER_SKILL, HANDOFF, SECTION, sectionText } from "./src/section.ts";
import {
	type SessionState,
	type Mode,
	MODE_ENTRY,
	modeData,
	modeFor,
	entriesToPersist,
	forget,
	restoreFrom,
	sessionKey,
	stateFor,
} from "./src/state.ts";
import { applyVisibility } from "./src/visibility.ts";

const OWNER = "pstack";
const LOOP_MESSAGE = "pstack-loop";
const ghDetector = makeGhDetector();

function isMapImplementRequest(request: string): boolean {
	const match = /^implement[ \t]+(?:"([^"]+)"|'([^']+)'|([^\s"']\S*))$/.exec(request);
	if (!match) return false;
	const path = match[1] ?? match[2] ?? match[3];
	return /(?:^|[\\/])map\.md$/.test(path);
}

/** pi's agent directory, honouring the variable pi itself honours. */
function agentDir(): string {
	const override = process.env["PI_CODING_AGENT_DIR"]?.trim();
	if (override) return override;
	return join(process.env["HOME"] ?? process.env["USERPROFILE"] ?? ".", ".pi", "agent");
}

/** Whether a model reference resolves in this session's registry. */
function resolves(ctx: ExtensionContext, provider: string, id: string): boolean {
	try {
		return ctx.modelRegistry?.find?.(provider, id) !== undefined;
	} catch {
		return false;
	}
}

/**
 * The rungs each model offers, from this session's registry. `undefined` when the registry has no such
 * model, which is the section's own `unavailable` case, not a level complaint.
 */
function levelsOf(ctx: ExtensionContext): Levels {
	return (provider, id) => {
		let model: ModelLike | undefined;
		try {
			model = ctx.modelRegistry?.find?.(provider, id);
		} catch {
			return undefined;
		}
		return offeredRungs(model);
	};
}

/** The registry's models as `provider/id`, for the picker. */
function availableModels(ctx: ExtensionContext): string[] {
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
async function writeSection(
	event: { systemPromptOptions?: { sections?: unknown; skills?: unknown } },
	ctx: ExtensionContext,
	state: SessionState,
): Promise<void> {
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
		child: state.child,
		mode: state.mode,
		resolves: (ref) => resolves(ctx, ref.provider, ref.id),
		offers: levelsOf(ctx),
		warnings: state.warnings ?? [],
		ghAvailable: (config.ghFlows ?? "auto") === "auto" ? await ghDetector() : false,
	});
	const sections = event.systemPromptOptions?.sections;
	if (sections && typeof sections === "object") {
		(sections as Record<string, string>)[SECTION] = text;
	}
}

/**
 * The footer rows, the same fact `/readonly` puts in the footer in the same shape: a marker and a colour
 * when the mode is on. `· poteto mode off` appears in the muted colour only after `/pstack` turned it off,
 * so the toggle reports what it did and a session nobody armed stays clean.
 *
 * The armed loop gets a key of its own, because the two facts are independent: the count moves while the
 * mode does not. One row for both lost the mode whenever the count took it over, and a client that labels
 * its own footer badge from the mode's row then had nothing to read. pi draws both rows on its one line.
 */
const STATUS_KEY = "pstack";
const LOOP_STATUS_KEY = "pstack-loop";

export const STATUS_ON = "🚀 poteto mode";
/** What the row says after `/pstack` switched the mode off; nothing is written when nobody switched it. */
export const MODE_OFF = "· poteto mode off";

/** The workflow the mode turned on, or the note that a switch turned it off. */
function modeLine(state: SessionState, had: boolean): string | undefined {
	if (state.mode === "wayfinder") return "🔭 wayfinder mode";
	if (state.mode === "poteto") return STATUS_ON;
	return had ? MODE_OFF : undefined;
}

/** The counted continuation, while one is armed. Wayfinder pauses it, so that mode shows no count. */
function loopLine(state: SessionState): string | undefined {
	if (state.mode === "wayfinder") return undefined;
	return state.loop ? `pstack: loop ${state.loop.left}/${state.loop.max}` : undefined;
}

/** The accent colour when the mode is on, the muted one when it is off. */
function painted(ctx: ExtensionContext, state: SessionState, text: string | undefined): string | undefined {
	if (text === undefined) return undefined;
	const colour = ctx.ui?.theme?.fg;
	try {
		return colour === undefined ? text : colour(state.mode !== "off" ? "accent" : "muted", text);
	} catch {
		return text;
	}
}

/** Both rows. `had` is the `off` note's gate: it reports a switch, never a session's start. */
function publish(ctx: ExtensionContext, state: SessionState, had: boolean): void {
	ctx.ui?.setStatus?.(STATUS_KEY, painted(ctx, state, modeLine(state, had)));
	ctx.ui?.setStatus?.(LOOP_STATUS_KEY, painted(ctx, state, loopLine(state)));
}

export default async function pstack(pi: ExtensionAPI): Promise<void> {
	const moduleDir = resolve(new URL(".", import.meta.url).pathname);
	const packageDir = existsSync(join(moduleDir, "skills")) ? moduleDir : resolve(moduleDir, "..");

	registerContributor({
		key: "pi-pstack",
		owner: OWNER,
		apiVersion: HOST_API_VERSION,
		// The prompt text is written by the handler this registration installs in the child too, so the
		// composition root must not write it as well.
		session: () => ({}),
		childFactories: ({ parentSessionFile, parentSessionKey }: ChildRequest) => {
			const key = parentSessionFile ? resolve(parentSessionFile) : parentSessionKey;
			const inherited = key ? modeFor(key) : undefined;
			return [(childPi: unknown) => install(childPi as ExtensionAPI, join(packageDir, "skills"), inherited)];
		},
	});

	pi.registerFlag?.("no-pstack", {
		description: "Start with pstack's poteto mode off",
		type: "boolean",
		default: false,
	} as never);

	install(pi, join(packageDir, "skills"));

	function switchMode(target: ExtensionAPI, ctx: ExtensionContext, state: SessionState, mode: Mode) {
		if (state.mode === mode) return;
		state.mode = mode;
		target.appendEntry?.(MODE_ENTRY, modeData(mode));
		publish(ctx, state, true);
	}

	async function handleCommand(target: ExtensionAPI, args: string, ctx: ExtensionContext): Promise<void> {
		const key = sessionKey(ctx);
		const state = stateFor(key);
		const notify = (text: string, level: "info" | "warning" = "info"): void => {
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
		if (verb.kind === "wayfinder") {
			switchMode(target, ctx, state, "wayfinder");
			notify("Wayfinder mode on. Use /pstack on to return to poteto mode.");
			return;
		}
		if (verb.kind === "toggle" || verb.kind === "mode") {
			const on = verb.kind === "toggle" ? state.mode === "off" : verb.on;
			switchMode(target, ctx, state, on ? "poteto" : "off");
			notify(on ? "pstack mode on: poteto style applies to every turn." : "pstack mode off.");
			return;
		}
		if (verb.kind === "loop") {
			if (verb.problem) notify(`pstack: ${verb.problem}`, "warning");
			if (!verb.on) {
				state.loop = undefined;
				target.appendEntry?.("pstack-loop", { max: 0, left: 0, goal: "" });
				publish(ctx, state, true);
				notify("pstack loop off.");
				return;
			}
			if (state.mode === "wayfinder") {
				notify("Wayfinder mode pauses the loop. Use /pstack on before arming it.", "warning");
				return;
			}
			const max = verb.max ?? DEFAULT_MAX;
			state.loop = { max, left: max, goal: state.goal ?? "" };
			target.appendEntry?.("pstack-loop", { ...state.loop });
			publish(ctx, state, true);
			notify(`pstack loop on: at most ${max} continuation(s) when a turn ends with work left.`);
			return;
		}
		if (verb.kind === "budget") {
			const loaded = loadConfig(agentDir());
			const next = deriveRoles(loaded.config, verb.budget, levelsOf(ctx));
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
			const outcome = setRoleFromString(loaded.config, verb.role, verb.model, budget, levelsOf(ctx));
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
		const slash = model.indexOf("/");
		const offers = levelsOf(ctx);
		const rungs: readonly Rung[] = offers(model.slice(0, slash), model.slice(slash + 1)) ?? RUNGS;
		if (rungs.length === 0) {
			notify(`pstack: ${model} offers none of pstack's levels.`, "warning");
			return;
		}
		const level = await ctx.ui?.select?.(`pstack: level for ${role} (base; the budget may lower it)`, [...rungs]);
		if (level === undefined || !isLevel(level)) {
			notify("pstack: nothing changed.");
			return;
		}
		config = setRole(
			config,
			role as never,
			{ provider: model.slice(0, slash), id: model.slice(slash + 1) },
			level,
			budget,
			offers,
		);
		const file = saveConfig(agentDir(), config);
		notify(`pstack: ${role} -> ${model}:${level} (base). Written to ${file}; it reaches the next session.`);
	}

	function install(target: ExtensionAPI, skillsDir: string, inherited?: Mode): void {
		function restore(event: { type: string }, ctx: ExtensionContext) {
			const key = sessionKey(ctx);
			const manager = ctx.sessionManager;
			const entries = manager.getBranch?.() ?? manager.getEntries();
			const state = restoreFrom(key, entries, inherited);
			state.child = target !== pi || detectsChild(ctx);
			if (target.getFlag?.("no-pstack") === true) state.mode = "off";
			if (inherited && !entries.some((e) => e?.type === "custom" && e.customType === MODE_ENTRY)) {
				target.appendEntry?.(MODE_ENTRY, modeData(state.mode));
			}
			registerAliases(key, skillsDir, () => state.mode);
			const said = modeLine(state, false) ?? loopLine(state);
			if (said !== undefined || event.type === "session_tree") {
				publish(ctx, state, false);
			}
		}
		target.on("session_start", restore);
		target.on("session_tree", restore);

		target.on("input", (event, ctx) => {
			const state = stateFor(sessionKey(ctx));
			if (event.source === "extension") return;
			const [command] = event.text.split(/\s+/, 1);
			if (state.mode === "off" && command !== "/skill:pstack-prototype") return;
			if (command === "/skill:wayfinder") {
				switchMode(target, ctx, state, "wayfinder");
				if (!state.child) {
					const request = event.text.slice(command.length).trim();
					return { action: "transform", text: `${command} ${request}\n\n${HANDOFF}` };
				}
			}
			if (command === "/skill:poteto-mode") {
				switchMode(target, ctx, state, "poteto");
				const request = event.text.slice(command.length).trim();
				if (!state.child && !/[\r\n]/.test(event.text) && isMapImplementRequest(request)) {
					return { action: "transform", text: `/skill:wayfinder-implement ${request}` };
				}
			}
			// Provider aliases do not participate in Pi's file-based slash expansion.
			if (command === "/skill:pstack-prototype" || (state.mode === "wayfinder" && command === "/skill:prototype")) {
				const playbook = readAlias(skillsDir, "pstack-prototype");
				if (!playbook) {
					ctx.ui.notify("pstack's Prototype playbook is missing.", "error");
					return { action: "handled" };
				}
				return { action: "transform", text: `${playbook.content}\n${event.text.slice(command.length).trim()}` };
			}
		});

		target.on("before_agent_start", async (event, ctx) => {
			const key = sessionKey(ctx);
			const state = stateFor(key);
			const prompt = "prompt" in event ? event.prompt : undefined;
			if (prompt?.trim() && state.mode !== "wayfinder") state.goal = prompt.trim().slice(0, 400);
			const wayfinder = event.systemPromptOptions?.skills?.find((s) => s.name === "wayfinder");
			registerAliases(key, skillsDir, () => state.mode, wayfinder && {
				child: state.child,
				location: wayfinder.filePath,
				enter: () => switchMode(target, ctx, state, "wayfinder"),
			});
			await writeSection(event, ctx, state);
		});

		target.on("agent_before_settle", (event: any, ctx: ExtensionContext) => {
			// The boundary event carries a context *preview* (entries and messages), not the extension
			// context: the session key and `ctx.ui` are the second handler argument.
			const key = sessionKey(ctx);
			const state = stateFor(key);
			if (state.mode === "wayfinder" || !state.loop) return undefined;
			const next = continuation(state.loop);
			if (!next) {
				state.loop = undefined;
				target.appendEntry?.("pstack-loop", { max: 0, left: 0, goal: "" });
				publish(ctx, state, false);
				return undefined;
			}
			state.loop = { ...state.loop, left: next.left };
			target.appendEntry?.("pstack-loop", { ...state.loop });
			publish(ctx, state, false);
			const entries = Array.isArray(event?.entries) ? [...event.entries] : [];
			entries.push({ type: "custom_message", customType: LOOP_MESSAGE, content: next.content, display: false });
			return { entries, continue: true };
		});

		target.on("session_shutdown", (event: unknown, ctx: ExtensionContext) => {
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
					ctx.ui?.setStatus?.(LOOP_STATUS_KEY, undefined);
				} catch {
					/* a session on its way out does not need our hygiene */
				}
			}
			return undefined;
		});

		target.registerCommand?.("pstack", {
			description: "pstack: select poteto or Wayfinder mode, set roles, or arm the loop",
			handler: (args, ctx) => handleCommand(target, args, ctx),
		});
	}
}

export { ADAPTER_SKILL, SECTION };
export { entriesToPersist, hostSessionKey };
