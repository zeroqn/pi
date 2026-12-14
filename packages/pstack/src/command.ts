/**
 * `/pstack` — one command, three verbs plus two operations the schema needs.
 *
 *   /pstack                      toggle pstack
 *   /pstack on | wayfinder | off select a session workflow or disable it
 *   /pstack loop on [max] | off  the counted continuation (ticket *The tool substitution table*)
 *   /pstack budget large|medium|small
 *                                re-derive every role's level from its base, at write time
 *   /pstack show                 print the config path and the roles as they stand
 *
 * Parsing is pure and lives here so the tests can pin every form; the handlers live in `index.ts`.
 */
import {
	BUDGETS,
	ROLE_NAMES,
	RUNGS,
	type Budget,
	type Levels,
	type PstackConfig,
	type RoleName,
	type Rung,
	type Role,
	isRoleName,
	parseModelRef,
	shift,
} from "./config.ts";
import { parseMax } from "./loop.ts";

export type Verb =
	| { kind: "toggle" }
	| { kind: "picker" }
	/** `/pstack roles <role> <model>:<level>` — the same job as the picker, with no dialog. */
	| { kind: "roles-set"; role: RoleName; model: string }
	/** `/pstack roles <role>` — say what that role holds now. */
	| { kind: "roles-show"; role: RoleName }
	| { kind: "mode"; on: boolean }
	| { kind: "wayfinder" }
	| { kind: "loop"; on: boolean; max?: number; problem?: string }
	| { kind: "budget"; budget: Budget }
	| { kind: "show" }
	| { kind: "help" }
	| { kind: "unknown"; text: string };

export function parseCommand(args: string): Verb {
	const words = args.trim().split(/\s+/).filter((word) => word.length > 0);
	const [first, ...rest] = words;
	// Bare `/pstack` toggles the mode, the way `/readonly` does: a command with no argument is the one
	// people type most, so it carries the cheapest action.
	if (first === undefined) return { kind: "toggle" };
	if (first === "roles" || first === "picker") {
		// No argument: the picker, a dialog. `roles <role>` says what that role holds; `roles <role>
		// <provider/id:level>` writes it without a dialog, which is the only form a script or a headless
		// client can use. The model is the last word, and the role is everything before it, because three
		// of the nine names carry a space or a comma.
		if (rest.length === 0) return { kind: "picker" };
		// The whole tail wins if it names a role: three of the nine carry a space or a comma, so
		// `roles arena runners` is a question, not a role and a model called "runners".
		const whole = rest.join(" ");
		if (isRoleName(whole)) return { kind: "roles-show", role: whole };
		const model = rest[rest.length - 1] ?? "";
		const name = rest.slice(0, -1).join(" ");
		if (isRoleName(name)) return { kind: "roles-set", role: name, model };
		return { kind: "unknown", text: `${first} ${rest.join(" ")}`.trim() };
	}
	if (first === "wayfinder" && rest.length === 0) return { kind: "wayfinder" };
	if (first === "on" && rest.length === 0) return { kind: "mode", on: true };
	if (first === "off" && rest.length === 0) return { kind: "mode", on: false };
	if (first === "show" && rest.length === 0) return { kind: "show" };
	if (first === "help" && rest.length === 0) return { kind: "help" };
	if (first === "loop") {
		const [second, ...more] = rest;
		if (second === "off") return { kind: "loop", on: false };
		if (second === "on") {
			const parsed = parseMax(more.join(" "));
			return { kind: "loop", on: true, max: parsed.max, problem: parsed.problem };
		}
		return { kind: "unknown", text: `loop ${rest.join(" ")}`.trim() };
	}
	if (first === "budget") {
		const value = rest[0];
		if (value !== undefined && (BUDGETS as readonly string[]).includes(value)) {
			return { kind: "budget", budget: value as Budget };
		}
		return { kind: "unknown", text: `budget ${rest.join(" ")}`.trim() };
	}
	return { kind: "unknown", text: words.join(" ") };
}

