/**
 * The sync: copy `$PSTACK_UPSTREAM/skills` over `skills/`, and stamp what was copied.
 *
 * The route is a re-synced copy (map ticket *How a pstack bump lands*), because nothing of ours lives
 * inside `skills/`: every file we own is outside it, so the copy has no delta to re-apply.
 *
 * It refuses before it overwrites. A destination that no longer matches the stamp is a hand edit to
 * upstream text, and silently replacing it would lose the edit with no record. The refusal prints the
 * differing paths, which is also the review a bump produces when the destination is clean but upstream
 * has moved.
 */
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { differences, treeListing, treeStamp } from "./tree-hash.ts";

export type Stamp = {
	repo: string;
	path: string;
	version: string;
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

/** The upstream version, read from the plugin manifest beside the skills tree. */
export function upstreamVersion(dir: string): string | undefined {
	try {
		const parsed: unknown = JSON.parse(readFileSync(join(dir, "plugin.json"), "utf8"));
		const version = (parsed as { version?: unknown }).version;
		return typeof version === "string" ? version : undefined;
	} catch {
		return undefined;
	}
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
	const source = join(input.upstream, "skills");
	if (!existsSync(source)) return { ok: false, message: `no skills tree at ${source}` };
	if (!existsSync(skills)) return { ok: false, message: `no skills tree at ${skills}` };

	const stamp = readStamp(stampFile);
	if (!stamp) return { ok: false, message: `no usable stamp at ${stampFile}` };

	const version = upstreamVersion(input.upstream);
	if (version === undefined) return { ok: false, message: `no version in ${join(input.upstream, "plugin.json")}` };

	const before = treeStamp(skills);
	if (before.treeSha256 !== stamp.treeSha256) {
		return {
			ok: false,
			message:
				`${skills} differs from its stamp, so a sync would overwrite a hand edit. ` +
				`Restore it (\`git checkout -- packages/pstack/skills\`) or move the change into ours/ first.`,
			differences: differences(treeListing(skills), treeListing(source)),
		};
	}

	const incoming = treeStamp(source);
	if (incoming.treeSha256 === stamp.treeSha256) {
		return { ok: true, message: `already at ${stamp.version}; ${incoming.fileCount} files unchanged` };
	}
	if (input.dryRun === true) {
		return {
			ok: true,
			message: `would sync ${stamp.version} -> ${version} (${incoming.fileCount} files)`,
			differences: differences(treeListing(skills), treeListing(source)),
		};
	}

	rmSync(skills, { recursive: true, force: true });
	cpSync(source, skills, { recursive: true });
	const after = treeStamp(skills);
	const next: Stamp = {
		repo: stamp.repo,
		path: stamp.path,
		version,
		treeSha256: after.treeSha256,
		fileCount: after.fileCount,
		syncedAt: input.today ?? new Date().toISOString().slice(0, 10),
	};
	writeFileSync(stampFile, `${JSON.stringify(next, null, "\t")}\n`, "utf8");
	return {
		ok: true,
		message: `synced ${stamp.version} -> ${version}; ${after.fileCount} files`,
		differences: differences(treeListing(source), treeListing(skills)),
	};
}

if (process.argv[1] !== undefined && import.meta.url === `file://${process.argv[1]}`) {
	const args = process.argv.slice(2);
	const dryRun = args.includes("--dry-run");
	const index = args.indexOf("--upstream");
	const root = packageRoot(resolve(".", new URL(".", import.meta.url).pathname));
	const upstream =
		index >= 0 ? resolve(args[index + 1] ?? "") : resolve(root, "../../../pstack/plugins/pstack");
	const result = sync({ packageRoot: root, upstream, dryRun });
	console.log(result.ok ? result.message : `refused: ${result.message}`);
	for (const line of result.differences ?? []) console.log(`  ${line}`);
	process.exit(result.ok ? 0 : 1);
}
