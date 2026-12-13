/**
 * `pstack-tdd` and `pstack-teach`: pstack's own tdd and teach, under names no installed skill can take.
 *
 * Precedence in pi is ranked (`core/package-manager.ts:262`): a user-local skill (rank 2) and a project
 * skill (rank 3) both outrank this package (rank 4), so any `tdd` or `teach` installed there wins the bare
 * name. A package can never win that collision without renaming upstream's file, which the byte-identity
 * invariant forbids — so the explicit route is **a different name**, and the name reads the verbatim body
 * from `skills/` at call time. One copy on disk, no edit, no drift.
 *
 * A bare `tdd` answers this package's file while no installed copy shadows it, and the alias keeps
 * answering here when one returns. The alias is also the only route that shows the body: both upstream
 * files carry `disable-model-invocation: true`.
 *
 * The vehicle is `pi-skill-bridge`'s provider contract, duplicated as a literal rather than imported:
 * a provider that cannot resolve a private workspace package must still be able to publish, and the
 * reader must not learn providers by name (`.scratch/skill-bridge`, `src/convention.ts`).
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";

/** Where providers publish. Duplicated by every provider, on purpose. */
const PROVIDERS_SYMBOL = Symbol.for("pi-skill-bridge:providers");
const API_VERSION = 1;
const OWNER = "pstack";

/** The two names this provider publishes, and the upstream skill each reads. */
export const ALIASES = [
	{ name: "pstack-tdd", upstream: "tdd" },
	{ name: "pstack-teach", upstream: "teach" },
] as const;

export type AliasName = (typeof ALIASES)[number]["name"];
export type AliasEntry = {
	name: string;
	description: string;
	location: string;
	scope: string;
	disableModelInvocation: boolean;
};

/** A SKILL.md's body: the file without its frontmatter, normalised the way pi's own reader does. */
export function stripFrontmatter(content: string): string {
	const normalized = content.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
	if (!normalized.startsWith("---\n")) return normalized;
	const end = normalized.indexOf("\n---", 3);
	if (end === -1) return normalized;
	return normalized.slice(end + 4).trim();
}

/** The `description` field of a SKILL.md's frontmatter, unquoted; a fallback when it cannot be read. */
export function descriptionOf(content: string, fallback: string): string {
	const normalized = content.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
	if (!normalized.startsWith("---\n")) return fallback;
	const end = normalized.indexOf("\n---", 3);
	if (end === -1) return fallback;
	const frontmatter = normalized.slice(4, end);
	const match = frontmatter.match(/^description:\s*(.*)$/m);
	if (!match) return fallback;
	let value = (match[1] ?? "").trim();
	// A quoted value may wrap; a folded value may continue on indented lines. Both end at a blank line or
	// the next key, which the frontmatter's end already bounds.
	if (value.startsWith('"') || value.startsWith("'")) {
		const quote = value[0];
		if (value.endsWith(quote) && value.length > 1) return value.slice(1, -1);
		const lines = frontmatter.split("\n").slice(frontmatter.split("\n").findIndex((line) => line.startsWith("description:")));
		const text = lines.join(" ").trim();
		return text.slice(text.indexOf(quote) + 1).replace(new RegExp(`${quote}.*$`), "");
	}
	return value;
}

/** Where one alias's file lives, and what it answers. */
function fileFor(skillsDir: string, upstream: string): string {
	return join(skillsDir, upstream, "SKILL.md");
}

/** The entries `list()` answers with. A missing file is dropped rather than advertised. */
export function aliasEntries(skillsDir: string): AliasEntry[] {
	const out: AliasEntry[] = [];
	for (const alias of ALIASES) {
		const file = fileFor(skillsDir, alias.upstream);
		try {
			const content = readFileSync(file, "utf8");
			out.push({
				name: alias.name,
				description: descriptionOf(content, `pstack's own copy of ${alias.upstream}.`),
				location: file,
				scope: OWNER,
				// **Shown**, unlike every other pstack skill: the two names exist precisely because the
				// installed `tdd` and `teach` are hidden from the block below, and a hidden alias would be
				// reachable only by a model that already knew to ask for it.
				disableModelInvocation: false,
			});
		} catch {
			/* a port without its tree advertises nothing */
		}
	}
	return out;
}

/** The body for one alias name, or `undefined` when this provider does not own it. */
export function readAlias(skillsDir: string, name: string): { content: string; files: string[] } | undefined {
	const alias = ALIASES.find((candidate) => candidate.name === name);
	if (!alias) return undefined;
	try {
		return { content: stripFrontmatter(readFileSync(fileFor(skillsDir, alias.upstream), "utf8")), files: [] };
	} catch {
		return undefined;
	}
}

type SessionProviders = Map<string, unknown>;

function slot(): Map<string, SessionProviders> {
	const holder = globalThis as Record<symbol, unknown>;
	const existing = holder[PROVIDERS_SYMBOL];
	if (existing instanceof Map) return existing as Map<string, SessionProviders>;
	const created = new Map<string, SessionProviders>();
	holder[PROVIDERS_SYMBOL] = created;
	return created;
}

/**
 * Publish this session's aliases. Re-registering under the same owner replaces rather than appends, which
 * is what makes it safe to call on every turn: pi's jiti loader re-imports an entry while `globalThis`
 * survives.
 */
export function registerAliases(sessionKey: string, skillsDir: string): void {
	const provider = {
		owner: OWNER,
		apiVersion: API_VERSION,
		list: () => aliasEntries(skillsDir),
		read: (name: string) => readAlias(skillsDir, name),
	};
	const holders = slot();
	const existing = holders.get(sessionKey);
	if (existing instanceof Map) existing.set(OWNER, provider);
	else holders.set(sessionKey, new Map([[OWNER, provider]]));
}
