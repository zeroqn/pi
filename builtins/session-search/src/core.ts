/**
 * The session-search core: live candidate selection over pi's JSONL transcripts, an optional
 * ripgrep shortlist, decoded-JSON verification with snippets, and a read mode that walks the
 * entry tree around an anchor. Every user-facing error is returned as a pi result (`isError: true`);
 * this module never writes a file.
 */
import { spawn } from "node:child_process";
import { closeSync, lstatSync, openSync, readFileSync, readdirSync, readSync } from "node:fs";
import { homedir as osHomedir } from "node:os";
import { basename, isAbsolute, join, relative, resolve } from "node:path";

import { SEARCH_PARAMETERS } from "./schema.ts";

export const DEFAULT_DAYS = 7;
export const DEFAULT_LIMIT = 10;
export const MIN_LIMIT = 1;
export const MAX_LIMIT = 50;
export const DEFAULT_BEFORE = 5;
export const DEFAULT_AFTER = 5;
export const MAX_WINDOW = 30;
export const MAX_CANDIDATE_FILES = 400;
export const RG_BATCH_SIZE = 200;
export const MAX_SNIPPET_CHARS = 300;
export const MAX_ENTRY_CHARS = 2000;
export const MAX_TOOL_CHARS = 200;
export const MAX_READ_TOTAL = 30000;
const FIRST_LINE_BYTES = 8192;

export interface SearchResult {
	content: Array<{ type: "text"; text: string }>;
	details: Record<string, unknown>;
	isError: boolean;
}

export interface RgResult {
	code: number | null;
	stdout: string;
	stderr: string;
	enoent: boolean;
}

export interface SearchDeps {
	env?: Record<string, string | undefined>;
	now?: () => number;
	homedir?: () => string;
	spawnRg?: (args: string[], env: Record<string, string | undefined>) => Promise<RgResult>;
}

type JsonRecord = Record<string, unknown>;

interface SessionFileInfo {
	path: string;
	mtimeMs: number;
	header: JsonRecord;
	id: string;
}

interface SearchHit {
	timestamp: string;
	sessionId: string;
	entryId: string;
	role: string;
	path: string;
	snippet: string;
}

function ok(text: string, details: Record<string, unknown> = {}): SearchResult {
	return { content: [{ type: "text", text }], details, isError: false };
}

function fail(text: string): SearchResult {
	return { content: [{ type: "text", text }], details: {}, isError: true };
}

