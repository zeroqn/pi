/**
 * The status row: the mode in the footer, the way `/readonly` shows its lock.
 *
 * The handlers are driven through a fake pi: the row's text and colour are the observable, and
 * `session_shutdown` is how a `/reload` and a session switch both arrive.
 */
import { beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { contributors, sessionKey } from "../../../builtins/host-bridge/src/convention.ts";
import { skillHostFns } from "../../../builtins/skill-bridge/src/call.ts";

const agentDir = mkdtempSync(join(tmpdir(), "pstack-status-"));
process.env.PI_CODING_AGENT_DIR = agentDir;

type Handler = (event: unknown, ctx: unknown) => unknown;

type Fake = {
	handlers: Record<string, Handler>;
	entries: Array<{ type: string; data?: unknown }>;
	on(event: string, handler: Handler): void;
	appendEntry(type: string, data?: unknown): void;
	registerCommand(name: string, spec: { handler: (args: string, ctx: unknown) => Promise<void> }): void;
	registerFlag(): void;
	getFlag(name: string): unknown;
	flagValues: Record<string, unknown>;
	commands: Record<string, (args: string, ctx: unknown) => Promise<void>>;
};

function fakePi(): Fake {
	const fake: Fake = {
		handlers: {},
		entries: [],
		commands: {},
		flagValues: {},
		on(event, handler) {
			fake.handlers[event] = handler;
		},
		appendEntry(type, data) {
			fake.entries.push({ type, data });
		},
		registerCommand(name, spec) {
			fake.commands[name] = spec.handler;
		},
		registerFlag() {},
		getFlag(name) {
			return fake.flagValues[name];
		},
	};
	return fake;
}

function context(file: string | undefined) {
	const painted: string[] = [];
	const theme = {
		fg: (name: string, text: string) => {
			painted.push(name);
			return `<${name}>${text}</${name}>`;
		},
	};
	const sink: Array<{ key: string; text: string | undefined }> = [];
	return {
		painted,
		sink,
		ctx: {
			ui: {
				theme,
				notify: () => {},
				setStatus: (key: string, text: string | undefined) => sink.push({ key, text }),
			},
			hasUI: true,
			sessionManager: { getSessionFile: () => file, getEntries: () => [] },
			modelRegistry: { find: () => undefined, getAvailable: () => [] },
		},
	};
}

/** The last text each status key was given. The extension writes the workflow's row, then the loop's. */
function rows(sink: Array<{ key: string; text: string | undefined }>): Record<string, string | undefined> {
	const out: Record<string, string | undefined> = {};
	for (const { key, text } of sink) out[key] = text;
	return out;
}

let sessionCounter = 0;
function freshSession(): string {
	sessionCounter += 1;
	return join(agentDir, `session-${sessionCounter}.jsonl`);
}

async function mount(): Promise<{ pi: Fake; entry: (pi: Fake) => Promise<void> }> {
	const entry = (await import("../index.ts")).default as (pi: Fake) => Promise<void>;
	return { pi: fakePi(), entry };
}

describe("the footer row", () => {
	let pi: Fake;
	let entry: (pi: Fake) => Promise<void>;

	beforeEach(async () => {
		const mounted = await mount();
		pi = mounted.pi;
		entry = mounted.entry;
	});

	test("starts in the mode, with no command, and says so in the accent colour", async () => {
		const file = freshSession();
		await entry(pi);
		const { ctx, painted, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		expect(rows(sink)["pstack"]).toBe("<accent>🚀 poteto mode</accent>");
		expect(rows(sink)["pstack-loop"]).toBeUndefined();
		expect(painted.at(-1)).toBe("accent");
	});

	test("leaves no row when `--no-pstack` starts the launch out of the mode", async () => {
		const file = freshSession();
		await entry(pi);
		pi.flagValues["no-pstack"] = true;
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		expect(sink).toEqual([]);
	});

	test("turns the mode off with a bare `/pstack`, in the muted colour, and back on", async () => {
		const file = freshSession();
		await entry(pi);
		const { ctx, painted, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("", ctx);
		expect(rows(sink)["pstack"]).toBe("<muted>· poteto mode off</muted>");
		expect(painted.at(-1)).toBe("muted");
		// The verb lands in the transcript, so a resume can rebuild it.
		expect(pi.entries.filter((e) => e.type === "pstack-mode").at(-1)?.data).toEqual({ on: false });
		await pi.commands.pstack("", ctx);
		expect(rows(sink)["pstack"]).toBe("<accent>🚀 poteto mode</accent>");
		expect(pi.entries.filter((e) => e.type === "pstack-mode").at(-1)?.data).toEqual({ on: true });
	});

	test("clears the row on a switch and a quit, and leaves a reload's row to pi's own footer reset", async () => {
		for (const reason of ["new", "resume", "quit"]) {
			const file = freshSession();
			await entry(pi);
			const { ctx, sink } = context(file);
			pi.handlers.session_start?.({}, ctx);
			await pi.commands.pstack("", ctx);
			pi.handlers.session_shutdown?.({ reason }, ctx);
			expect(sink.slice(-2)).toEqual([
				{ key: "pstack", text: undefined },
				{ key: "pstack-loop", text: undefined },
			]);
		}
		// `/reload` clears every extension status itself, so a row written here would be the stale one that
		// survives the reload it outlived.
		const file = freshSession();
		await entry(pi);
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("", ctx);
		const armed = sink.slice(-2);
		pi.handlers.session_shutdown?.({ reason: "reload" }, ctx);
		expect(sink.slice(-2)).toEqual(armed);
	});

	test("gives the loop count its own key, so the mode's row survives it", async () => {
		const file = freshSession();
		await entry(pi);
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("off", ctx);
		await pi.commands.pstack("loop on 3", ctx);
		expect(rows(sink)["pstack-loop"]).toBe("<muted>pstack: loop 3/3</muted>");
		expect(rows(sink)["pstack"]).toBe("<muted>· poteto mode off</muted>");
		await pi.commands.pstack("", ctx);
		// The mode comes back on, and the count stays where it was: two rows, two facts.
		expect(rows(sink)["pstack"]).toBe("<accent>🚀 poteto mode</accent>");
		expect(rows(sink)["pstack-loop"]).toBe("<accent>pstack: loop 3/3</accent>");
	});

	test("writes the settle boundary's row and continuation from the ctx the handler is handed", async () => {
		const file = freshSession();
		await entry(pi);
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("off", ctx);
		await pi.commands.pstack("loop on 2", ctx);
		// The boundary event carries a context *preview*, not the extension context, so the row and the
		// session key both have to come from the handler's second argument.
		const result = pi.handlers.agent_before_settle?.({ context: { canContinue: true } }, ctx) as {
			continue?: boolean;
			entries?: Array<{ customType?: string }>;
		};
		expect(rows(sink)["pstack-loop"]).toBe("<muted>pstack: loop 1/2</muted>");
		// The boundary passes `had: false`, so the off note is not restated there.
		expect(rows(sink)["pstack"]).toBeUndefined();
		expect(result.continue).toBe(true);
		expect(result.entries?.at(-1)?.customType).toBe("pstack-loop");
	});
});

const matt = resolve(import.meta.dir, "../../matt-skills/skills/engineering");
const loaded = ["prototype", "wayfinder"].map((name) => ({
	name, description: name, scope: "package", location: join(matt, name, "SKILL.md"),
}));

function prompt(pi: Fake, ctx: unknown, text = "answer") {
	const sections: Record<string, string> = {};
	const skills = loaded.map(({ name, location }) => ({ name, filePath: location }));
	pi.handlers.before_agent_start({ prompt: text, systemPromptOptions: { sections, skills } }, ctx);
	return sections.pstack;
}

function transcript(pi: Fake) {
	return pi.entries.map(({ type, data }) => ({ type: "custom", customType: type, data }));
}

describe("Wayfinder mode", () => {
	test("persists across replies and resume, pauses the loop and returns to poteto on explicit handoff", async () => {
		const { pi, entry } = await mount();
		const file = freshSession();
		const { ctx, sink } = context(file);
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		await pi.commands.pstack("loop on 2", ctx);
		for (const text of ["why /skill:wayfinder?", "/skill:wayfinder-extra"]) {
			pi.handlers.input({ text }, ctx);
			expect(prompt(pi, ctx, text)).toContain("poteto mode is on");
		}
		pi.handlers.input({ text: "/skill:wayfinder a new project", source: "rpc" }, ctx);
		expect(rows(sink)["pstack"]).toContain("wayfinder mode");
		expect(prompt(pi, ctx)).toContain('skill("matt-pi")');
		expect(prompt(pi, ctx)).not.toContain("poteto mode is on");
		expect(pi.handlers.agent_before_settle({}, ctx)).toBeUndefined();
		const branch = transcript(pi);
		pi.handlers.session_shutdown({ reason: "reload" }, ctx);
		const resumed = { ...ctx, sessionManager: { ...ctx.sessionManager, getBranch: () => branch } };
		pi.handlers.session_start({ reason: "resume" }, resumed);
		expect(prompt(pi, resumed)).toContain("wayfinder mode is on");
		expect(pi.handlers.agent_before_settle({}, resumed)).toBeUndefined();
		await pi.commands.pstack("on", resumed);
		expect(prompt(pi, resumed)).toContain("poteto mode is on");
		expect(pi.handlers.agent_before_settle({}, resumed)).toMatchObject({ continue: true });
		expect(rows(sink)["pstack"]).toContain("poteto mode");
	});

	test("a cell enters on a successful Wayfinder read, not on listing, and only its prototype route changes", async () => {
		const { pi, entry } = await mount();
		const { ctx, sink } = context(freshSession());
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		prompt(pi, ctx);
		const fns = skillHostFns({ ctx: () => ctx, piLoaded: () => loaded });
		await fns.skills_host();
		const original = await fns.skill_host("prototype");
		expect(original.content).toContain("LOGIC.md");
		expect(rows(sink)["pstack"]).toContain("poteto mode");
		const wayfinder = await fns.skill_host("wayfinder");
		expect(wayfinder.content).toContain("Chart the map");
		expect(wayfinder.content).toContain("matt-pi");
		expect(rows(sink)["pstack"]).toContain("wayfinder mode");
		const playbook = await fns.skill_host("pstack-prototype");
		expect(playbook.content).toContain("isolated scratch dir");
		expect(await fns.skill_host("prototype")).toEqual(playbook);
		const input = pi.handlers.input({ text: "/skill:prototype compare both layouts" }, ctx);
		expect(input).toEqual({ action: "transform", text: `${playbook.content}\ncompare both layouts` });
		await pi.commands.pstack("on", ctx);
		expect(await fns.skill_host("prototype")).toEqual(original);
	});

	test("off keeps standalone Wayfinder and prototype; explicit Wayfinder only changes this session", async () => {
		const { pi, entry } = await mount();
		const { ctx } = context(freshSession());
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		await pi.commands.pstack("off", ctx);
		pi.handlers.input({ text: "/skill:wayfinder" }, ctx);
		prompt(pi, ctx);
		const fns = skillHostFns({ ctx: () => ctx, piLoaded: () => loaded });
		expect((await fns.skill_host("wayfinder")).content).not.toContain("matt-pi");
		expect(prompt(pi, ctx)).not.toContain("wayfinder mode is on");
		expect(pi.handlers.input({ text: "/skill:prototype" }, ctx)).toBeUndefined();
		await pi.commands.pstack("wayfinder", ctx);
		expect(prompt(pi, ctx)).toContain("wayfinder mode is on");
		const other = context(freshSession());
		pi.handlers.session_start({}, other.ctx);
		expect(prompt(pi, other.ctx)).toContain("poteto mode is on");
	});

	test("a failed read leaves poteto active, and a disabled launch ignores Wayfinder", async () => {
		const { pi, entry } = await mount();
		const { ctx } = context(freshSession());
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		pi.handlers.before_agent_start({ systemPromptOptions: { skills: [{ name: "wayfinder", filePath: "/missing/SKILL.md" }] } }, ctx);
		const fns = skillHostFns({ ctx: () => ctx, piLoaded: () => loaded });
		await expect(fns.skill_host("wayfinder")).rejects.toThrow();
		expect(prompt(pi, ctx)).toContain("poteto mode is on");
		pi.flagValues["no-pstack"] = true;
		pi.handlers.session_start({ reason: "reload" }, ctx);
		pi.handlers.input({ text: "/skill:wayfinder" }, ctx);
		expect(prompt(pi, ctx)).not.toContain("wayfinder mode is on");
		expect((await fns.skill_host("prototype")).content).toContain("LOGIC.md");
	});

	test("navigation follows the selected branch and reads old on/off entries", async () => {
		const { pi, entry } = await mount();
		const { ctx } = context(freshSession());
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		await pi.commands.pstack("wayfinder", ctx);
		const branch = transcript(pi);
		const manager = { ...ctx.sessionManager, getBranch: () => branch };
		for (const on of [false, true]) {
			branch.push({ type: "custom", customType: "pstack-mode", data: { on } });
			pi.handlers.session_tree({ type: "session_tree" }, { ...ctx, sessionManager: manager });
			expect(prompt(pi, ctx).includes("poteto mode is on")).toBe(on);
			expect(prompt(pi, ctx)).not.toContain("wayfinder mode is on");
		}
	});

	test.each([true, false])("a child inherits the workflow but not the loop or later switches, file=%s", async (persisted) => {
		const { pi, entry } = await mount();
		const file = persisted ? freshSession() : undefined;
		const { ctx } = context(file);
		await entry(pi);
		pi.handlers.session_start({}, ctx);
		await pi.commands.pstack("loop on 2", ctx);
		await pi.commands.pstack("wayfinder", ctx);
		const registration = contributors().find((c) => c.owner === "pstack")!;
		const child = fakePi();
		const target = context(freshSession());
		registration.childFactories!({ parentSessionFile: file, parentSessionKey: sessionKey(ctx) })[0](child);
		child.handlers.session_start({}, target.ctx);
		await pi.commands.pstack("on", ctx);
		expect(prompt(child, target.ctx)).toContain("wayfinder mode is on");
		child.handlers.input({ text: "/skill:poteto-mode approved" }, target.ctx);
		expect(prompt(child, target.ctx)).toContain("poteto mode is on");
		expect(child.handlers.agent_before_settle({}, target.ctx)).toBeUndefined();
	});
});
