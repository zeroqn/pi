/**
 * `/pstack` — one command, three verbs plus two operations the schema needs.
 *
 *   /pstack                      the role picker
 *   /pstack on | off             the mode (ticket *Is pstack a mode*)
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
	| { kind: "picker" }
	| { kind: "mode"; on: boolean }
	| { kind: "loop"; on: boolean; max?: number; problem?: string }
	| { kind: "budget"; budget: Budget }
	| { kind: "show" }
	| { kind: "help" }
	| { kind: "unknown"; text: string };

export function parseCommand(args: string): Verb {
	const words = args.trim().split(/\s+/).filter((word) => word.length > 0);
	const [first, ...rest] = words;
	if (first === undefined) return { kind: "picker" };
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
		"/pstack — pick a model per role",
		"/pstack on | off — poteto mode for this session",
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
export function deriveRoles(config: PstackConfig, budget: Budget): PstackConfig {
	const roles: Partial<Record<RoleName, Role>> = {};
	for (const name of ROLE_NAMES) {
		const role = config.roles?.[name];
		if (!role) continue;
		const models = role.models.map((value, index) => {
			const ref = parseModelRef(value);
			const base = role.base?.[index];
			if (!ref || ref.kind !== "model" || base === undefined || base === "inherit") return value;
			return `${ref.provider}/${ref.id}:${shift(base as Rung, budget)}`;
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
): PstackConfig {
	const seats = config.roles?.[name]?.models.length ?? 1;
	const effective = shift(level, budget);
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
