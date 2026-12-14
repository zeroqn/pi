/**
 * The rungs a model offers — pi's own rule, mirrored here.
 *
 * This package loads from disk inside pi's checkout, where `@earendil-works/pi-ai` is not installed
 * beside it, so the predicate cannot be imported: a bare import fails at load and takes the whole
 * extension with it (measured against the installed checkout). The rule it mirrors is
 * `getSupportedThinkingLevels` in `@earendil-works/pi-ai/src/models.ts`:
 *
 *  - a non-reasoning model offers no rung at all;
 *  - a level mapped to `null` is hidden;
 *  - `xhigh` and `max` are opt-in, so they are offered only when the map names a value for them;
 *  - every other level is offered unless the map hides it.
 *
 * pi then clamps a level a model hides to the nearest one it offers, and its clamp searches upward
 * first, which is why the budget walk needs this list (see `shift` in `config.ts`).
 */
import { RUNGS, type Offered, type Rung } from "./config.ts";

/** The part of a pi model this needs. */
export type ModelLike = {
	reasoning?: boolean;
	thinkingLevelMap?: Partial<Record<Rung | "off" | "minimal", string | null>>;
};

/** The rungs `model` offers, or `undefined` when this session has no such model. */
export function offeredRungs(model: ModelLike | undefined | null): Offered | undefined {
	if (!model) return undefined;
	if (!model.reasoning) return [];
	const map = model.thinkingLevelMap ?? {};
	const out: Rung[] = [];
	for (const rung of RUNGS) {
		const mapped = map[rung];
		if (mapped === null) continue;
		if (rung === "xhigh" || rung === "max") {
			if (mapped !== undefined) out.push(rung);
			continue;
		}
		out.push(rung);
	}
	return out;
}
