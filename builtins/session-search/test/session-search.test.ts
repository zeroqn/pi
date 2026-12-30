import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

import sessionSearch, {
	SEARCH_SECTION,
	SEARCH_SLOT_KEY,
	isSessionContext,
	sessionSearchPublication,
} from "../index.ts";
import {
	agentDirFor,
	encodeCwd,
	runSearch,
	type RgResult,
	type SearchDeps,
} from "../src/core.ts";

let baseTmp = "";
let agentDir = "";
let sessionsRoot = "";
let cwd = "";
let lossySibling = "";
let otherCwd = "";
let sessionNew = "";
let sessionOld = "";
let sessionCurrent = "";
let sessionLossy = "";
let sessionOther = "";
let readFilePath = "";
let outsideFile = "";
let nonSessionFile = "";
let scratchDecoyPath = "";
let topScratchPath = "";
let fakeCtx: any = {};

function iso(offsetMs: number): string {
	return new Date(Date.now() + offsetMs).toISOString();
}

function writeJsonl(path: string, objects: unknown[]): void {
	mkdirSync(dirname(path), { recursive: true });
	writeFileSync(path, objects.map((object) => JSON.stringify(object)).join("\n") + "\n");
}

function makeHeader(id: string, headerCwd: string) {
	return { type: "session", version: 3, id, timestamp: iso(-3 * 86400_000), cwd: resolve(headerCwd) };
}

function setMtime(path: string, when: Date): void {
	utimesSync(path, when, when);
}

function textOf(result: { content: Array<{ type: string; text: string }> }): string {
	return result.content.map((part) => part.text).join("\n");
}

function makeDeps(spawnRg?: SearchDeps["spawnRg"]): { deps: SearchDeps; calls: string[][] } {
	const calls: string[][] = [];
	const fallbackRg = async (args: string[]): Promise<RgResult> => {
		calls.push(args);
		const separator = args.indexOf("--");
		const files = separator >= 0 ? args.slice(separator + 1) : [];
		return { code: 0, stdout: files.join("\n") + (files.length ? "\n" : ""), stderr: "", enoent: false };
	};
	return {
		deps: {
			env: { ...process.env, PI_CODING_AGENT_DIR: agentDir },
			now: () => Date.now(),
			spawnRg: spawnRg ?? fallbackRg,
		},
		calls,
	};
}

function rawRgFilter(): SearchDeps["spawnRg"] {
	return async (args: string[]): Promise<RgResult> => {
		const separator = args.indexOf("--");
		const files = separator >= 0 ? args.slice(separator + 1) : [];
		const fixed = args.includes("-F");
		const patterns: string[] = [];
		for (let i = 0; i < args.length - 1; i++) {
			if (args[i] === "-e") patterns.push(args[i + 1]);
		}
		const matched: string[] = [];
		for (const file of files) {
			let raw = "";
			try {
				raw = readFileSync(file, "utf8");
			} catch {
				continue;
			}
			const hit = patterns.some((pattern) => {
				if (fixed) return raw.toLowerCase().includes(pattern.toLowerCase());
				try {
					return new RegExp(pattern, "i").test(raw);
				} catch {
					return false;
				}
			});
			if (hit) matched.push(file);
		}
		return {
			code: matched.length > 0 ? 0 : 1,
			stdout: matched.join("\n") + (matched.length ? "\n" : ""),
			stderr: "",
			enoent: false,
		};
	};
}

function makeIsolatedAgent(name: string) {
	const root = join(baseTmp, name);
	const agent = join(root, "agent");
	const sessions = join(agent, "sessions");
	const work = join(root, "work");
	const dir = join(sessions, encodeCwd(work));
	mkdirSync(dir, { recursive: true });
	const deps = (spawnRg?: SearchDeps["spawnRg"]): SearchDeps => ({
		env: { ...process.env, PI_CODING_AGENT_DIR: agent },
		now: () => Date.now(),
		spawnRg: spawnRg ?? rawRgFilter(),
	});
	const ctx = (cwdOverride = work, file: string | null = null) => ({
		cwd: cwdOverride,
		sessionManager: {
			getSessionId: () => `calling-${name}`,
			getSessionFile: () => file,
			getBranch: () => [],
		},
	});
	return { root, agent, sessions, work, dir, deps, ctx };
}

function messageRow(id: string, text: string, parentId: string | null, timestamp: string, role = "user") {
	return {
		type: "message",
		id,
		parentId,
		timestamp,
		message: { role, content: [{ type: "text", text }] },
	};
}

