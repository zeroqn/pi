import { describe, expect, test } from "bun:test";
import todo, {
	TODO_SECTION,
	TODO_SLOT_KEY,
	isSessionContext,
	todoPublication,
} from "../index.ts";
import {
	formatTodoRefusal,
	formatTodoResult,
	memoryTodos,
	readBranchTodos,
	runWrite,
	validateTodos,
} from "../src/core.ts";

type Entry = {
	type: string;
	id: string;
	parentId: string | null;
	timestamp: string;
	customType?: string;
	data?: unknown;
};

function makeCtx(options: { id?: string; file?: string; cwd?: string; branch?: Entry[] } = {}) {
	const branch: Entry[] = options.branch ?? [];
	const writes: Array<{ customType: string; data: unknown }> = [];
	let getBranchCalls = 0;
	const ctx = {
		cwd: options.cwd ?? "/tmp/todo-test",
		sessionManager: {
			getSessionId: () => options.id ?? "sess-todo-1",
			getSessionFile: () => options.file ?? "/tmp/sessions/sess-todo-1.jsonl",
			getBranch: () => {
				getBranchCalls++;
				return branch;
			},
			appendCustomEntry: (customType: string, data: unknown) => {
				const entry: Entry = {
					type: "custom",
					id: `entry-${branch.length + 1}`,
					parentId: branch.length ? branch[branch.length - 1].id : null,
					timestamp: new Date().toISOString(),
					customType,
					data,
				};
				branch.push(entry);
				writes.push({ customType, data });
				return entry.id;
			},
		},
	};
	return { ctx, branch, writes, getBranchCalls: () => getBranchCalls };
}

function makeHarness() {
	const handlers: Record<string, Function[]> = {};
	const tools: Array<Record<string, any>> = [];
	const commands: Record<string, unknown> = {};
	const pi = {
		on: (event: string, handler: Function) => {
			(handlers[event] ??= []).push(handler);
		},
		registerTool: (tool: Record<string, any>) => {
			tools.push(tool);
		},
		registerCommand: (name: string, options: unknown) => {
			commands[name] = options;
		},
	};
	return { pi: pi as any, handlers, tools, commands };
}

function textOf(result: { content: Array<{ type: string; text: string }> }): string {
	return result.content.map((part) => part.text).join("\n");
}

describe("todo validation", () => {
	test("accepts MC-shaped lists with and without priority and id", () => {
		expect(
			validateTodos([
				{ content: "plain", status: "pending" },
				{ content: "detailed", status: "in_progress", priority: "high", id: "t1" },
				{ content: "done", status: "completed" },
				{ content: "dropped", status: "cancelled", priority: "low" },
			]),
		).toBeNull();
		expect(validateTodos([])).toBeNull();
		expect(validateTodos([{ content: "one", status: "in_progress" }, { content: "two", status: "in_progress" }])).toBeNull();
	});

	test("rejects each bad field with its exact path and ignores extra keys", () => {
		expect(validateTodos({ content: "x", status: "pending" })).toContain("todos");
		expect(validateTodos([{ content: "ok", status: "pending" }, 7])).toContain("todos[1]");
		expect(validateTodos([{ content: "ok", status: "pending" }, 7])).toContain("object");
		expect(validateTodos([{ content: "ok", status: "pending" }, { content: "", status: "pending" }])).toContain("todos[1].content");
		expect(validateTodos([{ content: "ok", status: "pending" }, { content: "x", status: "done" }])).toContain("todos[1].status");
		expect(validateTodos([{ content: "ok", status: "pending" }, { content: "x", status: "pending", priority: "urgent" }])).toContain("todos[1].priority");
		expect(validateTodos([{ content: "ok", status: "pending" }, { content: "x", status: "pending", id: 7 }])).toContain("todos[1].id");
		expect(validateTodos([{ content: "x", status: "pending", extraNote: "kept" }])).toBeNull();
	});
});

