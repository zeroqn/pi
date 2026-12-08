/**
 * contribution — what this package offers a session, and the gate that decides whether it exists at all.
 *
 * `btw` is contributed **only** when a model is usable in this session: the session's active model, or the
 * configured one found in its registry. Otherwise the name is not in the kernel at all and a call is
 * monty's bare `NameError` — a name that exists but cannot work is worse than a name that does not exist.
 *
 * Unlike `ask-user-question`, this gate has no UI condition: the side thread needs no renderer, so it is
 * contributed to root sessions and spawned children alike. `input.progress` is forwarded, which is how a
 * long side answer reaches the cell's output while it is being written.
 *
 * The config is read **twice on purpose**: once at the mount for the prose and the warnings the session
 * record should hold, and once per call inside the host function. A model or level edited in
 * `btw.jsonc` therefore lands on the next `btw()` call rather than requiring a new session — the one thing
 * this package does not need advisor's "next session" surprise for.
 */
import {
	API_VERSION,
	type ContributorAnswer,
	registerContributor,
	type SessionInput,
} from "../../host-bridge/src/convention.ts";

import { type BtwConfig, loadConfig } from "./config.ts";
import { createBtwHost } from "./host.ts";
import {
	BTW_HOST_FN,
	BTW_OWNER,
	DEFAULT_DESCRIPTION,
	DEFAULT_PROMPT_GUIDELINES,
	DEFAULT_PROMPT_SNIPPET,
	type BtwProse,
} from "./messages.ts";
import { resolveBtwModel } from "./model.ts";

/** This package's name in a kernel's receipts, records and refusals. */
export const BTW_OWNER_NAME = BTW_OWNER;

/** The prose the model is given, overridable per field from the config's `guidance`. */
export function btwProse(config: BtwConfig = {}): BtwProse {
	const guidance = config.guidance ?? {};
	return {
		description: guidance.description ?? DEFAULT_DESCRIPTION,
		promptSnippet: guidance.promptSnippet ?? DEFAULT_PROMPT_SNIPPET,
		promptGuidelines: guidance.promptGuidelines ?? DEFAULT_PROMPT_GUIDELINES,
	};
}

/** The ctx surface the gate needs: a model, and a registry that can find one. */
type GateContext = {
	model?: Parameters<typeof resolveBtwModel>[0]["currentModel"];
	modelRegistry?: Parameters<typeof resolveBtwModel>[0]["modelRegistry"];
};

/**
 * This package's answer for one session. A session with no usable model gets **no contribution**, and the
 * reason is reported through the seam's `problems` so the absence is loud in the session record.
 */
export function btwAnswer(input: SessionInput): ContributorAnswer | null {
	const { config, warnings } = loadConfig();
	const ctx = input.ctx as GateContext | null | undefined;
	const usable = resolveBtwModel({ config, currentModel: ctx?.model, modelRegistry: ctx?.modelRegistry });
	const problems = [...warnings, ...(usable?.warnings ?? [])];
	if (!usable) {
		problems.push(
			config.model
				? `btw: model ${config.model} is not usable in this session, and there is no active model to fall back to`
				: "btw: this session has no active model",
		);
		return problems.length > 0 ? { problems } : null;
	}

	const prose = btwProse(config);
	return {
		contribution: {
			owner: BTW_OWNER,
			hostFns: {
				[BTW_HOST_FN]: createBtwHost({
					ctx: input.ctx,
					progress: input.progress,
					config: () => loadConfig().config,
				}),
			},
			description: prose.description,
			snippet: prose.promptSnippet,
			guidelines: prose.promptGuidelines,
		},
		problems,
	};
}

export const btwRegistration = {
	key: "pi-btw",
	owner: BTW_OWNER,
	apiVersion: API_VERSION,
	session: (input: SessionInput) => btwAnswer(input),
};

registerContributor(btwRegistration);