beforeAll(() => {
	baseTmp = mkdtempSync(join(tmpdir(), "pi-session-search-test-"));
	agentDir = join(baseTmp, "agent");
	sessionsRoot = join(agentDir, "sessions");
	cwd = join(baseTmp, "work", "foo-bar");
	lossySibling = join(baseTmp, "work", "foo", "bar");
	otherCwd = join(baseTmp, "work", "other");
	for (const dir of [cwd, lossySibling, otherCwd, sessionsRoot]) mkdirSync(dir, { recursive: true });
	const dirForCwd = join(sessionsRoot, encodeCwd(cwd));
	const dirForOther = join(sessionsRoot, encodeCwd(otherCwd));
	mkdirSync(dirForCwd, { recursive: true });
	mkdirSync(dirForOther, { recursive: true });

	sessionNew = join(dirForCwd, "session-new.jsonl");
	sessionOld = join(dirForCwd, "session-old.jsonl");
	sessionCurrent = join(dirForCwd, "session-current.jsonl");
	sessionLossy = join(dirForCwd, "session-lossy.jsonl");
	sessionOther = join(dirForOther, "session-other.jsonl");
	const sessionNoHeader = join(dirForCwd, "not-a-session.jsonl");
	const journalSidecar = join(dirForCwd, "session-new.jsonl.rlm-journal.jsonl");
	const scratchDecoy = join(dirForCwd, "session-new.jsonl.scratch", "decoy.jsonl");

	const bigToolDump = "TOOLDUMPSECRET-" + "x".repeat(5000);
	const newEntries = [
		{
			type: "message",
			id: "u1",
			parentId: null,
			timestamp: iso(-3 * 86400_000 + 1000),
			message: { role: "user", content: [{ type: "text", text: "user mentions NEEDLE-USER alpha" }] },
		},
		{
			type: "message",
			id: "a1",
			parentId: "u1",
			timestamp: iso(-3 * 86400_000 + 2000),
			message: {
				role: "assistant",
				content: [
					{ type: "thinking", thinking: "thinking mentions NEEDLE-THINKING inside part.thinking" },
					{ type: "text", text: "assistant says NEEDLE-ASSIST with case Insensitive Needle-Case" },
					{ type: "toolCall", id: "tc1", name: "bash", arguments: { command: "echo NEEDLE-TOOLCALL" } },
				],
			},
		},
		{
			type: "message",
			id: "t1",
			parentId: "a1",
			timestamp: iso(-3 * 86400_000 + 3000),
			message: {
				role: "toolResult",
				toolCallId: "tc1",
				content: [{ type: "text", text: `tool result NEEDLE-TOOLRESULT ${bigToolDump}` }],
			},
		},
		{
			type: "message",
			id: "u2",
			parentId: "t1",
			timestamp: iso(-3 * 86400_000 + 4000),
			message: { role: "user", content: "line one NEEDLE-SPLIT\nacross newline tail" },
		},
		{
			type: "message",
			id: "a2",
			parentId: "u2",
			timestamp: iso(-3 * 86400_000 + 5000),
			message: { role: "assistant", content: [{ type: "text", text: "final assistant message NEEDLE-FINAL" }] },
		},
	];
	writeJsonl(sessionNew, [makeHeader("sess-new-111", cwd), ...newEntries]);
	setMtime(sessionNew, new Date(Date.now() - 3 * 86400_000));

	writeJsonl(sessionOld, [
		makeHeader("sess-old-222", cwd),
		{ type: "message", id: "old1", parentId: null, timestamp: iso(-12 * 86400_000), message: { role: "user", content: "older NEEDLE-OLD" } },
	]);
	setMtime(sessionOld, new Date(Date.now() - 12 * 86400_000));

	writeJsonl(sessionCurrent, [
		makeHeader("sess-current-333", cwd),
		{ type: "message", id: "cur1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "calling session NEEDLE-CURRENT" } },
	]);
	writeJsonl(sessionLossy, [
		makeHeader("sess-lossy-444", lossySibling),
		{ type: "message", id: "l1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "lossy sibling NEEDLE-LOSSY" } },
	]);
	writeJsonl(sessionOther, [
		makeHeader("sess-other-555", otherCwd),
		{ type: "message", id: "o1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "other cwd NEEDLE-OTHER" } },
	]);
	writeJsonl(sessionNoHeader, [
		{ type: "not-a-session", id: "nh1" },
		{ type: "message", id: "nh2", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "no header NEEDLE-NOSESSION" } },
	]);
	writeJsonl(journalSidecar, [
		makeHeader("sess-journal-666", cwd),
		{ type: "message", id: "j1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "journal NEEDLE-JOURNAL" } },
	]);
	setMtime(journalSidecar, new Date(Date.now() - 12 * 86400_000));
	writeJsonl(scratchDecoy, [
		makeHeader("sess-scratch-777", cwd),
		{ type: "message", id: "s1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "scratch NEEDLE-SCRATCH" } },
	]);
	scratchDecoyPath = scratchDecoy;
	topScratchPath = join(sessionsRoot, "other.jsonl.scratch", "decoy.jsonl");
	writeJsonl(topScratchPath, [
		makeHeader("sess-top-scratch", cwd),
		{ type: "message", id: "ts1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "top scratch NEEDLE-TOP-SCRATCH" } },
	]);
	writeJsonl(join(sessionsRoot, "junk.jsonl"), [
		makeHeader("sess-junk-dir", cwd),
		{ type: "message", id: "jd1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "junk file NEEDLE-JUNK-DIR" } },
	]);
	writeJsonl(join(dirForCwd, "decoy-header.jsonl"), [
		{ type: "not-a-session", id: "sess-not-session-cwd", cwd: resolve(cwd), timestamp: iso(-1000) },
		{ type: "message", id: "dh1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "header decoy NEEDLE-NOSESSION-CWD" } },
	]);

	const literalFile = join(dirForCwd, "session-literal.jsonl");
	writeJsonl(literalFile, [
		makeHeader("sess-literal-999", cwd),
		{
			type: "message",
			id: "lit1",
			parentId: null,
			timestamp: iso(-2 * 86400_000),
			message: { role: "user", content: "literal regex chars NEBULA-[0-9]{3} and NEEDLE-(ASSIST|FINAL) here" },
		},
	]);
	const manyEntries: any[] = [makeHeader("sess-many-888", cwd)];
	let prevMany: string | null = null;
	const manyBase = Date.parse("2026-12-20T00:00:00.000Z");
	for (let i = 0; i < 55; i++) {
		const id = `many_${i}`;
		manyEntries.push({
			type: "message",
			id,
			parentId: prevMany,
			timestamp: new Date(manyBase + i * 1000).toISOString(),
			message: { role: "user", content: [{ type: "text", text: `MANYHIT_TOKEN item ${i}` }] },
		});
		prevMany = id;
	}
	writeJsonl(join(dirForCwd, "session-many.jsonl"), manyEntries);
	writeJsonl(join(dirForCwd, "dup-a.jsonl"), [
		makeHeader("sess-dup-a", cwd),
		{ type: "message", id: "dup-cross-1", parentId: null, timestamp: iso(-3600_000), message: { role: "user", content: "cross file duplicate CROSSDUP_TOKEN" } },
	]);
	writeJsonl(join(dirForCwd, "dup-b.jsonl"), [
		makeHeader("sess-dup-b", cwd),
		{ type: "message", id: "dup-cross-1", parentId: null, timestamp: iso(-3500_000), message: { role: "user", content: "cross file duplicate CROSSDUP_TOKEN" } },
	]);

	// Read branch fixture: newest child written earlier on disk than older siblings.
	const readTs = (i: number) => new Date(Date.parse("2026-12-23T08:00:00.000Z") + i * 1000).toISOString();
	const readRows: any[] = [makeHeader("sess_read_branch_tree", cwd)];
	let prevRead: string | null = null;
	const chainIds = ["rm0", "rm1", "rm2", "rm_t3", "rm4", "rm5"];
	const chainRoles = ["user", "assistant", "user", "toolResult", "assistant", "user"];
	const chainTexts = [
		"R0_USER_MARKER",
		"R1_ASSIST_MARKER",
		"R2_USER_MARKER",
		"RAW_TOOL_BLOB_ZQX " + "Q".repeat(6000),
		"R4_ASSIST_MARKER",
		"R5_USER_MARKER",
	];
	for (let i = 0; i < chainIds.length; i++) {
		const id = chainIds[i];
		readRows.push({
			type: "message",
			id,
			parentId: prevRead,
			timestamp: readTs(i),
			message: { role: chainRoles[i], content: [{ type: "text", text: chainTexts[i] }] },
		});
		prevRead = id;
		if (id === "rm2") {
			readRows.push({
				type: "custom",
				customType: "meta-note",
				id: "rc_side",
				parentId: "rm2",
				timestamp: readTs(2.5),
				data: { note: "custom side entry" },
			});
		}
	}
	readRows.push(
		{ type: "message", id: "rm6_latest", parentId: "rm5", timestamp: readTs(6.5), message: { role: "assistant", content: [{ type: "text", text: "R_ALT_BRANCH_MARKER" }] } },
		{ type: "message", id: "rm6_older", parentId: "rm5", timestamp: readTs(5.5), message: { role: "assistant", content: [{ type: "text", text: "R_OLD_BRANCH_MARKER" }] } },
		{ type: "message", id: "rm6_mid", parentId: "rm5", timestamp: readTs(6.0), message: { role: "assistant", content: [{ type: "text", text: "R_MID_BRANCH_MARKER" }] } },
	);
	readFilePath = join(dirForCwd, "read-branch.jsonl");
	writeFileSync(readFilePath, readRows.map((row) => JSON.stringify(row)).join("\n") + "\n");
	setMtime(readFilePath, new Date(Date.now() - 3600_000));
	writeFileSync(readFilePath + ".rlm-journal.jsonl", readFileSync(readFilePath, "utf8"));

	// Long chain with a partial trailing JSON line.
	const longBase = Date.parse("2026-12-22T00:00:00.000Z");
	const longRows: any[] = [makeHeader("sess_long_chain", cwd)];
	let prevLong: string | null = null;
	for (let i = 0; i < 70; i++) {
		const id = `lm${i}`;
		longRows.push({
			type: "message",
			id,
			parentId: prevLong,
			timestamp: new Date(longBase + i * 1000).toISOString(),
			message: { role: i % 2 === 0 ? "user" : "assistant", content: [{ type: "text", text: `LONG_M${i} body` }] },
		});
		prevLong = id;
	}
	const longFile = join(dirForCwd, "read-long.jsonl");
	writeFileSync(longFile, longRows.map((row) => JSON.stringify(row)).join("\n") + "\n" + '{"type":"message","id":"partial_tail"');
	setMtime(longFile, new Date(Date.now() - 1800_000));

	const truncRows: any[] = [makeHeader("sess_read_truncate", cwd)];
	truncRows.push({ type: "message", id: "tr0", parentId: null, timestamp: iso(-4 * 86400_000 + 1000), message: { role: "user", content: [{ type: "text", text: "TRUNC_START" }] } });
	truncRows.push({
		type: "message",
		id: "tr1",
		parentId: "tr0",
		timestamp: iso(-4 * 86400_000 + 2000),
		message: { role: "user", content: [{ type: "text", text: "LONGUSER_START_" + "Z".repeat(3000) + "_LONGUSER_TAIL" }] },
	});
	truncRows.push({ type: "message", id: "tr2", parentId: "tr1", timestamp: iso(-4 * 86400_000 + 3000), message: { role: "assistant", content: [{ type: "text", text: "TRUNC_END" }] } });
	writeJsonl(join(dirForCwd, "read-truncate.jsonl"), truncRows);

	const capRows: any[] = [makeHeader("sess_read_cap", cwd)];
	let prevCap: string | null = null;
	for (let i = 0; i < 25; i++) {
		const id = `cap${i}`;
		capRows.push({
			type: "message",
			id,
			parentId: prevCap,
			timestamp: new Date(Date.parse("2026-12-21T00:00:00.000Z") + i * 1000).toISOString(),
			message: { role: i % 2 === 0 ? "user" : "assistant", content: [{ type: "text", text: `CAP_M${i}_` + "C".repeat(1800) }] },
		});
		prevCap = id;
	}
	writeJsonl(join(dirForCwd, "read-cap.jsonl"), capRows);

	writeJsonl(join(dirForCwd, "ambig-a.jsonl"), [
		makeHeader("sess_ambiguous_dup", cwd),
		{ type: "message", id: "amb1", parentId: null, timestamp: iso(-2000), message: { role: "user", content: "ambig a" } },
	]);
	writeJsonl(join(dirForOther, "ambig-b.jsonl"), [
		makeHeader("sess_ambiguous_dup", otherCwd),
		{ type: "message", id: "amb2", parentId: null, timestamp: iso(-2000), message: { role: "user", content: "ambig b" } },
	]);

	const outsideDir = join(baseTmp, "outside-sessions");
	mkdirSync(outsideDir, { recursive: true });
	outsideFile = join(outsideDir, "outside-valid.jsonl");
	writeJsonl(outsideFile, [
		makeHeader("sess_outside_evil", cwd),
		{ type: "message", id: "out_m1", parentId: null, timestamp: iso(-1000), message: { role: "user", content: "outside content" } },
	]);
	nonSessionFile = join(dirForCwd, "plain-log.jsonl");
	writeJsonl(nonSessionFile, [{ type: "not-session", id: "x" }]);

	fakeCtx = {
		cwd,
		sessionManager: {
			getSessionId: () => "sess-current-333",
			getSessionFile: () => sessionCurrent,
			getBranch: () => [],
		},
	};
});

afterAll(() => {
	if (baseTmp) rmSync(baseTmp, { recursive: true, force: true });
});

describe("session-search extension wiring and prompt section", () => {
	test("module load publishes one owner and the factory registers a matching native tool", async () => {
		const slot = (globalThis as any)[Symbol.for("pi-tool-bridge:owners")] as Map<string, any>;
		expect(slot instanceof Map).toBe(true);
		const pub = slot.get(SEARCH_SLOT_KEY);
		expect(pub).toBe(sessionSearchPublication);
		expect(pub.owner).toBe("session-search");
		expect(pub.apiVersion).toBe(1);
		expect(isSessionContext(fakeCtx)).toBe(true);
		expect(isSessionContext({})).toBe(false);
		const entry = pub.catalogue(fakeCtx)[0];
		expect(entry.name).toBe("session_search");
		expect(entry.description.length).toBeGreaterThan(0);
		expect(entry.snippet.length).toBeGreaterThan(0);
		for (const key of ["query", "session", "entry_id", "mode", "days", "cwd", "limit", "include_tools", "regex", "before", "after"]) {
			expect(entry.parameters.properties[key]).toBeTruthy();
		}
		expect(entry.parameters.additionalProperties).toBe(false);
		expect(pub.catalogue({})).toEqual([]);

		const handlers: Record<string, Function[]> = {};
		const tools: Array<Record<string, any>> = [];
		const harness = {
			on: (event: string, handler: Function) => {
				(handlers[event] ??= []).push(handler);
			},
			registerTool: (tool: Record<string, any>) => {
				tools.push(tool);
			},
		};
		sessionSearch(harness as any);
		const tool = tools.find((candidate) => candidate.name === "session_search");
		expect(tool).toBeTruthy();
		expect(tool!.description).toBe(entry.description);
		expect(tool!.promptSnippet).toBe(entry.snippet);
		expect(tool!.parameters).toEqual(entry.parameters);
		expect((handlers.before_agent_start ?? []).length).toBeGreaterThan(0);
		const sections: Record<string, unknown> = { keep_me: "KEEP" };
		for (const handler of handlers.before_agent_start) {
			expect(await handler({ systemPrompt: "BASE", systemPromptOptions: { sections } }, fakeCtx)).toBeUndefined();
		}
		expect(sections.keep_me).toBe("KEEP");
		expect(sections["session-search"]).toBe(SEARCH_SECTION);
		const promptText = [sections["session-search"], entry.description, entry.snippet, (tool!.promptGuidelines ?? []).join(" ")].join("\n");
		expect(promptText).toContain("session_search");
		expect(promptText).toMatch(/\bread\b/);
		expect(promptText).toContain("mode");
		expect(promptText).toContain("entry_id");
		expect(SEARCH_SECTION).toContain("native");
		expect(promptText).toMatch(/native/i);
	});
});

describe("session_search search mode", () => {
	test("default scope finds the fixture session and emits the hit format and expand footer", async () => {
		const { deps } = makeDeps();
		const result = await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps);
		expect(result.isError).toBe(false);
		const text = textOf(result);
		expect(text).toContain("sess-new-111");
		expect(text).toContain("(entry u1)");
		expect(text).toMatch(/\[202\d-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z\]/);
		expect(text).toContain(`file: ${resolve(sessionNew)}`);
		expect(text).toContain("NEEDLE-USER");
		expect(text).toContain('Expand with: await tool("session_search", mode="read", session="sess-new-111", entry_id="u1")');
		expect(text).not.toContain("sess-old-222");
		expect(text).not.toContain("sess-other-555");
		expect(text).not.toContain("sess-lossy-444");
		expect(text).not.toContain("sess-current-333");
	});

	test("publication execute and runSearch agree", async () => {
		const { deps } = makeDeps();
		const previousAgentDir = process.env.PI_CODING_AGENT_DIR;
		process.env.PI_CODING_AGENT_DIR = agentDir;
		try {
			const direct = await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps);
			const publication = await sessionSearchPublication.execute("session_search", { query: "NEEDLE-USER" }, fakeCtx);
			expect(textOf(publication)).toBe(textOf(direct));
			expect(publication.isError).toBe(false);
		} finally {
			if (previousAgentDir === undefined) delete process.env.PI_CODING_AGENT_DIR;
			else process.env.PI_CODING_AGENT_DIR = previousAgentDir;
		}
	});

	test("excludes the calling session, other cwds, lossy header siblings, sidecars, scratch and non-sessions", async () => {
		const { deps } = makeDeps();
		for (const query of ["NEEDLE-CURRENT", "NEEDLE-OTHER", "NEEDLE-LOSSY", "NEEDLE-JOURNAL", "NEEDLE-SCRATCH", "NEEDLE-NOSESSION"]) {
			const result = await runSearch({ query, days: 0 }, fakeCtx, deps);
			const text = textOf(result);
			expect(result.isError).toBe(false);
			expect(text).toMatch(/0\s+hits/i);
			expect(text).toMatch(/days/i);
			expect(text).toMatch(/cwd/i);
			expect(text).toMatch(/excluded|current session/i);
			expect(text).not.toContain(query);
			expect(text).not.toContain("sess-current-333");
			expect(text).not.toContain("sess-other-555");
			expect(text).not.toContain("sess-lossy-444");
			expect(text).not.toContain("sess-journal-666");
			expect(text).not.toContain("sess-scratch-777");
			expect(text).not.toContain("not-a-session");
		}
	});

	test("cwd all searches every workspace directory, and the days window filters by mtime", async () => {
		const { deps } = makeDeps();
		expect(textOf(await runSearch({ query: "NEEDLE-OTHER", cwd: "all" }, fakeCtx, deps))).toContain("sess-other-555");
		expect(textOf(await runSearch({ query: "NEEDLE-LOSSY", cwd: "all" }, fakeCtx, deps))).toContain("sess-lossy-444");
		expect(textOf(await runSearch({ query: "NEEDLE-OLD" }, fakeCtx, deps))).not.toContain("sess-old-222");
		expect(textOf(await runSearch({ query: "NEEDLE-OLD", days: 0 }, fakeCtx, deps))).toContain("sess-old-222");
		expect(textOf(await runSearch({ query: "NEEDLE-OLD", days: -5 }, fakeCtx, deps))).toContain("sess-old-222");
		expect(textOf(await runSearch({ query: "NEEDLE-OLD", days: 30 }, fakeCtx, deps))).toContain("sess-old-222");
		expect(textOf(await runSearch({ query: "NEEDLE-USER", days: 1 }, fakeCtx, deps))).not.toContain("sess-new-111");
	});

	test("cwd all builds candidates across many workspace directories and still filters scratch and journal files", async () => {
		const iso = makeIsolatedAgent("multi-dir-batches");
		const dirA = join(iso.sessions, "ws-a");
		const dirB = join(iso.sessions, "ws-b");
		const scratchDir = join(iso.sessions, "ws-hidden.scratch");
		for (const dir of [dirA, dirB, scratchDir]) mkdirSync(dir, { recursive: true });
		for (let i = 0; i < 40; i++) {
			const name = String(i).padStart(2, "0");
			writeJsonl(join(dirA, `a-${name}.jsonl`), [
				makeHeader(`sess-a-${name}`, iso.work),
				messageRow(`a${name}`, `unrelated ${name}`, null, "2026-12-20T00:00:01.000Z"),
			]);
			writeJsonl(join(dirB, `b-${name}.jsonl`), [
				makeHeader(`sess-b-${name}`, iso.work),
				messageRow(`b${name}`, `unrelated ${name}`, null, "2026-12-20T00:00:01.000Z"),
			]);
		}
		writeJsonl(join(dirB, "zz-target.jsonl"), [
			makeHeader("sess-batch-target", iso.work),
			messageRow("t1", "BATCHED-MULTI-DIR-NEEDLE", null, "2026-12-20T00:00:02.000Z"),
		]);
		writeJsonl(join(dirB, "zz-target.jsonl.rlm-journal.jsonl"), [
			makeHeader("sess-journal-decoy", iso.work),
			messageRow("j1", "BATCHED-MULTI-DIR-NEEDLE", null, "2026-12-20T00:00:02.000Z"),
		]);
		writeJsonl(join(dirB, "zz-target.jsonl.scratch", "decoy.jsonl"), [
			makeHeader("sess-scratch-decoy", iso.work),
			messageRow("s1", "BATCHED-MULTI-DIR-NEEDLE", null, "2026-12-20T00:00:02.000Z"),
		]);
		writeJsonl(join(scratchDir, "hidden.jsonl"), [
			makeHeader("sess-scratch-ws", iso.work),
			messageRow("h1", "BATCHED-MULTI-DIR-NEEDLE", null, "2026-12-20T00:00:02.000Z"),
		]);
		const result = await runSearch({ query: "BATCHED-MULTI-DIR-NEEDLE", cwd: "all", days: 0 }, iso.ctx(), iso.deps());
		const text = textOf(result);
		expect(result.isError).toBe(false);
		expect(text).toContain("sess-batch-target");
		expect(text).toContain("(entry t1)");
		expect(text).not.toContain("sess-journal-decoy");
		expect(text).not.toContain("sess-scratch-decoy");
		expect(text).not.toContain("sess-scratch-ws");
		expect(result.details.hits).toBe(1);
	});

	test("thinking text is found, phrases cross newlines, matching is case-insensitive, and regex is opt-in", async () => {
		const { deps } = makeDeps();
		const thinking = textOf(await runSearch({ query: "NEEDLE-THINKING" }, fakeCtx, deps));
		expect(thinking).toContain("sess-new-111");
		expect(thinking).toContain("(entry a1)");
		const split = textOf(await runSearch({ query: "  NEEDLE-SPLIT\t\n  across  " }, fakeCtx, deps));
		expect(split).toContain("(entry u2)");
		expect(split).toContain("NEEDLE-SPLIT across");
		expect(textOf(await runSearch({ query: "needle-assist" }, fakeCtx, deps))).toContain("(entry a1)");
		expect(textOf(await runSearch({ query: "NEBULA-[0-9]{3}" }, fakeCtx, deps))).toContain("(entry lit1)");
		const literalMeta = textOf(await runSearch({ query: "NEEDLE-(ASSIST|FINAL)" }, fakeCtx, deps));
		expect(literalMeta).not.toContain("(entry a1)");
		expect(literalMeta).not.toContain("(entry a2)");
		const regexHits = textOf(await runSearch({ query: "needle-(assist|final)", regex: true }, fakeCtx, deps));
		expect(regexHits).toContain("(entry a1)");
		expect(regexHits).toContain("(entry a2)");
	});

	test("tool results and toolCall arguments are excluded unless include_tools is true", async () => {
		const { deps } = makeDeps();
		expect(textOf(await runSearch({ query: "NEEDLE-TOOLRESULT" }, fakeCtx, deps))).not.toContain("(entry t1)");
		expect(textOf(await runSearch({ query: "NEEDLE-TOOLCALL" }, fakeCtx, deps))).not.toContain("(entry a1)");
		expect(textOf(await runSearch({ query: "NEEDLE-TOOLRESULT", include_tools: true }, fakeCtx, deps))).toContain("(entry t1)");
		expect(textOf(await runSearch({ query: "NEEDLE-TOOLCALL", include_tools: true }, fakeCtx, deps))).toContain("(entry a1)");
	});

	test("limit defaults to 10, clamps 1..50, sorts newest-first, and dedupes entry ids", async () => {
		const { deps } = makeDeps();
		const blocks = (text: string) => text.split("\n\n").filter((block) => block.startsWith("[")).length;
		const def = textOf(await runSearch({ query: "MANYHIT_TOKEN" }, fakeCtx, deps));
		expect(blocks(def)).toBe(10);
		expect(def.indexOf("(entry many_54)")).toBeGreaterThanOrEqual(0);
		expect(def.indexOf("(entry many_54)")).toBeLessThan(def.indexOf("(entry many_45)"));
		expect(blocks(textOf(await runSearch({ query: "MANYHIT_TOKEN", limit: 2 }, fakeCtx, deps)))).toBe(2);
		expect(blocks(textOf(await runSearch({ query: "MANYHIT_TOKEN", limit: 0 }, fakeCtx, deps)))).toBe(1);
		expect(blocks(textOf(await runSearch({ query: "MANYHIT_TOKEN", limit: 100 }, fakeCtx, deps)))).toBe(50);
		const dup = textOf(await runSearch({ query: "CROSSDUP_TOKEN" }, fakeCtx, deps));
		expect(dup.split("\n\n").filter((block) => block.startsWith("[")).length).toBe(1);
	});

	test("rg shortlist uses -l -i -F -e tokens for literal and skips rg for regex so raw JSON cannot drop matches", async () => {
		const { deps, calls } = makeDeps();
		await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps);
		expect(calls.length).toBeGreaterThan(0);
		expect(calls.some((args) => args.includes("-l") && args.includes("-i") && args.includes("-F") && args.includes("-e") && args.includes("NEEDLE-USER") && args.includes("--"))).toBe(true);
		calls.length = 0;
		const withRg = await runSearch({ query: "needle-(assist|final)", regex: true }, fakeCtx, deps);
		expect(calls.length).toBe(0);
		const missingRg = async (): Promise<RgResult> => ({ code: null, stdout: "", stderr: "ENOENT", enoent: true });
		const withoutRg = await runSearch({ query: "needle-(assist|final)", regex: true }, fakeCtx, makeDeps(missingRg).deps);
		expect(textOf(withRg)).toBe(textOf(withoutRg));
		expect(textOf(withRg)).not.toContain("0 hits");
	});

	test("invalid regex and missing query refuse before any rg invocation", async () => {
		const { deps, calls } = makeDeps();
		const bad = await runSearch({ query: "[unclosed", regex: true }, fakeCtx, deps);
		expect(bad.isError).toBe(true);
		expect(textOf(bad)).toMatch(/regex/i);
		for (const params of [{}, { query: "   " }, { mode: "search" }]) {
			const refused = await runSearch(params, fakeCtx, deps);
			expect(refused.isError).toBe(true);
			expect(textOf(refused).length).toBeGreaterThan(0);
		}
		expect(calls.length).toBe(0);
	});

	test("rg missing falls back to JS verification and still enforces exclusions", async () => {
		const missingRg = async (): Promise<RgResult> => ({ code: null, stdout: "", stderr: "ENOENT", enoent: true });
		const { deps } = makeDeps(missingRg);
		expect(textOf(await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps))).toContain("(entry u1)");
		expect(textOf(await runSearch({ query: "NEEDLE-OLD", days: 0 }, fakeCtx, deps))).toContain("sess-old-222");
		const wide = textOf(await runSearch({ query: "NEEDLE-USER", cwd: "all", days: 0, limit: 50 }, fakeCtx, deps));
		expect(wide).not.toContain("sess-current-333");
		expect(wide).not.toContain("sess-journal-666");
		expect(wide).not.toContain("sess-scratch-777");
	});

	test("rg shortlist never excludes decoded matches for escaped tokens or regexes", async () => {
		const iso = makeIsolatedAgent("shortlist-sound");
		writeJsonl(join(iso.dir, "tokens.jsonl"), [
			{ type: "session", version: 3, id: "sess-tokens", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			messageRow("q1", 'she said "hello" to me', null, "2026-12-20T00:00:01.000Z"),
			messageRow("b1", "C:\\Users\\bob path", "q1", "2026-12-20T00:00:02.000Z"),
			messageRow("t1", 'call tool("todowrite") now', "b1", "2026-12-20T00:00:03.000Z"),
			messageRow("s1", "alpha SPLITME\nacross beta", "t1", "2026-12-20T00:00:04.000Z"),
		]);
		const ctx = iso.ctx();
		const cases: Array<{ params: Record<string, unknown>; entry: string }> = [
			{ params: { query: '"hello"' }, entry: "(entry q1)" },
			{ params: { query: "C:\\Users\\bob" }, entry: "(entry b1)" },
			{ params: { query: 'tool("todowrite")' }, entry: "(entry t1)" },
			{ params: { query: '"' }, entry: "(entry q1)" },
			{ params: { query: "SPLITME\\s+across", regex: true }, entry: "(entry s1)" },
			{ params: { query: '"hello"', regex: true }, entry: "(entry q1)" },
		];
		for (const testCase of cases) {
			const withRg = textOf(await runSearch(testCase.params, ctx, iso.deps(rawRgFilter())));
			expect(withRg).toContain(testCase.entry);
			const missingRg = await runSearch(testCase.params, ctx, iso.deps(async () => ({ code: null, stdout: "", stderr: "ENOENT", enoent: true })));
			expect(textOf(missingRg)).toContain(testCase.entry);
		}
	});

	test("fractional days window is honoured without truncation", async () => {
		const iso = makeIsolatedAgent("fractional-days");
		const nowMs = Date.now();
		const twoDaysAgo = new Date(nowMs - 2 * 86400_000);
		const oneHourAgo = new Date(nowMs - 3600_000);
		const oldPath = join(iso.dir, "old-two-days.jsonl");
		writeJsonl(oldPath, [
			{ type: "session", version: 3, id: "sess-two-days", timestamp: twoDaysAgo.toISOString(), cwd: resolve(iso.work) },
			messageRow("old2d", "FRACTIONAL-DAYS-SEED old", null, twoDaysAgo.toISOString()),
		]);
		setMtime(oldPath, twoDaysAgo);
		const recentPath = join(iso.dir, "recent-one-hour.jsonl");
		writeJsonl(recentPath, [
			{ type: "session", version: 3, id: "sess-one-hour", timestamp: oneHourAgo.toISOString(), cwd: resolve(iso.work) },
			messageRow("recent1h", "FRACTIONAL-DAYS-SEED recent", null, oneHourAgo.toISOString()),
		]);
		setMtime(recentPath, oneHourAgo);
		const ctx = iso.ctx();
		const deps = iso.deps();
		const half = await runSearch({ query: "FRACTIONAL-DAYS-SEED", days: 0.5 }, ctx, deps);
		expect(half.isError).toBe(false);
		expect(half.details.days).toBe(0.5);
		expect(textOf(half)).toContain("(entry recent1h)");
		expect(textOf(half)).not.toContain("(entry old2d)");
		const oneDay = textOf(await runSearch({ query: "FRACTIONAL-DAYS-SEED", days: 1 }, ctx, deps));
		expect(oneDay).not.toContain("(entry old2d)");
		const unlimited = textOf(await runSearch({ query: "FRACTIONAL-DAYS-SEED", days: 0 }, ctx, deps));
		expect(unlimited).toContain("(entry old2d)");
	});

	test("refuses entry_id without session and unknown top-level parameters", async () => {
		const { deps } = makeDeps();
		const noSession = await runSearch({ query: "NEEDLE-USER", entry_id: "u1" }, fakeCtx, deps);
		expect(noSession.isError).toBe(true);
		expect(textOf(noSession)).toMatch(/entry_id/i);
		expect(textOf(noSession)).toMatch(/session/i);
		const unknown = await runSearch({ query: "NEEDLE-USER", bad_arg: true }, fakeCtx, deps);
		expect(unknown.isError).toBe(true);
		expect(textOf(unknown)).toContain("bad_arg");
		const readUnknown = await runSearch({ mode: "read", session: "sess-new-111", entry_id: "u1", bad_arg: true }, fakeCtx, deps);
		expect(readUnknown.isError).toBe(true);
		const okRead = await runSearch({ mode: "read", session: "sess-new-111", entry_id: "u1" }, fakeCtx, deps);
		expect(okRead.isError).toBe(false);
		expect(textOf(okRead)).toContain("NEEDLE-USER");
	});

	test("read mode refuses own session and scratch paths, and cwd all ignores junk and scratch workspace dirs", async () => {
		const { deps } = makeDeps();
		const ownById = await runSearch({ mode: "read", session: "sess-current-333" }, fakeCtx, deps);
		expect(ownById.isError).toBe(true);
		expect(textOf(ownById)).toMatch(/own|calling|exclud/i);
		expect(textOf(ownById)).not.toContain("NEEDLE-CURRENT");
		const ownByPath = await runSearch({ mode: "read", session: sessionCurrent }, fakeCtx, deps);
		expect(ownByPath.isError).toBe(true);
		expect(textOf(ownByPath)).not.toContain("NEEDLE-CURRENT");
		const scratchRead = await runSearch({ mode: "read", session: scratchDecoyPath }, fakeCtx, deps);
		expect(scratchRead.isError).toBe(true);
		expect(textOf(scratchRead)).toMatch(/scratch|exclud/i);
		expect(textOf(scratchRead)).not.toContain("NEEDLE-SCRATCH");
		const topScratchRead = await runSearch({ mode: "read", session: topScratchPath }, fakeCtx, deps);
		expect(topScratchRead.isError).toBe(true);
		expect(textOf(topScratchRead)).not.toContain("NEEDLE-TOP-SCRATCH");
		for (const query of ["NEEDLE-TOP-SCRATCH", "NEEDLE-JUNK-DIR", "NEEDLE-NOSESSION-CWD"]) {
			const specific = textOf(await runSearch({ query, days: 0 }, fakeCtx, deps));
			expect(specific).toMatch(/0\s+hits/i);
			expect(specific).not.toContain(query);
			const all = textOf(await runSearch({ query, cwd: "all", days: 0 }, fakeCtx, deps));
			expect(all).toMatch(/0\s+hits/i);
			expect(all).not.toContain(query);
		}
	});


	test("read mode treats POSIX backslash characters in directory names as ordinary characters inside .scratch paths", async () => {
		if (process.platform === "win32") return;
		const iso = makeIsolatedAgent("scratch-backslash-dir");
		const bsScratch = join(iso.sessions, "..\\archive", "sample.jsonl.scratch");
		mkdirSync(bsScratch, { recursive: true });
		const decoy = join(bsScratch, "copy.jsonl");
		writeJsonl(decoy, [
			{ type: "session", version: 3, id: "sess-bs-scratch", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			messageRow("bs1", "BACKSLASH_DIR_DECOY_SECRET", null, "2026-12-20T00:00:01.000Z"),
		]);
		const ctx = iso.ctx();
		const byPath = await runSearch({ mode: "read", session: decoy }, ctx, iso.deps());
		expect(byPath.isError).toBe(true);
		expect(textOf(byPath)).not.toContain("BACKSLASH_DIR_DECOY_SECRET");
		const byUuid = await runSearch({ mode: "read", session: "sess-bs-scratch" }, ctx, iso.deps());
		expect(byUuid.isError).toBe(true);
		expect(textOf(byUuid)).not.toContain("BACKSLASH_DIR_DECOY_SECRET");
	});
	test("snippet stays a short excerpt for a very long regex match", async () => {
		const iso = makeIsolatedAgent("snippet-long");
		writeJsonl(join(iso.dir, "long.jsonl"), [
			{ type: "session", version: 3, id: "sess-long", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			messageRow("longMatch", "BEGIN-LONG" + "P".repeat(12000) + "END-LONG", null, "2026-12-20T00:00:01.000Z"),
		]);
		const text = textOf(await runSearch({ query: "BEGIN-LONG.*END-LONG", regex: true }, iso.ctx(), iso.deps()));
		const snippetLine = text.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(snippetLine.trim().length).toBeLessThanOrEqual(330);
		expect(snippetLine).toContain("BEGIN-LONG");
		expect(snippetLine).not.toContain("END-LONG");
	});

	test("returns the newest hits by entry timestamp even when an older-timestamp file has newer mtime", async () => {
		const iso = makeIsolatedAgent("search-newest-timestamp");
		const newestPath = join(iso.dir, "newest-mtime.jsonl");
		const olderPath = join(iso.dir, "older-mtime.jsonl");
		const now = new Date();
		const older = new Date(now.getTime() - 3600_000);
		writeJsonl(newestPath, [
			{ type: "session", version: 3, id: "sess-stop-a", timestamp: "2020-01-01T00:00:00.000Z", cwd: resolve(iso.work) },
			messageRow("entry-a", "EARLY-STOP_TOKEN in newest mtime file", null, "2020-01-01T00:00:01.000Z"),
		]);
		setMtime(newestPath, now);
		writeJsonl(olderPath, [
			{ type: "session", version: 3, id: "sess-stop-b", timestamp: "2026-12-24T00:00:00.000Z", cwd: resolve(iso.work) },
			messageRow("entry-b", "EARLY-STOP_TOKEN in older mtime file", null, "2026-12-24T00:00:01.000Z"),
		]);
		setMtime(olderPath, older);
		const one = textOf(await runSearch({ query: "EARLY-STOP_TOKEN", limit: 1 }, iso.ctx(), iso.deps()));
		expect(one).toContain("(entry entry-b)");
		expect(one).not.toContain("(entry entry-a)");
		const two = textOf(await runSearch({ query: "EARLY-STOP_TOKEN", limit: 2 }, iso.ctx(), iso.deps()));
		expect(two).toContain("(entry entry-b)");
		expect(two).toContain("(entry entry-a)");
		expect(two.indexOf("(entry entry-b)")).toBeLessThan(two.indexOf("(entry entry-a)"));
	});

	test("literal rg return code 1 still JS-verifies every candidate", async () => {
		const zeroMatchRg = async (): Promise<RgResult> => ({ code: 1, stdout: "", stderr: "", enoent: false });
		const { deps } = makeDeps(zeroMatchRg);
		const result = await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps);
		expect(result.isError).toBe(false);
		expect(textOf(result)).toContain("(entry u1)");
		const thinking = textOf(await runSearch({ query: "NEEDLE-THINKING" }, fakeCtx, makeDeps(zeroMatchRg).deps));
		expect(thinking).toContain("(entry a1)");
	});

	test("default real rg literal search verifies escaped JSON and Unicode-folded thinking", async () => {
		const iso = makeIsolatedAgent("rg-priority-escaped");
		const deps: SearchDeps = { env: { ...process.env, PI_CODING_AGENT_DIR: iso.agent }, now: () => Date.now() };
		const header = {
			type: "session",
			version: 3,
			id: "sess-escaped-han",
			timestamp: "2026-12-20T00:00:00.000Z",
			cwd: resolve(iso.work),
		};
		const writeRaw = (name: string, objects: unknown[], transform: (line: string) => string) => {
			const path = join(iso.dir, name);
			writeFileSync(path, objects.map((object) => transform(JSON.stringify(object))).join("\n") + "\n");
		};
		writeRaw(
			"escaped-han.jsonl",
			[
				header,
				{
					type: "message",
					id: "han-thinking",
					parentId: null,
					timestamp: "2026-12-20T00:00:01.000Z",
					message: { role: "assistant", content: [{ type: "thinking", thinking: "历史回顾 notes" }] },
				},
			],
			(line) => line.replace(/[^\x00-\x7f]/g, (ch) => `\\u${ch.charCodeAt(0).toString(16).padStart(4, "0")}`),
		);
		writeRaw(
			"escaped-slash.jsonl",
			[
				{ ...header, id: "sess-escaped-slash" },
				messageRow("slash-entry", "docs/api/search endpoint", null, "2026-12-20T00:00:01.000Z"),
			],
			(line) => line.replaceAll("/", "\\/"),
		);
		writeJsonl(join(iso.dir, "unicode-thinking.jsonl"), [
			{ ...header, id: "sess-unicode-thinking" },
			{
				type: "message",
				id: "unicode-thinking",
				parentId: null,
				timestamp: "2026-12-20T00:00:01.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: "İstanbul notları" }] },
			},
		]);
		const ctx = iso.ctx();
		const han = await runSearch({ query: "历史回顾" }, ctx, deps);
		expect(han.isError).toBe(false);
		expect(textOf(han)).toContain("(entry han-thinking)");
		const slash = await runSearch({ query: "docs/api/search" }, ctx, deps);
		expect(slash.isError).toBe(false);
		expect(textOf(slash)).toContain("(entry slash-entry)");
		const dotted = await runSearch({ query: "i\u0307stanbul" }, ctx, deps);
		expect(dotted.isError).toBe(false);
		expect(textOf(dotted)).toContain("(entry unicode-thinking)");
	});

	test("cwd all and UUID read include a custom session-dir subdirectory while excluding .scratch dirs", async () => {
		const iso = makeIsolatedAgent("custom-session-dir");
		const researchDir = join(iso.sessions, "research");
		mkdirSync(researchDir, { recursive: true });
		writeJsonl(join(researchDir, "s1.jsonl"), [
			makeHeader("sess-research", "/research-proj"),
			messageRow("r1", "RESEARCH-CUSTOM-DIR", null, "2026-12-20T00:00:01.000Z"),
		]);
		writeJsonl(join(iso.sessions, "other.jsonl.scratch", "copy.jsonl"), [
			makeHeader("sess-scratch-dir", "/research-proj"),
			messageRow("sc1", "SCRATCH-DIR-DECOY", null, "2026-12-20T00:00:01.000Z"),
		]);
		const ctx = iso.ctx();
		const deps = iso.deps();
		const search = await runSearch({ query: "RESEARCH-CUSTOM-DIR", cwd: "all" }, ctx, deps);
		expect(search.isError).toBe(false);
		expect(textOf(search)).toContain("(entry r1)");
		const read = await runSearch({ mode: "read", session: "sess-research", entry_id: "r1" }, ctx, deps);
		expect(read.isError).toBe(false);
		expect(textOf(read)).toContain("RESEARCH-CUSTOM-DIR");
		const decoy = await runSearch({ query: "SCRATCH-DIR-DECOY", cwd: "all" }, ctx, deps);
		expect(decoy.isError).toBe(false);
		expect(textOf(decoy)).toMatch(/0\s+hits/i);
		expect(textOf(decoy)).not.toContain("SCRATCH-DIR-DECOY");
	});

	test("unreadable workspace directory returns isError true with the filesystem reason", async () => {
		if (typeof process.getuid === "function" && process.getuid() === 0) return;
		const iso = makeIsolatedAgent("permission-eacces");
		writeJsonl(join(iso.dir, "valid.jsonl"), [
			makeHeader("sess-perm", iso.work),
			messageRow("p1", "PERMISSION-TOKEN", null, "2026-12-20T00:00:01.000Z"),
		]);
		chmodSync(iso.dir, 0o000);
		try {
			const result = await runSearch({ query: "PERMISSION-TOKEN" }, iso.ctx(), iso.deps());
			expect(result.isError).toBe(true);
			expect(textOf(result)).toMatch(/EACCES|permission|denied/i);
		} finally {
			chmodSync(iso.dir, 0o700);
		}
		const missing = await runSearch({ query: "PERMISSION-TOKEN", cwd: join(iso.root, "no-such-workspace") }, iso.ctx(), iso.deps());
		expect(missing.isError).toBe(false);
		expect(textOf(missing)).toMatch(/0\s+hits/i);
	});

	test("zero-hit response still notes partial coverage when the file cap cut the scan", async () => {
		const iso = makeIsolatedAgent("search-cap-footer");
		for (let i = 0; i < 401; i++) {
			const id = `cap-${String(i).padStart(3, "0")}`;
			writeJsonl(join(iso.dir, `${id}.jsonl`), [
				{ type: "session", version: 3, id, timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
				{
					type: "message",
					id: `m-${i}`,
					parentId: null,
					timestamp: "2026-12-20T00:00:01.000Z",
					message: { role: "toolResult", content: [{ type: "text", text: "CAP-FOOTER_TOKEN in tool result" }] },
				},
			]);
		}
		const text = textOf(await runSearch({ query: "CAP-FOOTER_TOKEN" }, iso.ctx(), iso.deps()));
		expect(text).toMatch(/0\s+hits/i);
		expect(text).toContain("Scan stopped at 400 of 401 matching files");
	});

	test("priority-group early stop scans remaining candidates when a newer unmatched hit exists", async () => {
		const iso = makeIsolatedAgent("priority-early-stop");
		const now = Date.now();
		const isoAgo = (msAgo: number) => new Date(now - msAgo).toISOString();
		const matchedOld = join(iso.dir, "m1-matched-old.jsonl");
		const matchedOlder = join(iso.dir, "m2-matched-older.jsonl");
		const unmatchedNewest = join(iso.dir, "u-unmatched-newest.jsonl");
		writeJsonl(matchedOld, [
			{ type: "session", version: 3, id: "s-m1", timestamp: isoAgo(3600_000), cwd: resolve(iso.work) },
			messageRow("m1-old", "ZZQ hit in matched old file", null, isoAgo(3600_000)),
		]);
		writeJsonl(matchedOlder, [
			{ type: "session", version: 3, id: "s-m2", timestamp: isoAgo(7200_000), cwd: resolve(iso.work) },
			messageRow("m2-old", "ZZQ hit in matched older file", null, isoAgo(7200_000)),
		]);
		writeJsonl(unmatchedNewest, [
			{ type: "session", version: 3, id: "s-u", timestamp: isoAgo(60_000), cwd: resolve(iso.work) },
			messageRow("u-new", "ZZQ hit newest in unmatched file", null, isoAgo(60_000)),
		]);
		setMtime(matchedOld, new Date(now - 3600_000));
		setMtime(matchedOlder, new Date(now - 7200_000));
		setMtime(unmatchedNewest, new Date(now - 60_000));
		const matchedStdout = matchedOld + "\n" + matchedOlder + "\n";
		const priorityRg = async (): Promise<RgResult> => ({ code: 0, stdout: matchedStdout, stderr: "", enoent: false });
		const missingRg = async (): Promise<RgResult> => ({ code: null, stdout: "", stderr: "ENOENT", enoent: true });
		const rgText = textOf(await runSearch({ query: "ZZQ hit", limit: 1 }, iso.ctx(), iso.deps(priorityRg)));
		const noRgText = textOf(await runSearch({ query: "ZZQ hit", limit: 1 }, iso.ctx(), iso.deps(missingRg)));
		expect(rgText).toContain("(entry u-new)");
		expect(noRgText).toContain("(entry u-new)");
		expect(rgText).not.toContain("(entry m1-old)");
		expect(rgText).not.toContain("(entry m2-old)");
	});

	test("real rg priority path returns the same newest hit as the no-rg fallback", async () => {
		const iso = makeIsolatedAgent("priority-real-rg");
		const now = Date.now();
		const isoAgo = (msAgo: number) => new Date(now - msAgo).toISOString();
		const writeRaw = (name: string, id: string, mtimeAgo: number, entries: unknown[], transform: (line: string) => string = (line) => line) => {
			const path = join(iso.dir, name);
			writeFileSync(path, [{ type: "session", version: 3, id, timestamp: isoAgo(mtimeAgo + 60_000), cwd: resolve(iso.work) }, ...entries].map((object) => transform(JSON.stringify(object))).join("\n") + "\n");
			setMtime(path, new Date(now - mtimeAgo));
		};
		writeRaw(
			"u-unmatched-new.jsonl",
			"s-u",
			3600_000,
			[messageRow("u-new", "PRIO_GROUP_TOKEN newest in unmatched file", null, isoAgo(90 * 60_000))],
			(line) => line.replaceAll("PRIO_GROUP_TOKEN", "PRIO_GROUP_\\u0054OKEN"),
		);
		writeRaw("m1-matched-old.jsonl", "s-m1", 2 * 3600_000, [
			messageRow("m1-old", "PRIO_GROUP_TOKEN old in matched file", null, isoAgo(150 * 60_000)),
		]);
		writeRaw("m2-matched-rawonly.jsonl", "s-m2", 4 * 3600_000, [
			{
				type: "message",
				id: "m2-rawonly",
				parentId: null,
				timestamp: isoAgo(5 * 3600_000),
				message: { role: "toolResult", content: [{ type: "text", text: "PRIO_GROUP_TOKEN raw tool result only" }] },
			},
		]);
		const ctx = iso.ctx();
		const realDeps: SearchDeps = { env: { ...process.env, PI_CODING_AGENT_DIR: iso.agent }, now: () => now };
		const realText = textOf(await runSearch({ query: "PRIO_GROUP_TOKEN", limit: 1 }, ctx, realDeps));
		expect(realText).toContain("(entry u-new)");
		expect(realText).not.toContain("(entry m1-old)");
		const fallback = async (): Promise<RgResult> => ({ code: null, stdout: "", stderr: "ENOENT", enoent: true });
		const fallbackText = textOf(await runSearch({ query: "PRIO_GROUP_TOKEN", limit: 1 }, ctx, iso.deps(fallback)));
		expect(fallbackText).toContain("(entry u-new)");
	});

	test("file-level EACCES surfaces in search and read mode while missing workspace stays 0 hits", async () => {
		if (typeof process.getuid === "function" && process.getuid() === 0) return;
		const iso = makeIsolatedAgent("file-eacces");
		const secret = join(iso.dir, "secret-eacces.jsonl");
		writeJsonl(secret, [
			makeHeader("sess-eacces-file", iso.work),
			messageRow("sec1", "SECRET-EACCES-TOKEN", null, "2026-12-20T00:00:01.000Z"),
		]);
		chmodSync(secret, 0o000);
		try {
			const search = await runSearch({ query: "SECRET-EACCES-TOKEN" }, iso.ctx(), iso.deps());
			expect(search.isError).toBe(true);
			expect(textOf(search)).toMatch(/EACCES|permission|denied/i);
			const readByPath = await runSearch({ mode: "read", session: secret }, iso.ctx(), iso.deps());
			expect(readByPath.isError).toBe(true);
			expect(textOf(readByPath)).toMatch(/EACCES|permission|denied/i);
			expect(textOf(readByPath)).not.toMatch(/not found|not a session transcript/i);
			const readByUuid = await runSearch({ mode: "read", session: "sess-eacces-file" }, iso.ctx(), iso.deps());
			expect(readByUuid.isError).toBe(true);
			expect(textOf(readByUuid)).toMatch(/EACCES|permission|denied/i);
			expect(textOf(readByUuid)).not.toMatch(/not found|not a session transcript/i);
		} finally {
			chmodSync(secret, 0o600);
		}
		const missing = await runSearch({ query: "SECRET-EACCES-TOKEN", cwd: join(iso.root, "no-such-workspace") }, iso.ctx(), iso.deps());
		expect(missing.isError).toBe(false);
		expect(textOf(missing)).toMatch(/0\s+hits/i);
	});

	test("literal matching handles Greek final sigma and Turkish dotted I inside thinking", async () => {
		const iso = makeIsolatedAgent("unicode-literal");
		writeJsonl(join(iso.dir, "unicode.jsonl"), [
			{ type: "session", version: 3, id: "sess-unicode-literal", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			{
				type: "message",
				id: "greek-think",
				parentId: null,
				timestamp: "2026-12-20T00:00:01.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: "ΦΩΣΦΟΡΟΣ και νερό" }] },
			},
			{
				type: "message",
				id: "turkish-think",
				parentId: "greek-think",
				timestamp: "2026-12-20T00:00:02.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: "İstanbul notları" }] },
			},
		]);
		const greek = await runSearch({ query: "ΦΩΣ" }, iso.ctx(), iso.deps());
		expect(greek.isError).toBe(false);
		const greekText = textOf(greek);
		expect(greekText).toContain("(entry greek-think)");
		expect(greekText).not.toContain("(entry turkish-think)");
		const greekSnippet = greekText.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(greekSnippet).toContain("ΦΩΣ");
		const dotted = await runSearch({ query: "i\u0307stanbul" }, iso.ctx(), iso.deps());
		expect(dotted.isError).toBe(false);
		expect(textOf(dotted)).toContain("(entry turkish-think)");
	});

	test("Turkish dotted I expansion keeps snippet offsets on the original text", async () => {
		const iso = makeIsolatedAgent("turkish-snippet");
		const longText = "İŞLEM BİLGİSİ İÇİN KAYIT LİSTESİ. ".repeat(32) + "QUIETMARK " + "devam ".repeat(100);
		const dottedText = "İ".repeat(1000) + " İstanbul QUIETMARK";
		writeJsonl(join(iso.dir, "turkish.jsonl"), [
			{ type: "session", version: 3, id: "sess-turkish-snippet", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			{
				type: "message",
				id: "think-dotted",
				parentId: null,
				timestamp: "2026-12-20T00:00:02.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: dottedText }] },
			},
			{
				type: "message",
				id: "think-long",
				parentId: "think-dotted",
				timestamp: "2026-12-20T00:00:03.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: longText }] },
			},
		]);
		const quiet = await runSearch({ query: "QUIETMARK" }, iso.ctx(), iso.deps());
		expect(quiet.isError).toBe(false);
		const quietText = textOf(quiet);
		expect(quietText).toContain("(entry think-long)");
		const quietSnippet = quietText.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(quietSnippet).toContain("QUIETMARK");
		expect(quietSnippet.trim().length).toBeLessThanOrEqual(330);
		const dotted = await runSearch({ query: "i\u0307stanbul" }, iso.ctx(), iso.deps());
		expect(dotted.isError).toBe(false);
		const dottedResult = textOf(dotted);
		expect(dottedResult).toContain("(entry think-dotted)");
		const dottedSnippet = dottedResult.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(dottedSnippet).toContain("İstanbul");
		expect(dottedSnippet).toContain("QUIETMARK");
		expect(dottedSnippet.trim().length).toBeLessThanOrEqual(330);
	});

	test("combined decomposed dotted I and Greek final sigma literal queries match on folded text", async () => {
		const iso = makeIsolatedAgent("unicode-combined-r4");
		writeJsonl(join(iso.dir, "combined.jsonl"), [
			{ type: "session", version: 3, id: "sess-unicode-combined", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			{
				type: "message",
				id: "combo-1",
				parentId: null,
				timestamp: "2026-12-20T00:00:01.000Z",
				message: { role: "user", content: [{ type: "text", text: "İ ΦΩΣ" }] },
			},
			{
				type: "message",
				id: "combo-2",
				parentId: "combo-1",
				timestamp: "2026-12-20T00:00:02.000Z",
				message: { role: "assistant", content: [{ type: "thinking", thinking: "İstanbul ΑΘΗΝΑΙΟΣ" }] },
			},
		]);
		const combined = await runSearch({ query: "i\u0307 ΦΩΣ" }, iso.ctx(), iso.deps());
		expect(combined.isError).toBe(false);
		const combinedText = textOf(combined);
		expect(combinedText).toContain("(entry combo-1)");
		const combinedSnippet = combinedText.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(combinedSnippet).toContain("İ ΦΩΣ");

		const raw = "İstanbul ΑΘΗΝΑΙΟΣ";
		const lowered = await runSearch({ query: raw.toLowerCase() }, iso.ctx(), iso.deps());
		expect(lowered.isError).toBe(false);
		expect(textOf(lowered)).toContain("(entry combo-2)");
	});

	test("literal matching returns the first occurrence for snippet placement", async () => {
		const iso = makeIsolatedAgent("unicode-first-match-r4");
		const text = "FIRST: İzmir " + "bridge ".repeat(120) + "SECOND: i\u0307zmir";
		writeJsonl(join(iso.dir, "first.jsonl"), [
			{ type: "session", version: 3, id: "sess-first-match", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			{
				type: "message",
				id: "first-1",
				parentId: null,
				timestamp: "2026-12-20T00:00:01.000Z",
				message: { role: "user", content: [{ type: "text", text }] },
			},
		]);
		const result = await runSearch({ query: "i\u0307zmir" }, iso.ctx(), iso.deps());
		expect(result.isError).toBe(false);
		const out = textOf(result);
		expect(out).toContain("(entry first-1)");
		const snippet = out.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(snippet).toContain("FIRST: İzmir");
		expect(snippet).not.toContain("SECOND:");
	});

	test("literal match snippet keeps original offsets when folded text expands earlier characters", async () => {
		const iso = makeIsolatedAgent("unicode-offset-guard-r4");
		const text =
			"QUIETMARK " + "İ".repeat(120) + "İstanbul" + " then the text continues " + "tail ".repeat(60);
		writeJsonl(join(iso.dir, "offset.jsonl"), [
			{ type: "session", version: 3, id: "sess-offset-guard", timestamp: "2026-12-20T00:00:00.000Z", cwd: resolve(iso.work) },
			{
				type: "message",
				id: "offset-1",
				parentId: null,
				timestamp: "2026-12-20T00:00:01.000Z",
				message: { role: "user", content: [{ type: "text", text }] },
			},
		]);
		const result = await runSearch({ query: "i\u0307stanbul" }, iso.ctx(), iso.deps());
		expect(result.isError).toBe(false);
		const out = textOf(result);
		expect(out).toContain("(entry offset-1)");
		const snippet = out.split("\n").find((line) => line.startsWith("  ")) ?? "";
		expect(snippet).toContain("QUIETMARK");
		expect(snippet).toContain("İstanbul");
	});

	test("rg priority is consumed before the 400-file cap so the oldest matching file is found", async () => {
		const iso = makeIsolatedAgent("priority-consumption");
		const now = Date.now();
		const targetPath = join(iso.dir, "zz-target-oldest.jsonl");
		writeJsonl(targetPath, [
			{ type: "session", version: 3, id: "sess-priority-target", timestamp: new Date(now - 3600_000).toISOString(), cwd: resolve(iso.work) },
			messageRow("target-entry", "PRIORITY-CONSUME-TOKEN only in oldest file", null, new Date(now + 3600_000).toISOString()),
		]);
		setMtime(targetPath, new Date(now - 2 * 86400_000));
		for (let i = 0; i < 400; i++) {
			const filler = join(iso.dir, `filler-${String(i).padStart(3, "0")}.jsonl`);
			writeJsonl(filler, [
				{ type: "session", version: 3, id: `filler-${i}`, timestamp: new Date(now - 3600_000).toISOString(), cwd: resolve(iso.work) },
				messageRow(`filler-entry-${i}`, "filler body without the token", null, new Date(now - 3600_000).toISOString()),
			]);
			setMtime(filler, new Date(now));
		}
		const onlyTargetRg = async (): Promise<RgResult> => ({ code: 0, stdout: targetPath + "\n", stderr: "", enoent: false });
		const result = await runSearch({ query: "PRIORITY-CONSUME-TOKEN", days: 0, limit: 1 }, iso.ctx(), iso.deps(onlyTargetRg));
		expect(result.isError).toBe(false);
		expect(result.details.hits).toBe(1);
		const text = textOf(result);
		expect(text).toContain("(entry target-entry)");
		expect(text).not.toMatch(/0\s+hits/i);
	});

	test("agentDir honours PI_CODING_AGENT_DIR and falls back to ~/.pi/agent", () => {
		expect(agentDirFor({ PI_CODING_AGENT_DIR: "/custom/agent" }, () => "/home/u")).toBe("/custom/agent");
		expect(agentDirFor({}, () => "/home/u")).toBe(join("/home/u", ".pi", "agent"));
		expect(agentDirFor({ PI_CODING_AGENT_DIR: "" }, () => "/home/u")).toBe(join("/home/u", ".pi", "agent"));
	});
});

describe("session_search read mode", () => {
	test("reads around an anchor along the branch, picks the latest-timestamp child, and notes branches", async () => {
		const { deps } = makeDeps();
		const result = await runSearch({ mode: "read", session: "sess_read_branch_tree", entry_id: "rm4", before: 3, after: 2 }, fakeCtx, deps);
		expect(result.isError).toBe(false);
		const text = textOf(result);
		for (const marker of ["R1_ASSIST_MARKER", "R4_ASSIST_MARKER", "R5_USER_MARKER", "R_ALT_BRANCH_MARKER"]) {
			expect(text).toContain(marker);
		}
		expect(text).not.toContain("R_OLD_BRANCH_MARKER");
		expect(text).not.toContain("R_MID_BRANCH_MARKER");
		expect(text.indexOf("R1_ASSIST_MARKER")).toBeLessThan(text.indexOf("R4_ASSIST_MARKER"));
		expect(text.indexOf("R4_ASSIST_MARKER")).toBeLessThan(text.indexOf("R5_USER_MARKER"));
		expect(text.indexOf("R5_USER_MARKER")).toBeLessThan(text.indexOf("R_ALT_BRANCH_MARKER"));
		expect(text).not.toContain("Q".repeat(500));
		expect(text).toMatch(/role:\s*tool|tool/i);
		expect(text).toMatch(/\+\d+\s+branches?/);
		expect(text.length).toBeLessThanOrEqual(32000);
	});

	test("latest child wins by timestamp even when written earlier on disk", async () => {
		const { deps } = makeDeps();
		const text = textOf(await runSearch({ mode: "read", session: "sess_read_branch_tree", entry_id: "rm5", before: 0, after: 1 }, fakeCtx, deps));
		expect(text).toContain("R_ALT_BRANCH_MARKER");
		expect(text).not.toContain("R_OLD_BRANCH_MARKER");
		expect(text).not.toContain("R_MID_BRANCH_MARKER");
		expect(text).toMatch(/\+\d+\s+branches?/);
	});

	test("bounds default to 5/5, clamp to 30, truncate entries and cap total output", async () => {
		const { deps } = makeDeps();
		const read = (params: Record<string, unknown>) =>
			runSearch({ mode: "read", session: "sess_long_chain", ...params }, fakeCtx, deps);
		const def = textOf(await read({ entry_id: "lm35" }));
		for (let i = 30; i <= 40; i++) expect(def).toContain(`LONG_M${i} `);
		expect(def).not.toContain("LONG_M29 ");
		expect(def).not.toContain("LONG_M41 ");
		const exact = textOf(await read({ entry_id: "lm20", before: 2, after: 3 }));
		for (let i = 18; i <= 23; i++) expect(exact).toContain(`LONG_M${i} `);
		expect(exact).not.toContain("LONG_M17 ");
		expect(exact).not.toContain("LONG_M24 ");
		const only = textOf(await read({ entry_id: "lm20", before: 0, after: 0 }));
		expect(only).toContain("LONG_M20 ");
		expect(only).not.toContain("LONG_M19 ");
		expect(only).not.toContain("LONG_M21 ");
		const clamped = textOf(await read({ entry_id: "lm35", before: 100, after: 100 }));
		expect(clamped).toContain("LONG_M5 ");
		expect(clamped).not.toContain("LONG_M4 ");
		expect(clamped).toContain("LONG_M65 ");
		expect(clamped).not.toContain("LONG_M66 ");

		const trunc = textOf(await runSearch({ mode: "read", session: "sess_read_truncate", entry_id: "tr1", before: 1, after: 1 }, fakeCtx, deps));
		expect(trunc).toContain("LONGUSER_START_");
		expect(trunc).not.toContain("_LONGUSER_TAIL");
		expect(trunc).toContain("TRUNC_START");
		expect(trunc).toContain("TRUNC_END");

		const cap = textOf(await runSearch({ mode: "read", session: "sess_read_cap", entry_id: "cap12", before: 30, after: 30 }, fakeCtx, deps));
		expect(cap.length).toBeLessThanOrEqual(32000);
		expect(cap).toMatch(/truncated at 30000/i);

		expect(textOf(await runSearch({ query: "LONG_M69" }, fakeCtx, deps))).toContain("(entry lm69)");
		const partialRead = textOf(await read({ entry_id: "lm69", before: 1, after: 0 }));
		expect(partialRead).toContain("LONG_M69");
		expect(partialRead).toContain("LONG_M68");
	});

	test("defaults to the branch leaf when entry_id is omitted", async () => {
		const { deps } = makeDeps();
		const text = textOf(await runSearch({ mode: "read", session: "sess-new-111" }, fakeCtx, deps));
		expect(text).toContain("NEEDLE-FINAL");
	});

	test("refuses missing sessions, bad entry ids, paths outside sessions, sidecars, non-sessions and ambiguous ids", async () => {
		const { deps } = makeDeps();
		const badEntry = await runSearch({ mode: "read", session: "sess-new-111", entry_id: "does-not-exist" }, fakeCtx, deps);
		expect(badEntry.isError).toBe(true);
		expect(textOf(badEntry)).toMatch(/entry_id|entry/i);
		expect(textOf(badEntry)).toMatch(/not found|does not exist|missing|unknown|no entry|not in/i);

		const outside = await runSearch({ mode: "read", session: "/etc/hosts" }, fakeCtx, deps);
		expect(outside.isError).toBe(true);
		expect(textOf(outside)).toMatch(/outside|sessions/i);

		const outsideValid = await runSearch({ mode: "read", session: outsideFile }, fakeCtx, deps);
		expect(outsideValid.isError).toBe(true);
		expect(textOf(outsideValid)).toMatch(/outside|sessions/i);
		expect(textOf(outsideValid)).not.toContain("outside content");

		const missing = await runSearch({ mode: "read" }, fakeCtx, deps);
		expect(missing.isError).toBe(true);

		for (const path of [readFilePath + ".rlm-journal.jsonl", nonSessionFile]) {
			const refused = await runSearch({ mode: "read", session: path, entry_id: "rm2" }, fakeCtx, deps);
			expect(refused.isError).toBe(true);
		}
		expect((await runSearch({ mode: "read", session: "no-such-session-uuid-zzz" }, fakeCtx, deps)).isError).toBe(true);
		const ambiguous = await runSearch({ mode: "read", session: "sess_ambiguous_dup" }, fakeCtx, deps);
		expect(ambiguous.isError).toBe(true);
		expect(textOf(ambiguous)).toMatch(/ambiguous|multiple/i);

		const byPath = await runSearch({ mode: "read", session: readFilePath, entry_id: "rm2", before: 1, after: 0 }, fakeCtx, deps);
		expect(byPath.isError).toBe(false);
		expect(textOf(byPath)).toContain("R2_USER_MARKER");
		const byUuid = await runSearch({ mode: "read", session: "sess-old-222", entry_id: "old1", before: 0, after: 0 }, fakeCtx, deps);
		expect(byUuid.isError).toBe(false);
		expect(textOf(byUuid)).toContain("NEEDLE-OLD");
	});

	test("renders three or more ancestors in chronological order", async () => {
		const iso = makeIsolatedAgent("read-order");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		writeJsonl(join(iso.dir, "order.jsonl"), [
			{ type: "session", version: 3, id: "sess-order", timestamp: ts(0), cwd: resolve(iso.work) },
			messageRow("a1", "ORDER_A1_MARKER", null, ts(1)),
			messageRow("a2", "ORDER_A2_MARKER", "a1", ts(2)),
			messageRow("a3", "ORDER_A3_MARKER", "a2", ts(3)),
			messageRow("a4", "ORDER_A4_MARKER", "a3", ts(4)),
		]);
		const result = await runSearch({ mode: "read", session: "sess-order", entry_id: "a4", before: 3, after: 0 }, iso.ctx(), iso.deps());
		expect(result.isError).toBe(false);
		const text = textOf(result);
		const positions = ["ORDER_A1_MARKER", "ORDER_A2_MARKER", "ORDER_A3_MARKER", "ORDER_A4_MARKER"].map((marker) => text.indexOf(marker));
		for (let i = 0; i < positions.length; i++) expect(positions[i]).toBeGreaterThanOrEqual(0);
		for (let i = 1; i < positions.length; i++) expect(positions[i]).toBeGreaterThan(positions[i - 1]);
	});

	test("branch note survives a non-message custom child on the way to the chosen message", async () => {
		const iso = makeIsolatedAgent("read-branch-custom");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		writeJsonl(join(iso.dir, "branch.jsonl"), [
			{ type: "session", version: 3, id: "sess-branch-custom", timestamp: ts(0), cwd: resolve(iso.work) },
			messageRow("anchor", "ANCHOR_MARKER", null, ts(1)),
			messageRow("older", "OLDER_BRANCH_MARKER", "anchor", ts(2), "assistant"),
			{ type: "custom", customType: "todo-list", data: { todos: [] }, id: "metadata", parentId: "anchor", timestamp: ts(3) },
			messageRow("newer", "NEWER_BRANCH_MARKER", "metadata", ts(4), "assistant"),
		]);
		const result = await runSearch({ mode: "read", session: "sess-branch-custom", entry_id: "anchor", after: 1 }, iso.ctx(), iso.deps());
		expect(result.isError).toBe(false);
		const text = textOf(result);
		expect(text).toContain("NEWER_BRANCH_MARKER");
		expect(text).not.toContain("OLDER_BRANCH_MARKER");
		expect(text).toMatch(/\+\d+ branch/);
	});

	test("branch note is emitted when the chosen continuation is a custom leaf", async () => {
		const iso = makeIsolatedAgent("read-branch-custom-leaf");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		writeJsonl(join(iso.dir, "leaf.jsonl"), [
			{ type: "session", version: 3, id: "sess-branch-leaf", timestamp: ts(1), cwd: resolve(iso.work) },
			messageRow("anchor", "ANCHOR_MARKER", null, ts(1)),
			messageRow("older", "OLDER_LEAF_MARKER", "anchor", ts(2), "assistant"),
			{ type: "custom", customType: "todo-list", data: { todos: [] }, id: "metadata-leaf", parentId: "anchor", timestamp: ts(3) },
		]);
		const result = await runSearch({ mode: "read", session: "sess-branch-leaf", entry_id: "anchor", after: 1 }, iso.ctx(), iso.deps());
		expect(result.isError).toBe(false);
		const text = textOf(result);
		expect(text).toContain("ANCHOR_MARKER");
		expect(text).not.toContain("OLDER_LEAF_MARKER");
		expect(text).toMatch(/\+\d+ branch/);
	});

	test("caps compact tool call and result bodies at 200 characters", async () => {
		const iso = makeIsolatedAgent("read-tool-caps");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		writeJsonl(join(iso.dir, "tools.jsonl"), [
			{ type: "session", version: 3, id: "sess-tool-caps", timestamp: ts(0), cwd: resolve(iso.work) },
			{
				type: "message",
				id: "assistant",
				parentId: null,
				timestamp: ts(1),
				message: {
					role: "assistant",
					content: [{ type: "toolCall", id: "call", name: "bash", arguments: { command: "x".repeat(1000) } }],
				},
			},
			{
				type: "message",
				id: "tool",
				parentId: "assistant",
				timestamp: ts(2),
				message: { role: "toolResult", toolCallId: "call", content: [{ type: "text", text: "z".repeat(1000) }] },
			},
		]);
		const text = textOf(await runSearch({ mode: "read", session: "sess-tool-caps", entry_id: "assistant", after: 1 }, iso.ctx(), iso.deps()));
		const entryLines = text.split("\n").filter((line) => line.startsWith("["));
		expect(entryLines.length).toBeGreaterThanOrEqual(2);
		for (const line of entryLines) {
			const body = line.split("): ")[1] ?? "";
			expect(body.length).toBeLessThanOrEqual(200);
		}
		expect(text).toContain("role: tool");
	});

	test("total read cap always keeps the anchor body and notes truncation", async () => {
		const iso = makeIsolatedAgent("read-anchor-cap");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		const rows: unknown[] = [{ type: "session", version: 3, id: "sess-anchor-cap", timestamp: ts(0), cwd: resolve(iso.work) }];
		let parentId: string | null = null;
		for (let i = 0; i < 20; i++) {
			const id = `c${i}`;
			rows.push(messageRow(id, `TURN_${i}_` + "A".repeat(1990), parentId, ts(i + 1)));
			parentId = id;
		}
		writeJsonl(join(iso.dir, "cap.jsonl"), rows);
		const text = textOf(await runSearch({ mode: "read", session: "sess-anchor-cap", entry_id: "c19", before: 19, after: 0 }, iso.ctx(), iso.deps()));
		expect(text).toContain("TURN_19_");
		expect(text).toContain("[truncated at");
		expect(text.length).toBeLessThanOrEqual(32000);
	});

	test("read mode refuses ..archive scratch files by path and UUID while sibling reads still work", async () => {
		const iso = makeIsolatedAgent("read-dotdot-scratch-r4");
		const ts = (n: number) => new Date(Date.parse("2026-12-20T00:00:00Z") + n * 1000).toISOString();
		const ddRoot = join(iso.sessions, "..archive");
		const ddFile = join(ddRoot, "sample.jsonl.scratch", "copy.jsonl");
		writeJsonl(ddFile, [
			{ type: "session", version: 3, id: "sess-dotdot-scratch", timestamp: ts(0), cwd: resolve(iso.work) },
			messageRow("dd1", "DOTDOT_SCRATCH_DECOY_R4", null, ts(1)),
		]);
		try {
			const byPath = await runSearch({ mode: "read", session: ddFile, entry_id: "dd1" }, iso.ctx(), iso.deps());
			expect(byPath.isError).toBe(true);
			expect(textOf(byPath)).not.toContain("DOTDOT_SCRATCH_DECOY_R4");
			const byUuid = await runSearch({ mode: "read", session: "sess-dotdot-scratch", entry_id: "dd1" }, iso.ctx(), iso.deps());
			expect(byUuid.isError).toBe(true);
			expect(textOf(byUuid)).not.toContain("DOTDOT_SCRATCH_DECOY_R4");

			writeJsonl(join(iso.dir, "sibling.jsonl"), [
				{ type: "session", version: 3, id: "sess-sibling-r4", timestamp: ts(0), cwd: resolve(iso.work) },
				messageRow("sib1", "SIBLING_OK_R4", null, ts(1)),
			]);
			const sibling = await runSearch({ mode: "read", session: "sess-sibling-r4", entry_id: "sib1" }, iso.ctx(), iso.deps());
			expect(sibling.isError).toBe(false);
			expect(textOf(sibling)).toContain("SIBLING_OK_R4");
		} finally {
			rmSync(ddRoot, { recursive: true, force: true });
		}
	});
});

describe("session_search safety", () => {
	test("writes no files under the sessions tree", async () => {
		const snapshot = (root: string): string[] => {
			const out: string[] = [];
			const walk = (dir: string) => {
				for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
					const full = join(dir, entry.name);
					if (entry.isDirectory()) {
						out.push(`D:${full}`);
						walk(full);
					} else {
						const stat = statSync(full);
						out.push(`F:${full}:${stat.size}`);
					}
				}
			};
			walk(root);
			return out;
		};
		const { deps } = makeDeps();
		const before = snapshot(sessionsRoot);
		await runSearch({ query: "NEEDLE-USER" }, fakeCtx, deps);
		await runSearch({ query: "NEEDLE-OLD", days: 0 }, fakeCtx, deps);
		await runSearch({ mode: "read", session: "sess-new-111", entry_id: "a1" }, fakeCtx, deps);
		expect(snapshot(sessionsRoot)).toEqual(before);
	});
});
