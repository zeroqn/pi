/**
 * The todo core: validation, formatting, transcript persistence and branch restore.
 *
 * Both the native pi tool and the tool-bridge publication call `runWrite` with the calling
 * session's own `ctx`, so a cell call and a native dispatch share one contract. Refusals are
 * returned as pi results (`isError: true`) and never throw; they change no state.
 */
import { TODO_PRIORITIES, TODO_STATUSES } from "./schema.ts";

export type TodoStatus = (typeof TODO_STATUSES)[number];
export type TodoPriority = (typeof TODO_PRIORITIES)[number];

export interface TodoItem {
	content: string;
	status: TodoStatus;
	priority?: TodoPriority;
	id?: string;
	[key: string]: unknown;
}

export interface TodoResult {
	content: Array<{ type: "text"; text: string }>;
	details: { todos?: TodoItem[] } & Record<string, unknown>;
	isError: boolean;
}

const memory = new Map<string, TodoItem[]>();

/**
 * The first thing wrong with a todo payload, naming the exact index and field, or `null` when
 * the list is valid. Unknown item keys are ignored so caller-specific extras survive untouched.
 */
export function validateTodos(value: unknown): string | null {
	if (!Array.isArray(value)) return "todos is not an array";
	for (let index = 0; index < value.length; index++) {
		const todo = value[index];
		if (!todo || typeof todo !== "object" || Array.isArray(todo)) {
			return `todos[${index}] is not an object`;
		}
		const item = todo as Record<string, unknown>;
		if (typeof item.content !== "string" || item.content.length === 0) {
			return `todos[${index}].content is not a non-empty string`;
		}
		if (!TODO_STATUSES.includes(item.status as TodoStatus)) {
			return `todos[${index}].status is ${JSON.stringify(item.status)}, and the only statuses are ${TODO_STATUSES.join(", ")}`;
		}
		if (
			item.priority !== undefined &&
			!TODO_PRIORITIES.includes(item.priority as TodoPriority)
		) {
			return `todos[${index}].priority is ${JSON.stringify(item.priority)}, and the only priorities are ${TODO_PRIORITIES.join(", ")} (or omit it)`;
		}
		if (item.id !== undefined && typeof item.id !== "string") {
			return `todos[${index}].id is not a string`;
		}
	}
	return null;
}

/** The success acknowledgement: a count summary plus every item in the current list. */
export function formatTodoResult(todos: TodoItem[]): TodoResult {
	const completed = todos.filter((todo) => todo.status === "completed").length;
	const lines = [`todowrite: ${completed}/${todos.length} completed`];
	for (const todo of todos) {
		const priority = todo.priority ? ` (priority: ${todo.priority})` : "";
		const id = todo.id ? ` (id: ${todo.id})` : "";
		lines.push(`- [${todo.status}] ${todo.content}${priority}${id}`);
	}
	if (todos.length === 0) lines.push("(empty list)");
	return {
		content: [{ type: "text", text: lines.join("\n") }],
		details: { todos },
		isError: false,
	};
}

export function formatTodoRefusal(reason: string): TodoResult {
	return {
		content: [
			{
				type: "text",
				text: `todowrite: the list was NOT updated — ${reason}. No state changed.`,
			},
		],
		details: {},
		isError: true,
	};
}

function sessionKeyFor(ctx: unknown): string | null {
	const manager = (ctx as { sessionManager?: Record<string, unknown> } | null)?.sessionManager;
	try {
		if (manager && typeof manager.getSessionId === "function") {
			const id = (manager.getSessionId as () => unknown)();
			if (typeof id === "string" && id.length > 0) return id;
		}
	} catch {
		/* fall through to the file or cwd */
	}
	try {
		if (manager && typeof manager.getSessionFile === "function") {
			const file = (manager.getSessionFile as () => unknown)();
			if (typeof file === "string" && file.length > 0) return `file:${file}`;
		}
	} catch {
		/* fall through to the cwd */
	}
	const cwd = (ctx as { cwd?: unknown } | null)?.cwd;
	return typeof cwd === "string" && cwd.length > 0 ? `cwd:${cwd}` : null;
}

/** The latest todo list on the session's current branch; malformed stored data reads as `[]`. */
export function readBranchTodos(ctx: unknown): TodoItem[] {
	const manager = (ctx as { sessionManager?: { getBranch?: () => unknown } } | null)?.sessionManager;
	if (!manager || typeof manager.getBranch !== "function") return [];
	let branch: unknown;
	try {
		branch = manager.getBranch();
	} catch {
		return [];
	}
	if (!Array.isArray(branch)) return [];
	for (let i = branch.length - 1; i >= 0; i--) {
		const entry = branch[i] as { type?: unknown; customType?: unknown; data?: { todos?: unknown } } | null;
		if (entry && entry.type === "custom" && entry.customType === "todo-list") {
			const todos = entry.data?.todos;
			return validateTodos(todos) === null ? (todos as TodoItem[]) : [];
		}
	}
	return [];
}

/** The one write path: validate, append a `todo-list` custom entry, remember and acknowledge. */
export function runWrite(params: unknown, ctx: unknown): TodoResult {
	if (!params || typeof params !== "object" || Array.isArray(params)) {
		return formatTodoRefusal("parameters must be an object with a todos array");
	}
	const unknownKeys = Object.keys(params as Record<string, unknown>).filter((key) => key !== "todos");
	if (unknownKeys.length > 0) {
		return formatTodoRefusal(
			`unknown parameter${unknownKeys.length === 1 ? "" : "s"} ${unknownKeys.map((key) => JSON.stringify(key)).join(", ")}; todowrite only accepts todos`,
		);
	}
	const record = params as { todos?: unknown };
	const todos = record.todos;
	const invalid = validateTodos(todos);
	if (invalid !== null) return formatTodoRefusal(invalid);
	const list = todos as TodoItem[];
	const manager = (ctx as { sessionManager?: { appendCustomEntry?: (type: string, data?: unknown) => unknown } } | null)?.sessionManager;
	if (!manager || typeof manager.appendCustomEntry !== "function") {
		return formatTodoRefusal("the session does not support custom transcript entries");
	}
	try {
		manager.appendCustomEntry("todo-list", { todos: list });
	} catch (error) {
		return formatTodoRefusal(
			`could not record the todo list: ${error instanceof Error ? error.message : String(error)}`,
		);
	}
	const key = sessionKeyFor(ctx);
	if (key) memory.set(key, list);
	return formatTodoResult(list);
}

/** Test/read helper: the in-memory list for a session key, or `[]` when unknown. */
export function memoryTodos(sessionId: string): TodoItem[] {
	return memory.get(sessionId) ?? [];
}

/** Restore hook shared by `session_start` and `session_tree`; writes no entries. */
export function restoreSession(ctx: unknown): void {
	const key = sessionKeyFor(ctx);
	if (key) memory.set(key, readBranchTodos(ctx));
}