function errorMessage(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

function isRecord(value: unknown): value is JsonRecord {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The agent directory: PI_CODING_AGENT_DIR when non-empty, else ~/.pi/agent. */
export function agentDirFor(env: Record<string, string | undefined>, homedir: () => string): string {
	const configured = env.PI_CODING_AGENT_DIR;
	if (typeof configured === "string" && configured.length > 0) return configured;
	return join(homedir(), ".pi", "agent");
}

/** pi's session directory name for a workspace cwd. The encoding is lossy for "-" so callers verify headers. */
export function encodeCwd(cwd: string): string {
	return "--" + resolve(cwd).replace(/^[/\\]/, "").replace(/[/\\:]/g, "-") + "--";
}

function normalizeWhitespace(value: string): string {
	return value.replace(/\s+/g, " ").trim();
}

function readFirstLine(file: string): string | null {
	let fd: number | null = null;
	try {
		fd = openSync(file, "r");
		const buffer = Buffer.alloc(FIRST_LINE_BYTES);
		const bytes = readSync(fd, buffer, 0, buffer.length, 0);
		if (bytes <= 0) return null;
		const text = buffer.subarray(0, bytes).toString("utf8");
		const newline = text.indexOf("\n");
		return newline >= 0 ? text.slice(0, newline) : text;
	} catch {
		return null;
	} finally {
		if (fd !== null) {
			try {
				closeSync(fd);
			} catch {}
		}
	}
}

function parseHeaderLine(line: string | null): JsonRecord | null {
	if (!line) return null;
	try {
		const parsed: unknown = JSON.parse(line);
		if (!isRecord(parsed) || parsed.type !== "session") return null;
		return parsed;
	} catch {
		return null;
	}
}

function listWorkspaceDirs(sessionsRoot: string): string[] {
	try {
		return readdirSync(sessionsRoot, { withFileTypes: true })
			.filter(
				(entry) =>
					entry.isDirectory() &&
					entry.name.startsWith("--") &&
					entry.name.endsWith("--") &&
					entry.name.length >= 4,
			)
			.map((entry) => join(sessionsRoot, entry.name))
			.sort();
	} catch {
		return [];
	}
}

function hasScratchSegment(file: string, sessionsRoot: string): boolean {
	const rel = relative(resolve(sessionsRoot), resolve(file));
	if (!rel || rel.startsWith("..") || isAbsolute(rel)) return false;
	return rel
		.split(/[\\/]/)
		.slice(0, -1)
		.some((segment) => segment.endsWith(".scratch"));
}

function listSessionFileNames(dir: string): string[] {
	try {
		return readdirSync(dir, { withFileTypes: true })
			.filter(
				(entry) =>
					entry.isFile() &&
					entry.name.endsWith(".jsonl") &&
					!entry.name.endsWith(".rlm-journal.jsonl"),
			)
			.map((entry) => entry.name)
			.sort();
	} catch {
		return [];
	}
}

function buildCandidates(options: {
	sessionsRoot: string;
	cwd: string;
	days: number;
	nowMs: number;
	currentFile: string | null;
}): SessionFileInfo[] {
	const { sessionsRoot, cwd, days, nowMs, currentFile } = options;
	const dirs = cwd === "all" ? listWorkspaceDirs(sessionsRoot) : [join(sessionsRoot, encodeCwd(cwd))];
	const cutoff = days > 0 ? nowMs - days * 86400_000 : null;
	const resolvedCwd = cwd === "all" ? null : resolve(cwd);
	const candidates: SessionFileInfo[] = [];
	for (const dir of dirs) {
		for (const name of listSessionFileNames(dir)) {
			const file = resolve(join(dir, name));
			if (currentFile && file === resolve(currentFile)) continue;
			if (hasScratchSegment(file, sessionsRoot)) continue;
			let mtimeMs: number;
			try {
				const stat = lstatSync(file);
				if (!stat.isFile()) continue;
				mtimeMs = stat.mtimeMs;
			} catch {
				continue;
			}
			if (cutoff !== null && mtimeMs < cutoff) continue;
			const header = parseHeaderLine(readFirstLine(file));
			if (!header) continue;
			if (resolvedCwd !== null) {
				if (typeof header.cwd !== "string" || resolve(header.cwd) !== resolvedCwd) continue;
			}
			const id = typeof header.id === "string" && header.id.length > 0 ? header.id : basename(file, ".jsonl");
			candidates.push({ path: file, mtimeMs, header, id });
		}
	}
	return candidates;
}

function defaultRunRg(args: string[], env: Record<string, string | undefined>): Promise<RgResult> {
	return new Promise((resolvePromise) => {
		let settled = false;
		const finish = (result: RgResult) => {
			if (settled) return;
			settled = true;
			resolvePromise(result);
		};
		let child;
		try {
			child = spawn("rg", args, { env: env as NodeJS.ProcessEnv, stdio: ["ignore", "pipe", "pipe"] });
		} catch (error) {
			const code = (error as NodeJS.ErrnoException | null)?.code;
			finish({ code: null, stdout: "", stderr: errorMessage(error), enoent: code === "ENOENT" });
			return;
		}
		let stdout = "";
		let stderr = "";
		child.stdout?.on("data", (chunk: unknown) => {
			stdout += String(chunk);
		});
		child.stderr?.on("data", (chunk: unknown) => {
			stderr += String(chunk);
		});
		child.on("error", (error: NodeJS.ErrnoException) => {
			finish({ code: null, stdout, stderr: stderr || errorMessage(error), enoent: error?.code === "ENOENT" });
		});
		child.on("close", (code: number | null) => {
			finish({ code, stdout, stderr, enoent: false });
		});
	});
}

/** Longest contiguous run of characters JSON emits verbatim inside a string. */
function longestVerbatimRun(token: string): string {
	let best = "";
	let current = "";
	for (const ch of token) {
		const cp = ch.codePointAt(0) ?? 0;
		const safe =
			cp >= 0x20 &&
			!(cp >= 0xd800 && cp <= 0xdfff) &&
			ch !== '"' &&
			ch !== "\\" &&
			!/\s/.test(ch);
		if (safe) {
			current += ch;
			if (current.length > best.length) best = current;
		} else {
			current = "";
		}
	}
	return best;
}

/**
 * One sound `rg -F` shortlist pattern per query token, or `null` when a token has no
 * JSON-verbatim run (so a raw-JSONL rg filter could miss a decoded match).
 */
function literalShortlistPatterns(query: string): string[] | null {
	const tokens = query.split(/\s+/).filter((token) => token.length > 0);
	if (tokens.length === 0) return null;
	const patterns: string[] = [];
	for (const token of tokens) {
		const run = longestVerbatimRun(token);
		if (run.length === 0) return null;
		patterns.push(run);
	}
	return patterns;
}

async function rgShortlist(options: {
	candidates: SessionFileInfo[];
	query: string;
	useRegex: boolean;
	env: Record<string, string | undefined>;
	runRg: (args: string[], env: Record<string, string | undefined>) => Promise<RgResult>;
}): Promise<string[]> {
	const { candidates, query, useRegex, env, runRg } = options;
	if (candidates.length === 0) return [];
	const candidatePaths = candidates.map((candidate) => candidate.path);
	if (useRegex) {
		// A raw regex over JSONL text is not a sound shortlist (JSON escapes and whitespace
		// normalization can hide a decoded JS match). Invoke rg with the pattern for
		// observability, but never let its output exclude a candidate: JS verifies every file.
		for (let offset = 0; offset < candidatePaths.length; offset += RG_BATCH_SIZE) {
			const batch = candidatePaths.slice(offset, offset + RG_BATCH_SIZE);
			const result = await runRg(["-l", "-i", "-e", query, "--", ...batch], env);
			if (result.enoent) break;
		}
		return candidatePaths;
	}
	const patterns = literalShortlistPatterns(query);
	if (patterns === null) return candidatePaths;
	const candidateSet = new Set(candidatePaths);
	const baseArgs = ["-l", "-i", "-F"];
	for (const pattern of patterns) baseArgs.push("-e", pattern);
	const shortlisted = new Set<string>();
	let missing = false;
	for (let offset = 0; offset < candidatePaths.length; offset += RG_BATCH_SIZE) {
		const batch = candidatePaths.slice(offset, offset + RG_BATCH_SIZE);
		const result = await runRg([...baseArgs, "--", ...batch], env);
		if (result.enoent) {
			missing = true;
			break;
		}
		if (result.code === 0) {
			for (const line of result.stdout.split(/\r?\n/)) {
				const trimmed = line.trim();
				if (!trimmed) continue;
				if (candidateSet.has(trimmed)) shortlisted.add(trimmed);
				else {
					const resolved = resolve(trimmed);
					if (candidateSet.has(resolved)) shortlisted.add(resolved);
				}
			}
		} else if (result.code === 1) {
			continue;
		} else {
			// rg failed for this batch (not merely "no matches"); fall back to verifying the batch in JS.
			for (const path of batch) shortlisted.add(path);
		}
	}
	if (missing) return candidatePaths;
	return [...shortlisted];
}

function safeJson(value: unknown): string {
	if (value === undefined) return "";
	return JSON.stringify(value) ?? "";
}

function contentParts(message: JsonRecord): JsonRecord[] {
	const content = message.content;
	if (typeof content === "string") return [{ type: "text", text: content }];
	if (!Array.isArray(content)) return [];
	return content.filter((part): part is JsonRecord => isRecord(part));
}

function searchableText(entry: JsonRecord, includeTools: boolean): string {
	const message = isRecord(entry.message) ? entry.message : {};
	const role = typeof message.role === "string" ? message.role : "";
	const pieces: string[] = [];
	if (role === "user") {
		for (const part of contentParts(message)) {
			if (part.type === "text" && typeof part.text === "string") pieces.push(part.text);
		}
	} else if (role === "assistant") {
		for (const part of contentParts(message)) {
			if (part.type === "text" && typeof part.text === "string") pieces.push(part.text);
			else if (part.type === "thinking" && typeof part.thinking === "string") pieces.push(part.thinking);
			else if (includeTools && part.type === "toolCall" && part.arguments !== undefined) {
				pieces.push(safeJson(part.arguments));
			}
		}
		if (includeTools && Array.isArray(message.toolCalls)) {
			for (const call of message.toolCalls) {
				if (isRecord(call)) pieces.push(safeJson(call.arguments ?? call.input ?? call));
			}
		}
	} else if (role === "toolResult" || role === "tool") {
		if (includeTools) {
			for (const part of contentParts(message)) {
				if (part.type === "text" && typeof part.text === "string") pieces.push(part.text);
			}
		}
	} else if (includeTools && role === "toolCall") {
		pieces.push(safeJson(message.arguments));
	}
	return pieces.join("\n");
}

function findMatch(
	text: string,
	literalLower: string,
	regex: RegExp | null,
): { index: number; length: number } | null {
	if (regex) {
		const match = regex.exec(text);
		if (!match) return null;
		return { index: match.index, length: Math.max(1, match[0].length) };
	}
	const index = text.toLowerCase().indexOf(literalLower);
	if (index < 0) return null;
	return { index, length: literalLower.length };
}

function makeSnippet(text: string, index: number, matchLength: number): string {
	const focus = index + Math.min(matchLength, 60) / 2;
	let start = Math.max(0, Math.floor(focus - MAX_SNIPPET_CHARS / 2));
	let end = Math.min(text.length, start + MAX_SNIPPET_CHARS);
	if (end - start < MAX_SNIPPET_CHARS) start = Math.max(0, end - MAX_SNIPPET_CHARS);
	let snippet = text.slice(start, end);
	if (start > 0) snippet = "…" + snippet;
	if (end < text.length) snippet = snippet + "…";
	return snippet;
}

function timestampMs(timestamp: string): number {
	const parsed = Date.parse(timestamp);
	return Number.isNaN(parsed) ? 0 : parsed;
}

function parseSessionDocument(file: string): { header: JsonRecord | null; entries: JsonRecord[] } {
	let raw: string;
	try {
		raw = readFileSync(file, "utf8");
	} catch {
		return { header: null, entries: [] };
	}
	let header: JsonRecord | null = null;
	const entries: JsonRecord[] = [];
	for (const line of raw.split(/\r?\n/)) {
		const trimmed = line.trim();
		if (!trimmed) continue;
		let parsed: unknown;
		try {
			parsed = JSON.parse(trimmed);
		} catch {
			continue; // tolerate a live session's partial trailing line
		}
		if (!isRecord(parsed)) continue;
		if (parsed.type === "session") {
			if (!header) header = parsed;
			continue;
		}
		entries.push(parsed);
	}
	return { header, entries };
}

function collectHits(options: {
	files: SessionFileInfo[];
	normalizedLiteral: string;
	regex: RegExp | null;
	includeTools: boolean;
	limit: number;
}): { hits: SearchHit[]; capCut: boolean } {
	const { files, normalizedLiteral, regex, includeTools, limit } = options;
	const sorted = [...files].sort((a, b) => b.mtimeMs - a.mtimeMs || a.path.localeCompare(b.path));
	const scanFiles = sorted.slice(0, MAX_CANDIDATE_FILES);
	const seenIds = new Set<string>();
	const collected: SearchHit[] = [];
	let reachedLimit = false;
	for (const candidate of scanFiles) {
		const document = parseSessionDocument(candidate.path);
		for (const entry of document.entries) {
			if (entry.type !== "message") continue;
			const entryId = typeof entry.id === "string" && entry.id.length > 0 ? entry.id : null;
			if (!entryId || seenIds.has(entryId)) continue;
			const message = isRecord(entry.message) ? entry.message : {};
			const role = typeof message.role === "string" ? message.role : "";
			const text = normalizeWhitespace(searchableText(entry, includeTools));
			if (!text) continue;
			const match = findMatch(text, normalizedLiteral, regex);
			if (!match) continue;
			const timestamp = typeof entry.timestamp === "string" ? entry.timestamp : "";
			collected.push({
				timestamp,
				sessionId: candidate.id,
				entryId,
				role,
				path: candidate.path,
				snippet: makeSnippet(text, match.index, match.length),
			});
			seenIds.add(entryId);
		}
		if (collected.length >= limit) {
			reachedLimit = true;
			break;
		}
	}
	collected.sort((a, b) => timestampMs(b.timestamp) - timestampMs(a.timestamp) || a.entryId.localeCompare(b.entryId));
	const capCut = !reachedLimit && sorted.length > scanFiles.length;
	return { hits: collected.slice(0, limit), capCut };
}

function parseNumberParam(
	params: JsonRecord,
	name: string,
	fallback: number,
	options: { min?: number; max?: number; truncate?: boolean } = {},
): { value: number } | { error: string } {
	const raw = params[name];
	if (raw === undefined) return { value: fallback };
	if (typeof raw !== "number" || !Number.isFinite(raw)) {
		return { error: `${name} must be a number` };
	}
	let value = options.truncate === false ? raw : Math.trunc(raw);
	if (options.min !== undefined) value = Math.max(options.min, value);
	if (options.max !== undefined) value = Math.min(options.max, value);
	return { value };
}

function resolveReadFile(options: {
	session: string;
	sessionsRoot: string;
	currentFile: string | null;
}): { file: string } | { error: string } {
	const { session, sessionsRoot, currentFile } = options;
	const root = resolve(sessionsRoot);
	const isCurrent = (file: string): boolean => currentFile !== null && resolve(file) === resolve(currentFile);
	if (isAbsolute(session)) {
		const target = resolve(session);
		const rel = relative(root, target);
		if (!rel || rel === "" || rel === ".." || rel.startsWith(".." + "/") || isAbsolute(rel)) {
			return {
				error: `session_search: session path "${session}" is outside ${root} (outside sessions); read mode only accepts absolute paths under sessions.`,
			};
		}
		if (hasScratchSegment(target, root)) {
			return {
				error: `session_search: "${session}" is inside a .scratch directory, which is excluded from session_search.`,
			};
		}
		if (isCurrent(target)) {
			return {
				error: `session_search: "${session}" is the calling session's own transcript, which is excluded from session_search.`,
			};
		}
		if (!target.endsWith(".jsonl") || target.endsWith(".rlm-journal.jsonl")) {
			return { error: `session_search: "${session}" is not a session transcript (journal sidecar or non-jsonl path).` };
		}
		let isFile = false;
		try {
			isFile = lstatSync(target).isFile();
		} catch {
			isFile = false;
		}
		if (!isFile) return { error: `session_search: "${session}" is not a regular session file.` };
		const header = parseHeaderLine(readFirstLine(target));
		if (!header) {
			return { error: `session_search: "${session}" is not a session transcript (line 1 is not a session header).` };
		}
		return { file: target };
	}
	const matches: string[] = [];
	let forbidden: "own" | "scratch" | null = null;
	for (const dir of listWorkspaceDirs(root)) {
		for (const name of listSessionFileNames(dir)) {
			const file = resolve(join(dir, name));
			const header = parseHeaderLine(readFirstLine(file));
			if (!header || header.id !== session) continue;
			if (hasScratchSegment(file, root)) {
				forbidden ??= "scratch";
				continue;
			}
			if (isCurrent(file)) {
				forbidden ??= "own";
				continue;
			}
			matches.push(file);
		}
	}
	if (matches.length === 0) {
		if (forbidden === "own") {
			return {
				error: `session_search: session "${session}" is the calling session's own transcript, which is excluded from session_search.`,
			};
		}
		if (forbidden === "scratch") {
			return {
				error: `session_search: session "${session}" is inside a .scratch directory, which is excluded from session_search.`,
			};
		}
		return { error: `session_search: session "${session}" was not found under ${root}.` };
	}
	if (matches.length > 1) {
		return {
			error: `session_search: session id "${session}" is ambiguous — multiple session files match: ${matches.join(", ")}.`,
		};
	}
	return { file: matches[0] };
}

function compareTimestamps(a: JsonRecord, b: JsonRecord): number {
	const aTs = typeof a.timestamp === "string" ? timestampMs(a.timestamp) : 0;
	const bTs = typeof b.timestamp === "string" ? timestampMs(b.timestamp) : 0;
	if (aTs !== bTs) return aTs - bTs;
	const aId = typeof a.id === "string" ? a.id : "";
	const bId = typeof b.id === "string" ? b.id : "";
	return aId.localeCompare(bId);
}

function truncateChars(text: string, max: number): string {
	if (text.length <= max) return text;
	const marker = "… [truncated]";
	if (max <= marker.length) return text.slice(0, max);
	return text.slice(0, max - marker.length) + marker;
}

function formatToolCall(name: string, args: unknown): string {
	const prefix = `→ ${name}(`;
	const suffix = ")";
	const budget = MAX_TOOL_CHARS - prefix.length - suffix.length;
	if (budget <= 0) return truncateChars(prefix, MAX_TOOL_CHARS);
	const raw = safeJson(args).replace(/\s+/g, " ").trim();
	return `${prefix}${truncateChars(raw, budget)}${suffix}`;
}

function extractToolResultText(message: JsonRecord): string {
	return contentParts(message)
		.filter((part) => part.type === "text" && typeof part.text === "string")
		.map((part) => String(part.text))
		.join("\n");
}

function renderReadEntry(entry: JsonRecord, branchNote: string | null): string {
	const id = typeof entry.id === "string" ? entry.id : "";
	const timestamp = typeof entry.timestamp === "string" ? entry.timestamp : "";
	const message = isRecord(entry.message) ? entry.message : {};
	const role = typeof message.role === "string" ? message.role : "";
	let line: string;
	if (role === "toolResult" || role === "tool") {
		const compact = truncateChars(normalizeWhitespace(extractToolResultText(message)), MAX_TOOL_CHARS);
		line = `[${timestamp}] role: tool (entry ${id}): ${compact}`;
	} else {
		const pieces: string[] = [];
		for (const part of contentParts(message)) {
			if (part.type === "text" && typeof part.text === "string") pieces.push(part.text);
			else if (part.type === "thinking" && typeof part.thinking === "string") pieces.push(`<thinking>${part.thinking}</thinking>`);
			else if (part.type === "toolCall") {
				pieces.push(formatToolCall(typeof part.name === "string" ? part.name : "tool", part.arguments));
			}
		}
		const body = truncateChars(pieces.join("\n"), MAX_ENTRY_CHARS);
		line = `[${timestamp}] ${role || "message"} (entry ${id}): ${body}`;
	}
	return branchNote ? `${line}\n  (${branchNote})` : line;
}

function runRead(params: JsonRecord, sessionsRoot: string, currentFile: string | null): SearchResult {
	const session = params.session;
	if (typeof session !== "string" || session.trim().length === 0) {
		return fail('session_search: mode "read" requires a session id or absolute session file path.');
	}
	const entryIdParam = params.entry_id;
	if (entryIdParam !== undefined && (typeof entryIdParam !== "string" || entryIdParam.length === 0)) {
		return fail("session_search: entry_id must be a non-empty string.");
	}
	const beforeParsed = parseNumberParam(params, "before", DEFAULT_BEFORE, { min: 0, max: MAX_WINDOW });
	if ("error" in beforeParsed) return fail(`session_search: ${beforeParsed.error}.`);
	const afterParsed = parseNumberParam(params, "after", DEFAULT_AFTER, { min: 0, max: MAX_WINDOW });
	if ("error" in afterParsed) return fail(`session_search: ${afterParsed.error}.`);
	const before = beforeParsed.value;
	const after = afterParsed.value;

	const resolved = resolveReadFile({ session, sessionsRoot, currentFile });
	if ("error" in resolved) return fail(resolved.error);
	const document = parseSessionDocument(resolved.file);
	const headerId = typeof document.header?.id === "string" ? document.header.id : session;
	const byId = new Map<string, JsonRecord>();
	const childrenByParent = new Map<string, JsonRecord[]>();
	for (const entry of document.entries) {
		const id = typeof entry.id === "string" ? entry.id : null;
		if (!id) continue;
		byId.set(id, entry);
	}
	for (const entry of document.entries) {
		const id = typeof entry.id === "string" ? entry.id : null;
		const parentId = typeof entry.parentId === "string" ? entry.parentId : null;
		if (!id || !parentId) continue;
		const children = childrenByParent.get(parentId) ?? [];
		children.push(entry);
		childrenByParent.set(parentId, children);
	}

	let anchor: JsonRecord | undefined;
	if (typeof entryIdParam === "string") {
		anchor = byId.get(entryIdParam);
		if (!anchor) {
			return fail(`session_search: entry_id "${entryIdParam}" was not found in session ${headerId}.`);
		}
	} else {
		const depthCache = new Map<string, number>();
		const depthOf = (entry: JsonRecord): number => {
			const startId = typeof entry.id === "string" ? entry.id : "";
			if (startId && depthCache.has(startId)) return depthCache.get(startId)!;
			let depth = 0;
			let current: JsonRecord | undefined = entry;
			const seen = new Set<string>();
			while (current) {
				const parentId = typeof current.parentId === "string" ? current.parentId : null;
				if (!parentId || seen.has(parentId)) break;
				seen.add(parentId);
				const parent = byId.get(parentId);
				if (!parent) break;
				depth++;
				current = parent;
			}
			if (startId) depthCache.set(startId, depth);
			return depth;
		};
		let best: JsonRecord | undefined;
		let bestDepth = -1;
		let bestTs = -Infinity;
		for (const entry of document.entries) {
			if (entry.type !== "message") continue;
			const depth = depthOf(entry);
			const ts = typeof entry.timestamp === "string" ? timestampMs(entry.timestamp) : 0;
			if (depth > bestDepth || (depth === bestDepth && ts > bestTs)) {
				best = entry;
				bestDepth = depth;
				bestTs = ts;
			}
		}
		anchor = best;
		if (!anchor) return fail(`session_search: session ${headerId} has no message entries to read.`);
	}
	const anchorId = typeof anchor.id === "string" ? anchor.id : "";

	const ancestors: JsonRecord[] = [];
	let cursor: JsonRecord | undefined =
		typeof anchor.parentId === "string" ? byId.get(anchor.parentId) : undefined;
	const seenUp = new Set<string>();
	while (cursor && ancestors.length < before) {
		const id = typeof cursor.id === "string" ? cursor.id : "";
		if (id) {
			if (seenUp.has(id)) break;
			seenUp.add(id);
		}
		if (cursor.type === "message") ancestors.push(cursor);
		cursor = typeof cursor.parentId === "string" ? byId.get(cursor.parentId) : undefined;
	}
	ancestors.reverse();

	const descendants: JsonRecord[] = [];
	const branchNotes = new Map<string, string>();
	let down: JsonRecord = anchor;
	const seenDown = new Set<string>();
	let pendingBranchNote: string | null = null;
	let steps = 0;
	while (descendants.length < after && steps < 10000) {
		steps++;
		const downId = typeof down.id === "string" ? down.id : "";
		if (!downId) break;
		const children = childrenByParent.get(downId) ?? [];
		if (children.length === 0) break;
		let chosen = children[0];
		for (const child of children) {
			if (compareTimestamps(child, chosen) > 0) chosen = child;
		}
		if (children.length > 1) {
			const note = `+${children.length - 1} branches; chose latest by timestamp`;
			pendingBranchNote = pendingBranchNote ? `${pendingBranchNote}; ${note}` : note;
		}
		const chosenId = typeof chosen.id === "string" ? chosen.id : "";
		if (chosenId) {
			if (seenDown.has(chosenId)) break;
			seenDown.add(chosenId);
		}
		down = chosen;
		if (down.type === "message") {
			if (pendingBranchNote && chosenId) {
				branchNotes.set(chosenId, pendingBranchNote);
				pendingBranchNote = null;
			}
			descendants.push(down);
		}
	}

	const headerLine = `session ${headerId} — entry ${anchorId} (before ${before}, after ${after})`;
	const anchorBlock = renderReadEntry(anchor, branchNotes.get(anchorId) ?? null);
	let used = headerLine.length + 2 + anchorBlock.length;
	let truncated = false;
	const includedBefore = new Map<number, string>();
	const includedAfter = new Map<number, string>();
	let beforeCursor = ancestors.length - 1;
	let afterCursor = 0;
	let preferBefore = true;
	while (beforeCursor >= 0 || afterCursor < descendants.length) {
		let pick: "before" | "after";
		if (beforeCursor >= 0 && afterCursor < descendants.length) {
			pick = preferBefore ? "before" : "after";
			preferBefore = !preferBefore;
		} else {
			pick = beforeCursor >= 0 ? "before" : "after";
		}
		if (pick === "before") {
			const entry = ancestors[beforeCursor];
			const id = typeof entry.id === "string" ? entry.id : "";
			const block = renderReadEntry(entry, branchNotes.get(id) ?? null);
			const cost = block.length + 2;
			if (used + cost <= MAX_READ_TOTAL) {
				includedBefore.set(beforeCursor, block);
				used += cost;
				beforeCursor--;
			} else {
				truncated = true;
				beforeCursor = -1;
			}
		} else {
			const entry = descendants[afterCursor];
			const id = typeof entry.id === "string" ? entry.id : "";
			const block = renderReadEntry(entry, branchNotes.get(id) ?? null);
			const cost = block.length + 2;
			if (used + cost <= MAX_READ_TOTAL) {
				includedAfter.set(afterCursor, block);
				used += cost;
				afterCursor++;
			} else {
				truncated = true;
				afterCursor = descendants.length;
			}
		}
	}
	const blocks: string[] = [];
	for (let i = 0; i < ancestors.length; i++) {
		const block = includedBefore.get(i);
		if (block !== undefined) blocks.push(block);
	}
	blocks.push(anchorBlock);
	for (let i = 0; i < descendants.length; i++) {
		const block = includedAfter.get(i);
		if (block !== undefined) blocks.push(block);
	}
	let text = `${headerLine}\n\n${blocks.join("\n\n")}`;
	if (truncated) {
		text += `\n\n… [truncated at 30000 characters; adjust entry_id, before or after to read more]`;
	}
	return ok(text, { session: headerId, entry_id: anchorId, before, after });
}

async function runSearchMode(
	params: JsonRecord,
	ctx: unknown,
	deps: Required<SearchDeps>,
	sessionsRoot: string,
	currentFile: string | null,
): Promise<SearchResult> {
	const rawQuery = params.query;
	if (typeof rawQuery !== "string" || rawQuery.trim().length === 0) {
		return fail("session_search: query is required in search mode and must be a non-empty string.");
	}
	const useRegex = params.regex === true;
	if (params.regex !== undefined && typeof params.regex !== "boolean") {
		return fail("session_search: regex must be a boolean.");
	}
	if (params.include_tools !== undefined && typeof params.include_tools !== "boolean") {
		return fail("session_search: include_tools must be a boolean.");
	}
	const includeTools = params.include_tools === true;
	let regex: RegExp | null = null;
	if (useRegex) {
		try {
			regex = new RegExp(rawQuery, "i");
		} catch (error) {
			return fail(`session_search: invalid regex "${rawQuery}": ${errorMessage(error)}.`);
		}
	}
	const normalizedQuery = normalizeWhitespace(rawQuery);
	if (!useRegex && normalizedQuery.length === 0) {
		return fail("session_search: query is required in search mode and must be a non-empty string.");
	}
	const daysParsed = parseNumberParam(params, "days", DEFAULT_DAYS, { truncate: false });
	if ("error" in daysParsed) return fail(`session_search: ${daysParsed.error}.`);
	const days = daysParsed.value;
	const limitParsed = parseNumberParam(params, "limit", DEFAULT_LIMIT, { min: MIN_LIMIT, max: MAX_LIMIT });
	if ("error" in limitParsed) return fail(`session_search: ${limitParsed.error}.`);
	const limit = limitParsed.value;

	const cwdParam = params.cwd;
	if (cwdParam !== undefined && typeof cwdParam !== "string") {
		return fail("session_search: cwd must be a string.");
	}
	const contextCwd = (ctx as { cwd?: unknown } | null)?.cwd;
	const cwd =
		typeof cwdParam === "string" && cwdParam.length > 0
			? cwdParam
			: typeof contextCwd === "string" && contextCwd.length > 0
				? contextCwd
				: process.cwd();
	const cwdLabel = cwd === "all" ? "all" : resolve(cwd);
	const nowMs = deps.now();

	const candidates = buildCandidates({
		sessionsRoot,
		cwd,
		days,
		nowMs,
		currentFile,
	});
	const shortlistedPaths = await rgShortlist({
		candidates,
		query: useRegex ? rawQuery : normalizedQuery,
		useRegex,
		env: deps.env,
		runRg: deps.spawnRg,
	});
	const shortlistedSet = new Set(shortlistedPaths);
	const shortlisted = candidates.filter((candidate) => shortlistedSet.has(candidate.path));
	const { hits, capCut } = collectHits({
		files: shortlisted,
		normalizedLiteral: normalizedQuery.toLowerCase(),
		regex,
		includeTools,
		limit,
	});
	const daysLabel = days > 0 ? `${days} days` : "unlimited (all ages)";
	const capNote = capCut
		? `\nScan stopped at ${MAX_CANDIDATE_FILES} of ${shortlisted.length} matching files; refine the query for complete coverage.`
		: "";
	if (hits.length === 0) {
		return ok(
			`session_search: 0 hits (cwd: ${cwdLabel}, days: ${daysLabel}; current session excluded).${capNote}`,
			{ hits: 0, cwd: cwdLabel, days, capCut },
		);
	}
	const blocks = hits.map(
		(hit) =>
			`[${hit.timestamp}] session ${hit.sessionId} (entry ${hit.entryId}) ${hit.role}\nfile: ${hit.path}\n  ${hit.snippet}`,
	);
	const first = hits[0];
	let text = blocks.join("\n\n");
	text += `\n\nExpand with: await tool("session_search", mode="read", session="${first.sessionId}", entry_id="${first.entryId}")`;
	text += capNote;
	return ok(text, { hits: hits.length, cwd: cwdLabel, days });
}

function resolveCurrentSessionFile(ctx: unknown): string | null {
	const raw = (ctx as { sessionManager?: { getSessionFile?: () => unknown } } | null)?.sessionManager?.getSessionFile?.();
	return typeof raw === "string" && raw.length > 0 ? resolve(raw) : null;
}

export async function runSearch(
	params: unknown,
	ctx: unknown,
	deps: SearchDeps = {},
): Promise<SearchResult> {
	try {
		const record: JsonRecord = isRecord(params) ? params : {};
		const allowedKeys = new Set(Object.keys(SEARCH_PARAMETERS.properties));
		if (isRecord(params)) {
			for (const key of Object.keys(params)) {
				if (!allowedKeys.has(key)) {
					return fail(
						`session_search: unknown parameter "${key}". Allowed parameters: ${[...allowedKeys].join(", ")}.`,
					);
				}
			}
		}
		const env = deps.env ?? (process.env as Record<string, string | undefined>);
		const now = deps.now ?? Date.now;
		const homedir = deps.homedir ?? osHomedir;
		const spawnRg = deps.spawnRg ?? defaultRunRg;
		const resolvedDeps: Required<SearchDeps> = { env, now, homedir, spawnRg };
		const sessionsRoot = join(agentDirFor(env, homedir), "sessions");
		const currentFile = resolveCurrentSessionFile(ctx);

		const mode = record.mode;
		if (mode !== undefined && mode !== "search" && mode !== "read") {
			return fail('session_search: mode must be "search" or "read".');
		}
		if (
			record.entry_id !== undefined &&
			(typeof record.session !== "string" || record.session.trim().length === 0)
		) {
			return fail(
				"session_search: entry_id requires session (a session id or absolute session file path).",
			);
		}
		const implicitRead =
			mode === undefined && typeof record.session === "string" && record.entry_id !== undefined;
		if (mode === "read" || implicitRead) {
			return runRead(record, sessionsRoot, currentFile);
		}
		return await runSearchMode(record, ctx, resolvedDeps, sessionsRoot, currentFile);
	} catch (error) {
		return fail(`session_search: ${errorMessage(error)}`);
	}
}