describe("todo writes and persistence", () => {
	test("valid write appends one todo-list entry, returns the full list, and replaces prior state", () => {
		const { ctx, writes } = makeCtx({ id: "sess-write-full" });
		const first = [
			{ content: "old-alpha", status: "pending" as const },
		];
		expect(runWrite({ todos: first }, ctx).isError).toBe(false);
		const list = [
			{ content: "alpha task", status: "in_progress" as const, priority: "high" as const },
			{ content: "beta task", status: "pending" as const },
		];
		const result = runWrite({ todos: list }, ctx);
		expect(result.isError).toBe(false);
		expect(result.details.todos).toEqual(list);
		expect(writes.length).toBe(2);
		expect(writes[1]).toEqual({ customType: "todo-list", data: { todos: list } });
		const text = textOf(result);
		expect(text).toContain("alpha task");
		expect(text).toContain("beta task");
		expect(text).toContain("in_progress");
		expect(text).toContain("pending");
		expect(text).toContain("high");
		expect(text).not.toContain("old-alpha");
	});

	test("empty array clears the list and persists todos: []", () => {
		const { ctx, writes } = makeCtx({ id: "sess-clear" });
		runWrite({ todos: [{ content: "stale item", status: "pending" }] }, ctx);
		const result = runWrite({ todos: [] }, ctx);
		expect(result.isError).toBe(false);
		expect(writes[writes.length - 1]).toEqual({ customType: "todo-list", data: { todos: [] } });
		expect(textOf(result)).not.toContain("stale item");
	});

	test("refusals name the field, set isError, and change no state", () => {
		const { ctx, branch, writes } = makeCtx({ id: "sess-refusal" });
		const prior = [{ content: "prior task", status: "pending" as const }];
		runWrite({ todos: prior }, ctx);
		const before = JSON.stringify(branch);
		const badCases: Array<{ todos: unknown; field: string }> = [
			{ todos: { content: "x", status: "pending" }, field: "todos" },
			{ todos: [{ content: "ok", status: "pending" }, { content: "x", status: "done" }], field: "status" },
			{ todos: [{ content: "ok", status: "pending" }, { content: "", status: "pending" }], field: "content" },
			{ todos: [{ content: "ok", status: "pending" }, { content: "x", status: "pending", priority: "urgent" }], field: "priority" },
			{ todos: [{ content: "ok", status: "pending" }, { content: "x", status: "pending", id: 7 }], field: "id" },
			{ todos: [{ content: "ok", status: "pending" }, 7], field: "object" },
		];
		for (const { todos, field } of badCases) {
			const result = runWrite({ todos }, ctx);
			expect(result.isError).toBe(true);
			expect(textOf(result)).toMatch(/NOT updated/i);
			expect(textOf(result).toLowerCase()).toContain(field);
			if (field !== "todos") expect(textOf(result)).toContain("todos[1]");
		}
		expect(writes.length).toBe(1);
		expect(JSON.stringify(branch)).toBe(before);
		expect(readBranchTodos(ctx).map((todo) => todo.content)).toEqual(["prior task"]);
	});

	test("refused write leaves memoryTodos and branch entries unchanged", () => {
		const { ctx, branch, writes } = makeCtx({ id: "sess-refusal-memory" });
		const prior = [{ content: "kept task", status: "pending" as const }];
		expect(runWrite({ todos: prior }, ctx).isError).toBe(false);
		expect(memoryTodos("sess-refusal-memory").map((todo) => todo.content)).toEqual(["kept task"]);
		const beforeBranch = JSON.stringify(branch);
		const refused = runWrite({ todos: [{ content: "bad status", status: "done" }] }, ctx);
		expect(refused.isError).toBe(true);
		expect(writes.length).toBe(1);
		expect(JSON.stringify(branch)).toBe(beforeBranch);
		expect(memoryTodos("sess-refusal-memory").map((todo) => todo.content)).toEqual(["kept task"]);
	});

	test("unknown top-level parameters are refused with no state change", () => {
		const { ctx, branch, writes } = makeCtx({ id: "sess-unknown-key" });
		const prior = [{ content: "stay in list", status: "in_progress" as const }];
		expect(runWrite({ todos: prior }, ctx).isError).toBe(false);
		const beforeBranch = JSON.stringify(branch);
		const refused = runWrite({ todos: [], bad_arg: true }, ctx);
		expect(refused.isError).toBe(true);
		expect(textOf(refused)).toMatch(/NOT updated/i);
		expect(textOf(refused)).toContain("bad_arg");
		expect(writes.length).toBe(1);
		expect(JSON.stringify(branch)).toBe(beforeBranch);
		expect(memoryTodos("sess-unknown-key").map((todo) => todo.content)).toEqual(["stay in list"]);
		expect(runWrite(null, ctx).isError).toBe(true);
		expect(runWrite([{ content: "x", status: "pending" }], ctx).isError).toBe(true);
	});

	test("sessions stay isolated", () => {
		const a = makeCtx({ id: "sess-iso-a" });
		const b = makeCtx({ id: "sess-iso-b" });
		runWrite({ todos: [{ content: "a-only", status: "pending" }] }, a.ctx);
		runWrite({ todos: [{ content: "b-only", status: "in_progress" }] }, b.ctx);
		expect(readBranchTodos(a.ctx).map((todo) => todo.content)).toEqual(["a-only"]);
		expect(readBranchTodos(b.ctx).map((todo) => todo.content)).toEqual(["b-only"]);
	});

	test("readBranchTodos takes the latest custom entry and reads malformed data as []", () => {
		const branch: Entry[] = [
			{ type: "custom", id: "c1", parentId: null, timestamp: "t1", customType: "other", data: {} },
			{ type: "custom", id: "c2", parentId: "c1", timestamp: "t2", customType: "todo-list", data: { todos: [{ content: "old", status: "pending" }] } },
			{ type: "message", id: "m1", parentId: "c2", timestamp: "t3" },
			{ type: "custom", id: "c3", parentId: "m1", timestamp: "t4", customType: "todo-list", data: { todos: [{ content: "new", status: "completed" }] } },
		];
		expect(readBranchTodos(makeCtx({ branch }).ctx).map((todo) => todo.content)).toEqual(["new"]);
		const malformed: Entry[] = [
			{ type: "custom", id: "c1", parentId: null, timestamp: "t1", customType: "todo-list", data: { todos: [{ content: "", status: "pending" }] } },
		];
		expect(readBranchTodos(makeCtx({ branch: malformed }).ctx)).toEqual([]);
	});

	test("formatters carry the required text and shape", () => {
		const ok = formatTodoResult([{ content: "task", status: "completed", priority: "medium" }]);
		expect(ok.isError).toBe(false);
		expect(textOf(ok)).toContain("1/1 completed");
		expect(textOf(ok)).toContain("[completed] task");
		expect(textOf(ok)).toContain("medium");
		const bad = formatTodoRefusal("todos[0].status is \"done\"");
		expect(bad.isError).toBe(true);
		expect(textOf(bad)).toContain("todowrite: the list was NOT updated");
		expect(textOf(bad)).toContain("No state changed.");
	});
});

