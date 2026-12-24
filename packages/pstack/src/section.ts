/**
 * The `pstack` system-prompt section: the adapter pointer, the mode reminder, and the roles.
 *
 * Written by mutating `event.systemPromptOptions.sections` and returning `undefined` — never by returning
 * `{systemPrompt}`, which would drop every other extension's section (map Notes, memory #176).
 *
 * Three states are loud rather than silent (ticket *The enforcement package*): a role whose model this
 * session cannot resolve, a level the model does not offer (pi would clamp it, and pi's clamp searches
 * upward first), and a budget that no longer matches the stored levels. Each keeps the line it describes
 * and adds the reason.
 */
import type { Mode } from "./state.ts";
import { ghFlowsEnabled } from "./gh.ts";
import {
	type GhFlows,
	ROLE_NAMES,
	RUNGS,
	type Levels,
	type PstackConfig,
	type RoleName,
	type Rung,
	isRung,
	parseModelRef,
	staleRoles,
} from "./config.ts";

/** The section tag. Legal under pi's name rule, not `preamble`, and unused by pi and by this repo. */
export const SECTION = "pstack";

/** The hidden skill that maps Cursor names onto pi. Named, never pathed: the port's path differs. */
export const ADAPTER_SKILL = "pstack-pi";

export const MODE_LINES = [
	'poteto mode is on. Read the poteto-mode skill (await skill("poteto-mode")) before starting a task.',
	"Open the todo list before the first edit. Re-read pstack-pi before the first spawn.",
	"pstack's tdd and teach are skill(\"pstack-tdd\") and skill(\"pstack-teach\"). A bare \"tdd\" or \"teach\" also",
	"resolves, to whichever file pi's rank puts first.",
].join("\n");

const LEAD_ROUTES = [
	"For /skill:poteto-mode implement <map-path> or another request to implement an approved Wayfinder map,",
	'follow `await skill("wayfinder-implement")` before choosing a playbook. A map question is not a build request.',
	'For Wayfinder planning, use `await skill("wayfinder")` instead. Otherwise pick the matching poteto playbook.',
].join("\n");

const WAYFINDER_LINES = [
	'wayfinder mode is on. Read await skill("wayfinder-mode") and await skill("matt-pi") before working.',
	'Use only await skill("pstack-prototype") for prototypes. Return evidence to the decision ticket.',
	"Wait for human decisions. Planning approval is not permission to implement. Leave production code unchanged.",
].join("\n");

export const HANDOFF = [
	"Handing off an approved map ends planning. Do not start implementation or write production files.",
	"End the handoff reply with `/skill:poteto-mode implement <map-path>` using the actual map path.",
	"Quote the path when it contains spaces. Stop and wait for the user to send the command.",
].join("\n");

export function wayfinderLines(child = false): string {
	return `${WAYFINDER_LINES}\n${child ? "Report your assigned findings to the lead. The lead owns the handoff." : HANDOFF}`;
}

export type SectionInput = {
	config: PstackConfig;
	mode: Mode;
	child?: boolean;
	/** Whether this session can resolve a model reference — false in a host with no registry. */
	resolves: (ref: { provider: string; id: string }) => boolean;
	/** The rungs each model offers, when the session's registry knows them. */
	offers?: Levels;
	warnings: string[];
	/** Whether `gh` was found on PATH; consulted only when `config.ghFlows` is `"auto"` or unset. */
	ghAvailable?: boolean;
};

/** The `poteto-mode` playbooks gated on `gh` by `pstack-pi`. */
export const GH_PLAYBOOKS = ["opening-a-pr", "babysit", "shipping", "autopilot-full", "autopilot-stack"] as const;

/** One line the model reads before `pstack-pi`'s skip table, so a static file never overrides a live host fact. */
export function ghFlowsLine(mode: GhFlows | undefined, ghAvailable: boolean): string {
	const enabled = ghFlowsEnabled(mode, ghAvailable);
	const names = GH_PLAYBOOKS.join(", ");
	if (enabled) {
		const why = mode === "on" ? 'ghFlows is "on"' : "gh CLI found";
		return `gh PR flows are enabled (${why}). Run ${names} per their playbooks with gh; pstack-pi's gh skip does not apply.`;
	}
	const why = mode === "off" ? 'ghFlows is "off"' : "gh CLI not found";
	return `gh PR flows are skipped (${why}). Apply pstack-pi's skip row for ${names}.`;
}

function roleLine(name: RoleName, config: PstackConfig, input: SectionInput): string {
	const role = config.roles?.[name];
	if (!role) return `${name}=inherit (unset)`;
	const parts: string[] = [];
	role.models.forEach((value, index) => {
		const ref = parseModelRef(value);
		if (!ref) {
			parts.push(`${value} (unreadable)`);
			return;
		}
		if (ref.kind === "inherit") {
			parts.push("inherit");
			return;
		}
		const clause: string[] = [];
		if (!input.resolves(ref)) clause.push("unavailable, inherits the session model");
		if (ref.level !== undefined && !isRung(ref.level)) {
			clause.push(`level "${ref.level}" is not one of ${RUNGS.join("/")}`);
		} else if (ref.level !== undefined) {
			// A rung the model hides is the trap this clause exists for: pi clamps it upward rather than
			// down, so a budget that meant to lower a kimi seat would raise it to `max`.
			const offered = input.offers?.(ref.provider, ref.id);
			if (offered && !offered.includes(ref.level as Rung)) {
				clause.push(
					offered.length === 0
						? "this model offers none of pstack's rungs"
						: `this model does not offer "${ref.level}"; it offers ${offered.join("/")}`,
				);
			}
		}
		const base = role.base?.[index];
		if (base !== undefined && base !== "inherit" && ref.level !== undefined) {
			clause.push(`base ${base}, budget ${config.budget ?? "large"}`);
		}
		parts.push(clause.length > 0 ? `${value} (${clause.join("; ")})` : value);
	});
	return `${name}=${parts.join(", ")}`;
}

/** The whole section text for one session. */
export function sectionText(input: SectionInput): string {
	const lines = [
		`pstack skills are written for Cursor. Before following one, read the ${ADAPTER_SKILL} skill`,
		`(await skill("${ADAPTER_SKILL}") in a cell, or /skill:${ADAPTER_SKILL}).`,
		ghFlowsLine(input.config.ghFlows, input.ghAvailable ?? false),
	];
	if (input.mode === "poteto") {
		lines.push("", MODE_LINES, input.child ? "Follow your assigned brief. The lead owns the map handoff." : LEAD_ROUTES);
	}
	if (input.mode === "wayfinder") lines.push("", wayfinderLines(input.child));
	const configured = input.config.roles !== undefined && Object.keys(input.config.roles).length > 0;
	if (!configured) {
		lines.push("", "roles: unset — run /pstack, and every spawn inherits the session model.");
	} else {
		const stale = staleRoles(input.config);
		lines.push("", "roles (model[:level], with the base and budget it came from):");
		for (const name of ROLE_NAMES) lines.push(`- ${roleLine(name, input.config, input)}`);
		if (stale.length > 0) {
			lines.push(
				`budget changed since /pstack wrote the roles (${stale.join(", ")}), so the stored levels stand. Run /pstack to re-derive them.`,
			);
		}
	}
	for (const warning of input.warnings) lines.push(warning);
	return lines.join("\n");
}
