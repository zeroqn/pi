/**
 * Byte-identity of `skills/`, checked two ways.
 *
 * The first check needs nothing but this repository: the committed tree against the stamp. It catches a
 * hand edit anywhere in the 605 files, which is the invariant ticket *Pristine upstream text or
 * in-place patches* rests on.
 *
 * The second needs the upstream checkout and therefore **skips loudly** without it. An installed
 * checkout has no `./pstack`, and a red test there would be noise on every machine that is not the
 * maintainer's — but the reason must be visible, so the skip prints one line.
 */
import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { differences, treeListing, treeStamp } from "../tools/tree-hash.ts";

const root = resolve(new URL("..", import.meta.url).pathname);
const skills = join(root, "skills");
const stampPath = join(root, "upstream.json");
const stamp = JSON.parse(readFileSync(stampPath, "utf8")) as {
	version: string;
	treeSha256: string;
	fileCount: number;
};

const upstream = process.env.PSTACK_UPSTREAM ?? resolve(root, "../../../pstack/plugins/pstack");
const upstreamSkills = join(upstream, "skills");
const haveUpstream = existsSync(upstreamSkills);

if (!haveUpstream) {
	console.warn(
		`no-drift: skipping the upstream comparison — no checkout at ${upstreamSkills}. ` +
			"Set PSTACK_UPSTREAM to the upstream plugin directory to check it.",
	);
}

describe("the committed skills tree", () => {
	test("matches the stamp it was synced from", () => {
		const now = treeStamp(skills);
		expect(now.fileCount).toBe(stamp.fileCount);
		expect(now.treeSha256).toBe(stamp.treeSha256);
	});

	test("has sixty skill directories", () => {
		const names = [...treeListing(skills).keys()]
			.filter((path) => path.endsWith("/SKILL.md"))
			.map((path) => path.slice(0, -"/SKILL.md".length));
		expect(names.length).toBe(60);
	});

	test("carries upstream's version in the stamp", () => {
		expect(stamp.version).toBe("0.15.51");
	});
});

test.skipIf(!haveUpstream)("skills/ is byte-identical to the upstream checkout", () => {
	const here = treeListing(skills);
	const there = treeListing(upstreamSkills);
	const delta = differences(there, here);
	expect(delta).toEqual([]);
	expect(treeStamp(skills).treeSha256).toBe(treeStamp(upstreamSkills).treeSha256);
});