describe("todo extension wiring and bridge publication", () => {
	test("module load publishes one process-wide owner on the bridge slot", () => {
		const slot = (globalThis as any)[Symbol.for("pi-tool-bridge:owners")] as Map<string, any>;
		expect(slot instanceof Map).toBe(true);
		const pub = slot.get(TODO_SLOT_KEY);
		expect(pub).toBe(todoPublication);
		expect(pub.owner).toBe("todo");
		expect(pub.apiVersion).toBe(1);
		const ctx = makeCtx().ctx;
		expect(isSessionContext(ctx)).toBe(true);
		expect(isSessionContext({})).toBe(false);
		const entries = pub.catalogue(ctx);
		expect(entries).toHaveLength(1);
		expect(entries[0].name).toBe("todowrite");
		expect(entries[0].description.length).toBeGreaterThan(0);
		expect(entries[0].snippet.length).toBeGreaterThan(0);
		expect(entries[0].parameters.type).toBe("object");
		expect(entries[0].parameters.additionalProperties).toBe(false);
		expect(entries[0].parameters.required).toContain("todos");
		expect(pub.catalogue({})).toEqual([]);
	});

	test("bridge execute agrees with the native tool and validates inside core", async () => {
		const session = makeCtx({ id: "sess-bridge-parity" });
		const harness = makeHarness();
		todo(harness.pi);
		const native = harness.tools.find((tool) => tool.name === "todowrite");
		expect(native).toBeTruthy();
		const list = [{ content: "same path", status: "pending" as const }];
		const nativeResult = await native!.execute("call-1", { todos: list }, undefined, undefined, session.ctx);
		const bridgeResult = await todoPublication.execute("todowrite", { todos: list }, session.ctx);
		expect(textOf(bridgeResult)).toBe(textOf(nativeResult));
		expect(bridgeResult.details.todos).toEqual(list);
		const refused = await todoPublication.execute("todowrite", { todos: [{ content: "x", status: "done" }] }, session.ctx);
		expect(refused.isError).toBe(true);
		expect(session.writes.length).toBe(2);
		const entry = todoPublication.catalogue(session.ctx)[0];
		expect(native!.name).toBe(entry.name);
		expect(native!.description).toBe(entry.description);
		expect(native!.promptSnippet).toBe(entry.snippet);
		expect(native!.parameters).toEqual(entry.parameters);
	});

	test("session_start and session_tree restore from the branch without writing", async () => {
		const saved: Entry[] = [
			{ type: "custom", id: "c1", parentId: null, timestamp: "t1", customType: "todo-list", data: { todos: [{ content: "saved item", status: "pending" }] } },
		];
		const session = makeCtx({ id: "sess-restore", branch: JSON.parse(JSON.stringify(saved)) });
		const harness = makeHarness();
		todo(harness.pi);
		expect(typeof harness.handlers.session_start?.[0]).toBe("function");
		expect(typeof harness.handlers.session_tree?.[0]).toBe("function");
		const writesBefore = session.writes.length;
		const callsBefore = session.getBranchCalls();
		await harness.handlers.session_start[0]({}, session.ctx);
		expect(session.getBranchCalls()).toBeGreaterThan(callsBefore);
		expect(session.writes.length).toBe(writesBefore);
		await harness.handlers.session_tree[0]({}, session.ctx);
		expect(session.getBranchCalls()).toBeGreaterThan(callsBefore);
		expect(session.writes.length).toBe(writesBefore);
		expect(readBranchTodos(session.ctx).map((todo) => todo.content)).toEqual(["saved item"]);
	});

	test("session_tree refreshes memoryTodos to the switched branch without writing", async () => {
		const saved: Entry[] = [
			{ type: "custom", id: "c1", parentId: null, timestamp: "t1", customType: "todo-list", data: { todos: [{ content: "saved item", status: "pending" }] } },
		];
		const switched: Entry[] = [
			{ type: "custom", id: "c2", parentId: null, timestamp: "t2", customType: "todo-list", data: { todos: [{ content: "switched item", status: "in_progress" }] } },
		];
		const session = makeCtx({ id: "sess-tree-refresh", branch: JSON.parse(JSON.stringify(saved)) });
		const harness = makeHarness();
		todo(harness.pi);
		await harness.handlers.session_start[0]({}, session.ctx);
		expect(memoryTodos("sess-tree-refresh").map((todo) => todo.content)).toEqual(["saved item"]);
		session.branch.splice(0, session.branch.length, ...JSON.parse(JSON.stringify(switched)));
		const writesBefore = session.writes.length;
		await harness.handlers.session_tree[0]({}, session.ctx);
		expect(memoryTodos("sess-tree-refresh").map((todo) => todo.content)).toEqual(["switched item"]);
		expect(session.writes.length).toBe(writesBefore);
	});

	test("before_agent_start writes sections.todo and returns undefined", async () => {
		const harness = makeHarness();
		todo(harness.pi);
		expect(harness.handlers.before_agent_start?.length).toBeGreaterThan(0);
		const sections: Record<string, string> = { existing_section: "KEEP_ME" };
		for (const handler of harness.handlers.before_agent_start) {
			const result = await handler({ systemPrompt: "BASE", systemPromptOptions: { sections } }, makeCtx().ctx);
			expect(result).toBeUndefined();
		}
		expect(sections.existing_section).toBe("KEEP_ME");
		expect(sections.todo).toBe(TODO_SECTION);
		expect(sections.todo).toContain("todowrite");
		expect(sections.todo).toContain('await tool("todowrite", todos=[...])');
		expect(sections.todo).toMatch(/native/i);
		expect(sections.todo).toMatch(/tool\s*\(/);
		expect(sections.todo).toMatch(/(full|complete).*list|replaces/i);
		expect(sections.todo).toMatch(/one.*in_progress|in_progress.*one|exactly one/i);
		expect(sections.todo).toMatch(/completed/i);
		expect(sections.todo).toMatch(/cancelled/i);
		expect(sections.todo).toMatch(/verification|blocker|never mark/i);
		for (const handler of harness.handlers.before_agent_start) {
			expect(await handler({ systemPrompt: "BASE" }, makeCtx().ctx)).toBeUndefined();
		}
		expect(Object.keys(harness.commands)).toEqual([]);
		expect(harness.handlers.context ?? []).toEqual([]);
	});
});
