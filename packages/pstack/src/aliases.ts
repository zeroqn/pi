/**
 * pstack skill aliases and the Wayfinder override for prototype tickets.
 *
 * Precedence in pi is ranked (`core/package-manager.ts:262`): a user-local skill (rank 2) and a project
 * skill (rank 3) both outrank this package (rank 4), so any `tdd` or `teach` installed there wins the bare
 * name. A package can never win that collision without renaming upstream's file, which the byte-identity
 * invariant forbids — so the explicit route is **a different name**, and the name reads the verbatim body
 * from `skills/` at call time. One copy on disk, no edit, no drift.
 *
 * A bare `tdd` answers another package's copy (`pi-matt-skills` ships one, and root `pi.skills` excludes
 * these two files so the two names no longer collide), and the alias still answers here. The alias is
 * the route this package owns: both of its files carry `disable-model-invocation: true`, and the mode
 * hides the alias too.
 *
 * The vehicle is `pi-skill-bridge`'s provider contract, duplicated as a literal rather than imported:
 * a provider that cannot resolve a private workspace package must still be able to publish, and the
 * reader must not learn providers by name (`.scratch/skill-bridge`, `src/convention.ts`).
 *
 * **Visibility follows the mode.** The block advertises tdd and teach only while pstack is off. The
 * flag is read at `list()` time rather than at registration, so a `/pstack` toggle reaches the very next
 * prompt no matter which extension's `before_agent_start` handler runs first.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Mode } from "./state.ts";
import { wayfinderLines } from "./section.ts";
import { applyVisibility } from "./visibility.ts";

/** Where providers publish. Duplicated by every provider, on purpose. */
const PROVIDERS_SYMBOL = Symbol.for("pi-skill-bridge:providers");
const API_VERSION = 1;
const OWNER = "pstack";

/** Only the prototype is a playbook rather than a standalone skill. */
export const ALIASES = [
	{ name: "pstack-tdd", upstream: "tdd" },
	{ name: "pstack-teach", upstream: "teach" },
	{ name: "pstack-prototype", upstream: "poteto-mode/playbooks/prototype.md" },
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
	return upstream.endsWith(".md") ? join(skillsDir, upstream) : join(skillsDir, upstream, "SKILL.md");
}

/** Hide the bare prototype in the block. The bridge still routes a by-name read to this provider. */
export function aliasEntries(skillsDir: string, mode: Mode): AliasEntry[] {
	const out: AliasEntry[] = [];
	for (const alias of ALIASES) {
		const file = fileFor(skillsDir, alias.upstream);
		try {
			const content = readFileSync(file, "utf8");
			const prototype = alias.name === "pstack-prototype";
			const entry = {
				name: alias.name,
				description: prototype
					? "Compare throwaway prototypes and report observations, tradeoffs and a recommendation."
					: descriptionOf(content, `pstack's own copy of ${alias.upstream}.`),
				location: file,
				scope: OWNER,
				disableModelInvocation: prototype ? mode !== "wayfinder" : mode !== "off",
			};
			out.push(entry);
			if (prototype && mode === "wayfinder") {
				out.push({ ...entry, name: "prototype", disableModelInvocation: true });
			}
		} catch {
			// Keep the bare name claimed so a missing playbook cannot silently select Matt's prototype.
			if (alias.name === "pstack-prototype" && mode === "wayfinder") {
				out.push({ name: "prototype", description: "", location: file, scope: OWNER, disableModelInvocation: true });
			}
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
export function registerAliases(
	sessionKey: string,
	skillsDir: string,
	mode: () => Mode,
	wayfinder?: { location: string; child: boolean; enter: () => void },
): void {
	const provider = {
		owner: OWNER,
		apiVersion: API_VERSION,
		applyVisibility: (skills: readonly unknown[]) => applyVisibility(skills, mode()),
		list() {
			const entries = aliasEntries(skillsDir, mode());
			// Use the file pi actually resolved, never a hard-coded checkout or a second bundled copy.
			if (wayfinder && mode() !== "off") {
				entries.push({
					name: "wayfinder",
					location: wayfinder.location,
					scope: OWNER,
					description: "Plan a Wayfinder map",
					disableModelInvocation: true,
				});
			}
			return entries;
		},
		read(name: string) {
			if (name === "wayfinder" && wayfinder && mode() !== "off") {
				const body = stripFrontmatter(readFileSync(wayfinder.location, "utf8"));
				wayfinder.enter();
				// A cell runs after Pi has already built this turn's system prompt.
				return { content: `${body}\n\n${wayfinderLines(wayfinder.child)}`, files: [] };
			}
			return readAlias(skillsDir, name === "prototype" && mode() === "wayfinder" ? "pstack-prototype" : name);
		},
	};
	const holders = slot();
	const existing = holders.get(sessionKey);
	if (existing instanceof Map) existing.set(OWNER, provider);
	else holders.set(sessionKey, new Map([[OWNER, provider]]));
}
