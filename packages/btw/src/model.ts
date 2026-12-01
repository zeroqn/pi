/**
 * model — which model answers, at which level, and the bridge to the session's registry.
 *
 * Carried from `@narumitw/pi-btw` v0.65.0 `btw.ts` (`createModelRegistryCompleteSimple`, `resolveBtwModel`,
 * `readBtwSessionId`) with two deliberate changes:
 *
 *  - the configured model is still checked against `getAvailable()`, because a model without credentials
 *    fails later with a message about the provider rather than about the config, and it still warns and
 *    falls back to the session's model (upstream's behaviour);
 *  - the session's model is **not** availability-checked. In a cell the active model is what this session
 *    actually runs on (a virtual model routes from it), and refusing it because `getAvailable()` does not
 *    list it would disable the side thread exactly where it is most useful.
 *
 * `streamSimple` on the registry is the extension-legal route (pi's docs, extensions.md §`ctx.modelRegistry`):
 * it resolves request-time authentication and applies credential-derived fields, which the global
 * `pi-ai/compat` completion cannot see. Upstream already ships the adapter; the flag
 * `appliesRequestHeaderTransforms` is how it tells `side-thread.ts` its headers are already transformed.
 */
import {
	type Api,
	type AssistantMessage,
	clampThinkingLevel,
	type Context,
	type Model,
	type ModelsSimpleStreamOptions,
	type ThinkingLevel,
} from "@earendil-works/pi-ai";

import type { BtwConfig, BtwThinkingLevel } from "./config.ts";
import { parseModelReference } from "./config.ts";
import type { CompleteSimpleFunction } from "./side-thread.ts";

/** The registry surface this package needs, taken from pi's `ModelRegistry`. */
export type BtwModelRegistry = {
	find(provider: string, modelId: string): Model<Api> | undefined;
	getAvailable(): Model<Api>[];
	/** `AssistantMessageEventStream.result()` resolves the final assistant message. */
	streamSimple(
		model: Model<Api>,
		context: Context,
		options?: ModelsSimpleStreamOptions,
	): { result(): Promise<AssistantMessage> };
};

/** Adapt the session's registry to the `completeSimple` `side-thread.ts` expects. */
export function createModelRegistryCompleteSimple(modelRegistry: BtwModelRegistry): CompleteSimpleFunction {
	const completeSimple: CompleteSimpleFunction = async (model, context, options) =>
		modelRegistry.streamSimple(model as Model<Api>, context, options).result();
	completeSimple.appliesRequestHeaderTransforms = true;
	return completeSimple;
}

export interface ResolvedBtwModel {
	model: Model<Api>;
	/** `provider:id`, upstream's label. */
	label: string;
	/** Something the human should know about the choice, e.g. a configured model that fell back. */
	warnings: string[];
}

/**
 * The configured model when it is usable, else the session's own — and `undefined` when neither exists.
 */
export function resolveBtwModel(input: {
	config: BtwConfig;
	currentModel: Model<Api> | undefined;
	modelRegistry: BtwModelRegistry | undefined;
}): ResolvedBtwModel | undefined {
	const { config, currentModel, modelRegistry } = input;
	const warnings: string[] = [];
	const fallbackLabel = currentModel ? `${currentModel.provider}:${currentModel.id}` : "the session model";

	if (config.model && modelRegistry) {
		const reference = parseModelReference(config.model);
		if (!reference) {
			warnings.push(`pi-btw model ${config.model} is invalid; falling back to ${fallbackLabel}.`);
		} else {
			const configured = modelRegistry.find(reference.provider, reference.modelId);
			if (!configured) {
				warnings.push(`pi-btw model ${config.model} was not found; falling back to ${fallbackLabel}.`);
			} else if (modelRegistry.getAvailable().some((m) => m.provider === configured.provider && m.id === configured.id)) {
				return { model: configured, label: `${configured.provider}:${configured.id}`, warnings };
			} else {
				warnings.push(`pi-btw model ${config.model} is unavailable; falling back to ${fallbackLabel}.`);
			}
		}
	}

	if (!currentModel) return undefined;
	return { model: currentModel, label: `${currentModel.provider}:${currentModel.id}`, warnings };
}

/** The level to send: the config's, else the session's, clamped to what the model supports. */
export function resolveThinkingLevel(
	model: Model<Api>,
	configured: BtwThinkingLevel | undefined,
	sessionLevel: ThinkingLevel | undefined,
): BtwThinkingLevel {
	const wanted = configured ?? (sessionLevel as BtwThinkingLevel | undefined) ?? "off";
	return clampThinkingLevel(model, wanted as never) as BtwThinkingLevel;
}

/** The session id upstream mirrors into OpenCode's attribution headers; absent on a host that cannot say. */
export function readBtwSessionId(sessionManager: unknown): string | undefined {
	const manager = sessionManager as { getSessionId?: () => string } | undefined;
	if (typeof manager?.getSessionId !== "function") return undefined;
	const id = manager.getSessionId();
	return id.length > 0 ? id : undefined;
}
