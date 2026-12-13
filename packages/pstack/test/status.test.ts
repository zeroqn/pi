/**
 * The status row: the mode in the footer, the way `/readonly` shows its lock.
 *
 * The handlers are driven through a fake pi: the row's text and colour are the observable, and
 * `session_shutdown` is how a `/reload` and a session switch both arrive.
 */
import { beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";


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

function context(file: string) {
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
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<accent>🚀 poteto mode</accent>" });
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
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<muted>· poteto mode off</muted>" });
		expect(painted.at(-1)).toBe("muted");
		// The verb lands in the transcript, so a resume can rebuild it.
		expect(pi.entries.filter((e) => e.type === "pstack-mode").at(-1)?.data).toEqual({ on: false });
		await pi.commands.pstack("", ctx);
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<accent>🚀 poteto mode</accent>" });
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
			expect(sink.at(-1)).toEqual({ key: "pstack", text: undefined });
		}
		// `/reload` clears every extension status itself, so a row written here would be the stale one that
		// survives the reload it outlived.
		const file = freshSession();
		await entry(pi);
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("", ctx);
		const armed = sink.at(-1);
		pi.handlers.session_shutdown?.({ reason: "reload" }, ctx);
		expect(sink.at(-1)).toEqual(armed);
	});

	test("keeps the loop count on its own row while the mode is off", async () => {
		const file = freshSession();
		await entry(pi);
		const { ctx, sink } = context(file);
		pi.handlers.session_start?.({}, ctx);
		await pi.commands.pstack("off", ctx);
		await pi.commands.pstack("loop on 3", ctx);
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<muted>pstack: loop 3/3</muted>" });
		await pi.commands.pstack("", ctx);
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<accent>🚀 poteto mode</accent>" });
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
		expect(sink.at(-1)).toEqual({ key: "pstack", text: "<muted>pstack: loop 1/2</muted>" });
		expect(result.continue).toBe(true);
		expect(result.entries?.at(-1)?.customType).toBe("pstack-loop");
	});
});
