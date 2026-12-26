import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const root = resolve(new URL("..", import.meta.url).pathname);
const script = join(root, "ours/scratch-cleanup/scripts/scratch-audit.sh");
chmodSync(script, 0o755);

const tempDirs: string[] = [];
afterEach(() => {
	for (const dir of tempDirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

function makeRepo(): string {
	const dir = mkdtempSync(join(tmpdir(), "matt-scratch-audit-"));
	tempDirs.push(dir);
	Bun.spawnSync(["git", "init", "--quiet", dir]);
	return dir;
}

function writeFile(repo: string, rel: string, body: string, ageDays = 0): void {
	const path = join(repo, rel);
	mkdirSync(dirname(path), { recursive: true });
	writeFileSync(path, body);
	if (ageDays > 0) {
		const t = new Date(Date.now() - ageDays * 86400 * 1000);
		utimesSync(path, t, t);
	}
}

function touchDirAged(repo: string, rel: string, ageDays: number): void {
	// Directory mtime changes when files are added; backdate after populating.
	const t = new Date(Date.now() - ageDays * 86400 * 1000);
	const path = join(repo, rel);
	utimesSync(path, t, t);
	// Directories with files take the newest file mtime in the audit.
	const entries = Bun.spawnSync(["find", path, "-type", "f"]).stdout.toString().trim().split("\n").filter(Boolean);
	for (const f of entries) utimesSync(f, t, t);
}

function audit(repo: string, extraArgs: string[] = []): Record<string, string[]> {
	const res = Bun.spawnSync(["bash", script, ...extraArgs, repo]);
	expect(res.exitCode).toBe(0);
	const rows: Record<string, string[]> = {};
	for (const line of res.stdout.toString().split("\n")) {
		if (!line || line.startsWith("#") || line.startsWith("SIZE\t")) continue;
		const cols = line.split("\t");
		rows[cols[6]] = cols.slice(0, 6);
	}
	return rows;
}

describe("scratch-audit.sh", () => {
	test("classifies loose, tracker, map, worktree, and referenced rows and deletes nothing", () => {
		const repo = makeRepo();
		writeFile(repo, ".scratch/loose-old/out.log", "x".repeat(2048), 30);
		touchDirAged(repo, ".scratch/loose-old", 30);

		writeFile(repo, ".scratch/loose-recent/run.log", "fresh", 0);

		writeFile(repo, ".scratch/referenced/readme.txt", "evidence", 20);
		writeFile(repo, "README.md", "see .scratch/referenced/readme.txt", 0);
		Bun.spawnSync(["git", "-C", repo, "add", "README.md"]);

		writeFile(repo, ".scratch/map-open/map.md", "# Map\n", 20);
		writeFile(repo, ".scratch/map-open/acceptance.md", "# Acceptance\n", 20);
		writeFile(repo, ".scratch/map-open/issues/01-a.md", "Status: resolved\n", 20);
		writeFile(repo, ".scratch/map-open/issues/02-b.md", "Status: claimed\n", 20);

		writeFile(repo, ".scratch/map-done/map.md", "# Map\n", 20);
		writeFile(repo, ".scratch/map-done/issues/01-a.md", "**Status: resolved** (2026-01-01)\n", 20);

		writeFile(repo, ".scratch/spec-only/spec.md", "# Spec\n", 20);
		writeFile(repo, ".scratch/issues-triage/issues/01-a.md", "Status: wontfix\n", 20);
		writeFile(repo, ".scratch/issues-triage/issues/02-b.md", "Status: needs-triage\n", 20);

		mkdirSync(join(repo, ".scratch/nested-wt/.git"), { recursive: true });

		const rows = audit(repo);
		expect(rows[".scratch/loose-old"]?.[5]).toBe("safe");
		expect(rows[".scratch/loose-recent"]?.[5]).toBe("hold-recent");
		expect(rows[".scratch/referenced"]?.[5]).toBe("review-refs");
		expect(rows[".scratch/referenced"]?.[4]).toBe("1");
		expect(rows[".scratch/map-open"]?.[3]).toBe("1/2");
		expect(rows[".scratch/map-open"]?.[5]).toBe("hold-open");
		expect(rows[".scratch/map-done"]?.[2]).toBe("map");
		expect(rows[".scratch/map-done"]?.[3]).toBe("0/1");
		expect(rows[".scratch/map-done"]?.[5]).toBe("review-tracker");
		expect(rows[".scratch/spec-only"]?.[5]).toBe("review-tracker");
		expect(rows[".scratch/issues-triage"]?.[3]).toBe("1/2");
		expect(rows[".scratch/issues-triage"]?.[5]).toBe("hold-open");
		expect(rows[".scratch/nested-wt"]?.[5]).toBe("hold-worktree");

		// Read-only: every fixture entry still exists.
		for (const key of Object.keys(rows)) expect(existsSync(join(repo, key))).toBe(true);
	});

	test("handles a repo with no .scratch directory and rejects bad flags", () => {
		const repo = makeRepo();
		const res = Bun.spawnSync(["bash", script, repo]);
		expect(res.exitCode).toBe(0);
		expect(res.stderr.toString()).toContain("no .scratch/");

		const bad = Bun.spawnSync(["bash", script, "--days", "abc", repo]);
		expect(bad.exitCode).toBe(2);
	});
});
