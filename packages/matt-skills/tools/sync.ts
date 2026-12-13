/**
 * The sync: copy upstream's `engineering/` and `productivity/` over `skills/`, and stamp what was copied.
 *
 * Two categories, not the whole `skills/`: upstream also ships `misc/`, `in-progress/` and `deprecated/`,
 * and this package carries only the two the session installs. The stamp is computed over what lands
 * here, so `skills/` stays removable and re-copyable with no delta to re-apply.
 *
 * It refuses before it overwrites. A destination that no longer matches the stamp is a hand edit to
 * upstream text, and silently replacing it would lose the edit with no record. The refusal prints the
 * differing paths, which is also the review a bump produces when the destination is clean but upstream
 * has moved.
 */
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createHash } from "node:crypto";
import { differences, treeListing, treeStamp } from "./tree-hash.ts";

export const CATEGORIES = ["engineering", "productivity"] as const;

export type Stamp = {
	repo: string;
	tag: string;
	commit: string;
	version: string;
	categories: string[];
	treeSha256: string;
	fileCount: number;
	syncedAt: string;
};

/** The package root, from this file's own location. */
export function packageRoot(from: string): string {
	return resolve(from, "..");
}

export function readStamp(file: string): Stamp | undefined {
	try {
		const parsed: unknown = JSON.parse(readFileSync(file, "utf8"));
		if (typeof parsed !== "object" || parsed === null) return undefined;
		const stamp = parsed as Partial<Stamp>;
		if (typeof stamp.treeSha256 !== "string" || typeof stamp.version !== "string") return undefined;
		return stamp as Stamp;
	} catch {
		return undefined;
	}
}

/** Upstream's version, from the repository manifest beside its `skills/` tree. */
export function upstreamVersion(dir: string): string | undefined {
	try {
		const parsed: unknown = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
		const version = (parsed as { version?: unknown }).version;
		return typeof version === "string" ? version : undefined;
	} catch {
		return undefined;
	}
}

/** Upstream's `skills/<category>` directories, which are what a sync copies. */
export function sourceTrees(upstream: string, categories: readonly string[] = CATEGORIES): string[] {
	return categories.map((category) => join(upstream, "skills", category));
}

export type SyncResult = {
	ok: boolean;
	message: string;
	/** Paths that differ, for a refusal or for the report of a completed copy. */
	differences?: string[];
};

/**
 * One sync. `today` is injected so a test can pin the stamp's date.
 *
 * Refusals: no upstream, no stamp, a destination that differs from its stamp.
 */
export function sync(input: {
	packageRoot: string;
	upstream: string;
	today?: string;
	/** Report what would happen, change nothing. */
	dryRun?: boolean;
}): SyncResult {
	const skills = join(input.packageRoot, "skills");
	const stampFile = join(input.packageRoot, "upstream.json");
	const sources = sourceTrees(input.upstream);
	const missing = sources.filter((dir) => !existsSync(dir));
	if (missing.length > 0) return { ok: false, message: `no skills tree at ${missing.join(", ")}` };
	if (!existsSync(skills)) return { ok: false, message: `no skills tree at ${skills}` };

	const stamp = readStamp(stampFile);
	if (!stamp) return { ok: false, message: `no usable stamp at ${stampFile}` };

	const version = upstreamVersion(input.upstream);
	if (version === undefined) return { ok: false, message: `no version in ${join(input.upstream, "package.json")}` };

	const before = treeStamp(skills);
	if (before.treeSha256 !== stamp.treeSha256) {
		return {
			ok: false,
			message:
				`${skills} differs from its stamp, so a sync would overwrite a hand edit. ` +
				`Restore it (\`git checkout -- packages/matt-skills/skills\`) before syncing.`,
			differences: differences(treeListing(skills), incomingListing(sources)),
		};
	}

	const incoming = treeStampOf(sources);
	if (incoming.treeSha256 === stamp.treeSha256) {
		return { ok: true, message: `already at ${stamp.version}; ${incoming.fileCount} files unchanged` };
	}
	if (input.dryRun === true) {
		return {
			ok: true,
			message: `would sync ${stamp.version} -> ${version} (${incoming.fileCount} files)`,
			differences: differences(treeListing(skills), incomingListing(sources)),
		};
	}

	rmSync(skills, { recursive: true, force: true });
	for (const category of CATEGORIES) {
		cpSync(join(input.upstream, "skills", category), join(skills, category), { recursive: true });
	}
	const after = treeStamp(skills);
	const next: Stamp = {
		repo: stamp.repo,
		tag: stamp.tag,
		commit: stamp.commit,
		version,
		categories: [...CATEGORIES],
		treeSha256: after.treeSha256,
		fileCount: after.fileCount,
		syncedAt: input.today ?? new Date().toISOString().slice(0, 10),
	};
	writeFileSync(stampFile, `${JSON.stringify(next, null, "\t")}\n`, "utf8");
	return {
		ok: true,
		message: `synced ${stamp.version} -> ${version}; ${after.fileCount} files`,
		differences: differences(incomingListing(sources), treeListing(skills)),
	};
}

/** The listing upstream's categories would produce under the same relative paths `skills/` uses. */
function incomingListing(sources: string[]): Map<string, string> {
	const listing = new Map<string, string>();
	for (const source of sources) {
		const category = source.slice(source.lastIndexOf("/") + 1);
		for (const [rel, sha] of treeListing(source)) listing.set(`${category}/${rel}`, sha);
	}
	return listing;
}

/** The stamp those categories would produce, without copying them first. */
function treeStampOf(sources: string[]): { treeSha256: string; fileCount: number } {
	const listing = incomingListing(sources);
	const sorted = [...listing.keys()].sort();
	const hash = createHash("sha256");
	for (const rel of sorted) hash.update(`${rel}\0${listing.get(rel)}\n`);
	return { treeSha256: hash.digest("hex"), fileCount: listing.size };
}

if (process.argv[1] !== undefined && import.meta.url === `file://${process.argv[1]}`) {
	const args = process.argv.slice(2);
	const dryRun = args.includes("--dry-run");
	const index = args.indexOf("--upstream");
	const root = packageRoot(resolve(".", new URL(".", import.meta.url).pathname));
	const upstream = index >= 0 ? resolve(args[index + 1] ?? "") : resolve(root, "../../../matt");
	const result = sync({ packageRoot: root, upstream, dryRun });
	console.log(result.ok ? result.message : `refused: ${result.message}`);
	for (const line of result.differences ?? []) console.log(`  ${line}`);
	process.exit(result.ok ? 0 : 1);
}
