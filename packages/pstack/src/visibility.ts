/**
 * Which skills the block shows.
 *
 * Never a file edit: `skills/` is byte-identical to upstream (ticket *Pristine upstream text or in-place
 * patches*), and the map decided visibility is a runtime flip on the loaded list (ticket *Block cost and
 * explicit-only skills*).
 *
 * Two kinds of name are here:
 *
 *  - **ours**: `poteto-mode` is shown because its own description says to use it on request, and
 *    `setup-pstack` is hidden because `/pstack` replaces it on pi;
 *  - **tdd and teach**: hidden under the bare names. No installed copy shadows them today, so this list
 *    hides pstack's own two files, which already carry `disable-model-invocation: true`: the flip is a
 *    no-op that keeps them out of the block if upstream ever drops the flag. The block shows them as
 *    `pstack-tdd` and `pstack-teach`, contributed by the provider in `aliases.ts` (ticket *Explicit
 *    pstack names for the shadowed skills*). The bare names still *resolve*, which is pi's rule for the
 *    flag: it filters the block, never the lookup.
 */
export const SHOWN = ["poteto-mode"] as const;
export const HIDDEN = ["setup-pstack", "tdd", "teach"] as const;

type Flagged = { name?: unknown; disableModelInvocation?: unknown };

/**
 * Apply the overrides to pi's loaded skills, in place, before the prompt is built.
 *
 * Returns the names it changed, for the session record. A name that is not loaded is not an error: the
 * port is absent, upstream renamed it, or the user never installed the shadowing skill.
 */
export function applyVisibility(skills: readonly unknown[]): string[] {
	const changed: string[] = [];
	for (const entry of skills) {
		if (typeof entry !== "object" || entry === null) continue;
		const skill = entry as Flagged;
		const name = typeof skill.name === "string" ? skill.name : undefined;
		if (name === undefined) continue;
		if ((SHOWN as readonly string[]).includes(name) && skill.disableModelInvocation !== false) {
			skill.disableModelInvocation = false;
			changed.push(name);
		}
		if ((HIDDEN as readonly string[]).includes(name) && skill.disableModelInvocation !== true) {
			skill.disableModelInvocation = true;
			changed.push(name);
		}
	}
	return changed;
}
