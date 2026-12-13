/**
 * Byte-identity of `skills/`, checked two ways.
 *
 * The first check needs nothing but this repository: the committed tree against the stamp. It catches a
 * hand edit in any of the 81 files, which is the invariant that lets a bump be a copy.
 *
 * The second needs the upstream checkout and therefore **skips loudly** without it.
 */
import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { CATEGORIES } from "../tools/sync.ts";
import { differences, treeListing, treeStamp } from "../tools/tree-hash.ts";

const root = resolve(new URL("..", import.meta.url).pathname);
const skills = join(root, "skills");
const stampPath = join(root, "upstream.json");
const stamp = JSON.parse(readFileSync(stampPath, "utf8")) as {
	version: string;
	commit: string;
	treeSha256: string;
	fileCount: number;
};

const upstream = process.env.MATT_SKILLS_UPSTREAM ?? resolve(root, "../../../matt");
const haveUpstream = CATEGORIES.every((category) => existsSync(join(upstream, "skills", category)));

if (!haveUpstream) {
	console.warn(
		`no-drift: skipping the upstream comparison — no checkout at ${join(upstream, "skills")}. ` +
			"Set MATT_SKILLS_UPSTREAM to a clone of https://github.com/mattpocock/skills to check it.",
	);
}

describe("the committed skills tree", () => {
	test("matches the stamp it was synced from", () => {
		const now = treeStamp(skills);
		expect(now.fileCount).toBe(stamp.fileCount);
		expect(now.treeSha256).toBe(stamp.treeSha256);
	});

	test("holds the twenty-seven skills of the two carried categories", () => {
		const names = [...treeListing(skills).keys()]
			.filter((path) => path.endsWith("/SKILL.md"))
			.map((path) => path.slice(0, -"/SKILL.md".length));
		expect(names.length).toBe(27);
	});

	test("carries upstream's version and commit in the stamp", () => {
		expect(stamp.version).toBe("1.3.2");
		expect(stamp.commit).toBe("d1478fcb140db0b93c0c8df17bcfd311844749d0");
	});
});

test.skipIf(!haveUpstream)("skills/ is byte-identical to the upstream checkout", () => {
	const here = treeListing(skills);
	const there = new Map<string, string>();
	for (const category of CATEGORIES) {
		for (const [rel, sha] of treeListing(join(upstream, "skills", category)) as Map<string, string>) {
			there.set(`${category}/${rel}`, sha);
		}
	}
	expect(differences(there, here)).toEqual([]);
});
