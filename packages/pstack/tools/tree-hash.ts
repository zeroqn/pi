/**
 * One definition of "the tree", used by the drift test, the sync tool and nothing else.
 *
 * The upstream checkout is not a git repository, so there is no commit to name; a hash of every file's
 * path and content is what stands in for one. It is computed over `skills/` only: our own files
 * (`ours/`, `index.ts`, `upstream.json`) are outside the invariant.
 *
 * The walk is sorted, so the hash does not depend on directory order, and each line is
 * `<relpath>\0<sha256(content)>\n` before the whole listing is hashed once.
 */
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, sep } from "node:path";

export type TreeStamp = { treeSha256: string; fileCount: number };

function files(root: string, prefix = ""): string[] {
	const out: string[] = [];
	for (const entry of readdirSync(join(root, prefix), { withFileTypes: true })) {
		const rel = prefix === "" ? entry.name : `${prefix}/${entry.name}`;
		if (entry.isDirectory()) {
			out.push(...files(root, rel));
			continue;
		}
		if (entry.isFile()) out.push(rel);
	}
	return out;
}

/** Every `<relpath>` and the sha256 of its bytes, sorted by path. */
export function treeListing(root: string): Map<string, string> {
	const listing = new Map<string, string>();
	for (const rel of files(root).sort()) {
		const full = join(root, rel);
		if (!statSync(full).isFile()) continue;
		listing.set(rel.split(sep).join("/"), createHash("sha256").update(readFileSync(full)).digest("hex"));
	}
	return listing;
}

/** The stamp of one tree: its hash and how many files it holds. */
export function treeStamp(root: string): TreeStamp {
	const listing = treeListing(root);
	const hash = createHash("sha256");
	for (const [rel, sha] of listing) hash.update(`${rel}\0${sha}\n`);
	return { treeSha256: hash.digest("hex"), fileCount: listing.size };
}

/** Paths that differ between two listings, as `+ added`, `- removed`, `~ changed`. */
export function differences(from: Map<string, string>, to: Map<string, string>): string[] {
	const out: string[] = [];
	for (const [rel, sha] of to) {
		const before = from.get(rel);
		if (before === undefined) out.push(`+ ${rel}`);
		else if (before !== sha) out.push(`~ ${rel}`);
	}
	for (const rel of from.keys()) if (!to.has(rel)) out.push(`- ${rel}`);
	return out.sort();
}

if (process.argv[1] !== undefined && import.meta.url === `file://${process.argv[1]}`) {
	const target = process.argv[2];
	if (!target) {
		console.error("usage: bun tools/tree-hash.ts <dir>");
		process.exit(2);
	}
	console.log(JSON.stringify(treeStamp(target)));
}