/** The help text, one line per verb. */
export function helpText(): string {
	return [
		"/pstack — toggle pstack for this session",
		"/pstack roles — pick a model per role (a dialog)",
		"/pstack roles <role> — what that role holds now",
		"/pstack roles <role> <provider/id:level> — write it, no dialog",
		"/pstack on | wayfinder | off — use poteto mode, plan with Wayfinder, or disable pstack",
		"/pstack loop on [max] | off — keep working until the count runs out",
		`/pstack budget ${BUDGETS.join("|")} — lower every role and re-derive its level`,
		"/pstack show — the config path and the roles as they stand",
	].join("\n");
}

/**
 * Re-derive every role's effective level from its base and the budget.
 *
 * This is the only place the budget is applied (ticket *The model-role schema*): the file stores the
 * result, and a hand-edited budget is caught by the section rather than obeyed.
 */
export function deriveRoles(config: PstackConfig, budget: Budget, offered?: Levels): PstackConfig {
	const roles: Partial<Record<RoleName, Role>> = {};
	for (const name of ROLE_NAMES) {
		const role = config.roles?.[name];
		if (!role) continue;
		const models = role.models.map((value, index) => {
			const ref = parseModelRef(value);
			const base = role.base?.[index];
			if (!ref || ref.kind !== "model" || base === undefined || base === "inherit") return value;
			return `${ref.provider}/${ref.id}:${shift(base as Rung, budget, offered?.(ref.provider, ref.id))}`;
		});
		roles[name] = { models, base: role.base ?? role.models.map(() => "xhigh") };
	}
	return { budget, roles };
}

/**
 * Set one role to a model at a level the operator chose: the level becomes the base, and the stored
 * model carries what the budget makes of it.
 */
export function setRole(
	config: PstackConfig,
	name: RoleName,
	model: { provider: string; id: string },
	level: Rung,
	budget: Budget,
	offered?: Levels,
): PstackConfig {
	const seats = config.roles?.[name]?.models.length ?? 1;
	const effective = shift(level, budget, offered?.(model.provider, model.id));
	return {
		budget,
		roles: {
			...config.roles,
			[name]: {
				models: Array.from({ length: seats }, () => `${model.provider}/${model.id}:${effective}`),
				base: Array.from({ length: seats }, () => level),
			},
		},
	};
}

export function isLevel(value: unknown): value is Rung {
	return typeof value === "string" && (RUNGS as readonly string[]).includes(value);
}

export { isRoleName };

/**
 * The scripted form: one role, one `provider/id:level`, and the budget that is already in the file.
 *
 * The level becomes the base (the budget lowers it at write, exactly as the picker does), and every seat
 * of a list role takes the same value — a seat-at-a-time edit is the file's own job.
 */
export type SetOutcome =
	| { ok: true; next: PstackConfig; effective: string }
	| { ok: false; problem: string };

export function setRoleFromString(
	config: PstackConfig,
	name: RoleName,
	model: string,
	budget: Budget,
	offered?: Levels,
): SetOutcome {
	const ref = parseModelRef(model);
	if (!ref || ref.kind !== "model") {
		return { ok: false, problem: `"${model}" is not provider/id[:level]` };
	}
	if (ref.level === undefined) {
		return { ok: false, problem: `"${model}" has no level; give one of ${RUNGS.join(", ")} (for example ${ref.provider}/${ref.id}:xhigh)` };
	}
	if (!isLevel(ref.level)) {
		return { ok: false, problem: `level "${ref.level}" is not one of ${RUNGS.join(", ")}` };
	}
	const next = setRole(config, name, { provider: ref.provider, id: ref.id }, ref.level, budget, offered);
	const effective = `${ref.provider}/${ref.id}:${shift(ref.level, budget, offered?.(ref.provider, ref.id))}`;
	return { ok: true, next, effective };
}
