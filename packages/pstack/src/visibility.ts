/**
 * Which skills the block shows.
 *
 * Never a file edit: `skills/` is byte-identical to upstream (ticket *Pristine upstream text or in-place
 * patches*), and the map decided visibility is a runtime flip on the loaded list (ticket *Block cost and
 * explicit-only skills*).
 *
 * Three kinds of name are here:
 *
 *  - **ours**: `poteto-mode` is shown because its own description says to use it on request;
 *  - **hidden whatever the mode**: `setup-pstack`, because `/pstack` replaces it on pi;
 *  - **hidden while poteto mode is on**: `tdd` and `teach`. Root `pi.skills` excludes pstack's own two
 *    files of those names, so the loaded pair is `pi-matt-skills`'s (see `packages/matt-skills/README.md`),
 *    and this flip is what keeps them out of the block while the mode is on. Turning the mode off
 *    restores the flag each entry arrived with: `teach` carries `disable-model-invocation: true` in its
 *    own frontmatter, so restoring it is not the same as showing it.
 *
 * The aliases `pstack-tdd` and `pstack-teach` are hidden under the mode too, but they are published by
 * `./aliases` from a provider listing rather than loaded by pi, so the flip for them lives there.
 *
 * A bare name that this list hides still *resolves*, which is pi's rule for the flag: it filters the
 * block, never the lookup.
 */
export const SHOWN = ["poteto-mode"] as const;
export const HIDDEN = ["setup-pstack"] as const;
export const MODE_HIDDEN = ["tdd", "teach"] as const;

type Flagged = { name?: unknown; disableModelInvocation?: unknown };

/**
 * The flag each entry carried before this session touched it, so switching the mode off restores it.
 *
 * Weak, because the entries belong to pi's resource loader and a reload replaces them; an entry that
 * never comes back must not be kept alive by this table.
 */
const originals = new WeakMap<object, boolean>();

/**
 * Apply the overrides to pi's loaded skills, in place, before the prompt is built.
 *
 * Returns the names it changed, for the session record. A name that is not loaded is not an error: the
 * port is absent, upstream renamed it, or the user never installed the shadowing skill.
 */
export function applyVisibility(skills: readonly unknown[], mode: boolean): string[] {
	const changed: string[] = [];
	for (const entry of skills) {
		if (typeof entry !== "object" || entry === null) continue;
		const skill = entry as Flagged;
		const name = typeof skill.name === "string" ? skill.name : undefined;
		if (name === undefined) continue;
		if ((SHOWN as readonly string[]).includes(name)) {
			if (skill.disableModelInvocation !== false) {
				skill.disableModelInvocation = false;
				changed.push(name);
			}
			continue;
		}
		if ((HIDDEN as readonly string[]).includes(name)) {
			if (skill.disableModelInvocation !== true) {
				skill.disableModelInvocation = true;
				changed.push(name);
			}
			continue;
		}
		if ((MODE_HIDDEN as readonly string[]).includes(name)) {
			let original = originals.get(skill as object);
			if (original === undefined) {
				original = skill.disableModelInvocation === true;
				originals.set(skill as object, original);
			}
			const wanted = mode ? true : original;
			if (skill.disableModelInvocation !== wanted) {
				skill.disableModelInvocation = wanted;
				changed.push(name);
			}
		}
	}
	return changed;
}
