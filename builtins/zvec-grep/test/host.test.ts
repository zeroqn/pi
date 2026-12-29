import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { RG_TIMEOUT_MS, SEARCH_TIMEOUT_MS, type Exec, createZgCli, spawnExec } from "../src/cli.ts";
import { createZvecGrepHost } from "../src/host.ts";
import { ZVEC_GREP_GUIDELINES } from "../index.ts";

/**
 * `ZVEC_GREP_PI_WORKSPACE` is pinned for every test in this file: the default-root cases then resolve
 * against a scratch directory instead of reading whatever a machine happens to have configured.
 */
const ENV_KEYS = [
	"ZVEC_GREP_PI_ROOTS",
	"ZVEC_GREP_PI_WORKSPACE",
	"ZVEC_GREP_EMBEDDING",
	"ZVEC_GREP_PI_AUTOINDEX",
] as const;
const saved = new Map<string, string | undefined>();
let workspace = "";
const dirs: string[] = [];

beforeEach(() => {
	for (const key of ENV_KEYS) {
		saved.set(key, process.env[key]);
		delete process.env[key];
	}
	workspace = mkdtempSync(join(tmpdir(), "zvec-ws-"));
	dirs.push(workspace);
	process.env.ZVEC_GREP_PI_WORKSPACE = workspace;
});

afterEach(() => {
	for (const key of ENV_KEYS) {
		const value = saved.get(key);
		if (value === undefined) delete process.env[key];
		else process.env[key] = value;
	}
	for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

type Reply = { stdout?: string; stderr?: string; code?: number; timedOut?: boolean };

function harness(
	options: {
		style?: "legacy" | "modern";
		reply?: Reply;
		perRoot?: Record<string, Reply>;
		signal?: () => AbortSignal | undefined;
		autoIndex?: boolean;
		startBuild?: (root: string, build: { rebuild: boolean }) => Promise<{ args: string[]; pid?: number }>;
	} = {},
) {
	const calls: Array<{ args: string[]; cwd: string; timeout: number; signal?: AbortSignal }> = [];
	const exec: Exec = async (_command, args, execOptions) => {
		if (args[0] === "--version") return { stdout: "zvec-grep 0.2.0", stderr: "", code: 0 };
		calls.push({ args, cwd: execOptions.cwd, timeout: execOptions.timeout, signal: execOptions.signal });
		const reply = options.perRoot?.[execOptions.cwd] ?? options.reply ?? {};
		return {
			stdout: reply.stdout ?? "",
			stderr: reply.stderr ?? "",
			code: reply.code ?? 0,
			...(reply.timedOut ? { timedOut: true } : {}),
		};
	};
	const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: options.style ?? "legacy" } });
	const progress: string[] = [];
	const builds: Array<{ root: string; rebuild: boolean }> = [];
	const host = createZvecGrepHost({
		cwd: "/session/dir",
		cli,
		progress: (text) => progress.push(text),
		autoIndex: () => options.autoIndex ?? true,
		startBuild: async (root, build) => {
			if (options.startBuild) return options.startBuild(root, build);
			builds.push({ root, rebuild: build.rebuild });
			return { args: ["--index"], pid: 4242 };
		},
		...(options.signal ? { signal: options.signal } : {}),
	});
	return { builds, calls, host, progress };
}

/** The error a call raised, so its Python name can be asserted (monty maps by `.name`). */
async function raised(call: () => Promise<unknown>): Promise<Error> {
	try {
		await call();
	} catch (error) {
		return error as Error;
	}
	throw new Error("expected the call to raise");
}

describe("the boundary", () => {
	test("the names are the tool names, because monty binds by `.name`", () => {
		const { host } = harness();
		expect(Object.keys(host).sort()).toEqual(["zvec_grep_rg", "zvec_grep_search"]);
		expect(host.zvec_grep_search.name).toBe("zvec_grep_search");
		expect(host.zvec_grep_rg.name).toBe("zvec_grep_rg");
	});
});

describe("zvec_grep_search", () => {
	test("keyword arguments become the legacy argv, run in the workspace, and come back as text", async () => {
		const { calls, host, progress } = harness({ reply: { stdout: "1. src/a.ts:12 auth\n" } });
		const text = await host.zvec_grep_search({ query: "where is auth", limit: 7 } as never);
		expect(text).toBe("1. src/a.ts:12 auth");
		expect(calls).toHaveLength(1);
		expect(calls[0]!.args).toEqual(["query", "--limit", "7", "where is auth"]);
		expect(calls[0]!.cwd).toBe(workspace);
		expect(calls[0]!.timeout).toBeGreaterThan(0);
		expect(calls[0]!.timeout).toBeLessThanOrEqual(SEARCH_TIMEOUT_MS);
		expect(progress).toEqual(["Searching the indexed workspace…"]);
	});

	test("the modern generation has no `query` subcommand", async () => {
		const { calls, host } = harness({ style: "modern" });
		await host.zvec_grep_search({ query: "x" } as never);
		expect(calls[0]!.args).toEqual(["x"]);
	});

	test("a bare positional is the query", async () => {
		const { calls, host } = harness();
		await host.zvec_grep_search("where is auth" as never);
		expect(calls[0]!.args).toEqual(["query", "where is auth"]);
	});

	test("every query group is passed through, in the order the flags expect", async () => {
		const { calls, host } = harness();
		await host.zvec_grep_search({
			queries: ["a", "b"],
			fts: ["AuthService"],
			vector: ["token refresh"],
			fuse: true,
			limit: 3,
			globs: ["src/**"],
			file_types: ["ts"],
			symbol_type: "function",
			prefer_symbol: true,
			modified_after: "2026-01-01",
			preview: "short",
			refresh: "off",
			mode: "direct",
		} as never);
		expect(calls[0]!.args).toEqual([
			"query",
			"--hybrid", "a", "--hybrid", "b",
			"--fts", "AuthService",
			"--vector", "token refresh",
			"--fuse",
			"--limit", "3",
			"-g", "src/**",
			"-t", "ts",
			"--symbol-type", "function",
			"--prefer-symbol",
			"--modified-after", "2026-01-01",
			"--preview", "short",
			"--refresh", "off",
			"--mode", "direct",
		]);
	});

	test("the tool's camelCase spelling is accepted as an alias", async () => {
		const { calls, host } = harness();
		await host.zvec_grep_search({ query: "x", fileTypes: ["ts"], preferSymbol: true } as never);
		await host.zvec_grep_search({ query: "x", file_types: ["ts"], prefer_symbol: true } as never);
		expect(calls[0]!.args).toEqual(calls[1]!.args);
		expect(calls[0]!.args).toEqual(["query", "-t", "ts", "--prefer-symbol", "x"]);
	});

	test("roots fan out, in the caller's order, and say which root each result came from", async () => {
		const { calls, host } = harness({
			perRoot: { "/a": { stdout: "hit-a" }, "/b": { stderr: "no index", code: 2 } },
		});
		const text = await host.zvec_grep_search({ query: "x", roots: ["/a", "/b"] } as never);
		expect(calls.map((call) => call.cwd)).toEqual(["/a", "/b"]);
		expect(text).toBe("### /a\nhit-a\n\n### /b\nzvec-grep search failed (exit 2).\nno index");
	});

	test("a partial failure is text; a total failure raises RuntimeError", async () => {
		const partial = harness({ perRoot: { "/a": { stdout: "hit-a" }, "/b": { stderr: "no index", code: 2 } } });
		expect(typeof (await partial.host.zvec_grep_search({ query: "x", roots: ["/a", "/b"] } as never))).toBe("string");

		const total = harness({ reply: { stderr: "no index", code: 2 } });
		const error = await raised(() => total.host.zvec_grep_search({ query: "x" } as never));
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("no index");
	});

	test("an empty success comes back as text, not as an error", async () => {
		const { host } = harness({ reply: { stdout: "" } });
		expect(await host.zvec_grep_search({ query: "x" } as never)).toBe("(no results)");
	});

	test("an engine that cannot filter excluded types says so, instead of echoing its SQL", async () => {
		// Measured against the Rust zg: `-T ts` fails in the storage engine, which cannot parse the NOT
		// LIKE filter the CLI builds for it. The parameter is not dropped silently — the caller is told
		// what to pass instead, and so is the model, through the guideline that names the same route.
		const { host } = harness({
			reply: {
				code: 1,
				stderr:
					"[ERROR 2026-10-14 15:10:00 138656762556672 sqlengine_impl.cc:297] parse filter failed. reason:[syntax error [1 354 no viable alternative at input 'file_nameNOTLIKE']]",
			},
		});
		const error = await raised(() =>
			host.zvec_grep_search({ query: "x", excluded_file_types: ["ts"] } as never),
		);
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain('globs=["!*.ts"]');
		expect(ZVEC_GREP_GUIDELINES.join(" ")).toContain('globs=["!*.ts"]');
	});
});

describe("zvec_grep_rg", () => {
	test("the command is tokenized, never shelled, and the head bound is honoured", async () => {
		const { calls, host } = harness({ reply: { stdout: "l1\nl2\nl3\nl4" } });
		const text = await host.zvec_grep_rg("rg -n -F loadTheme -g '*.ts' src | head -2" as never);
		expect(calls).toHaveLength(1);
		expect(calls[0]!.args).toEqual(["query", "--rg", "-n", "-F", "loadTheme", "-g", "*.ts", "src"]);
		expect(calls[0]!.cwd).toBe(workspace);
		expect(calls[0]!.timeout).toBeGreaterThan(0);
		expect(calls[0]!.timeout).toBeLessThanOrEqual(RG_TIMEOUT_MS);
		expect(text).toBe("l1\nl2");
	});

	test("a command that is only a pipe is refused", async () => {
		const { host } = harness();
		const error = await raised(() => host.zvec_grep_rg("| head -5" as never));
		expect(error.name).toBe("ValueError");
	});

	test("no command at all is refused", async () => {
		const { host } = harness();
		expect((await raised(() => host.zvec_grep_rg({} as never))).name).toBe("ValueError");
	});
});

describe("the 60-second search limit", () => {
	test("zvec_grep_search raises an actionable RuntimeError, returned no partial results, and did not retry or start a build", async () => {
		const { builds, calls, host } = harness({
			reply: { stdout: "partial hits from a slow index", stderr: "timed out after 60000 ms", code: 1, timedOut: true },
		});
		const error = await raised(() => host.zvec_grep_search({ query: "x" } as never));
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("60 seconds");
		expect(error.message).toContain("Do not retry the same search");
		expect(error.message).toContain("no partial results");
		expect(error.message).toContain("zvec_grep_search");
		expect(error.message).not.toContain("partial hits");
		expect(calls).toHaveLength(1);
		expect(builds).toHaveLength(0);
	});

	test("a timeout in one root beats another root's success, with no partial text", async () => {
		const { host } = harness({
			perRoot: {
				"/fast": { stdout: "hit-a", code: 0 },
				"/slow": { stdout: "slow partial", code: 1, timedOut: true },
			},
		});
		const error = await raised(() =>
			host.zvec_grep_search({ query: "x", roots: ["/fast", "/slow"] } as never),
		);
		expect(error.name).toBe("RuntimeError");
		expect(error.message).not.toContain("hit-a");
		expect(error.message).not.toContain("slow partial");
	});

	test("zvec_grep_rg meets the same ceiling, error and no-retry rule", async () => {
		const { calls, host } = harness({
			reply: { stdout: "partial line", stderr: "timed out after 60000 ms", code: 1, timedOut: true },
		});
		const error = await raised(() => host.zvec_grep_rg("rg -n -F x" as never));
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("60 seconds");
		expect(error.message).toContain("Do not retry the same search");
		expect(error.message).toContain("zvec_grep_rg");
		expect(error.message).not.toContain("partial line");
		expect(calls).toHaveLength(1);
	});

	test("both routes hand the executor the 60-second bound", async () => {
		const { calls, host } = harness({ reply: { stdout: "hit" } });
		await host.zvec_grep_search({ query: "x" } as never);
		await host.zvec_grep_rg("rg -n -F x" as never);
		expect(calls).toHaveLength(2);
		expect(calls[0]!.timeout).toBeGreaterThan(0);
		expect(calls[0]!.timeout).toBeLessThanOrEqual(SEARCH_TIMEOUT_MS);
		expect(calls[1]!.timeout).toBeGreaterThan(0);
		expect(calls[1]!.timeout).toBeLessThanOrEqual(RG_TIMEOUT_MS);
		expect(SEARCH_TIMEOUT_MS).toBe(60_000);
		expect(RG_TIMEOUT_MS).toBe(60_000);
	});

	test("the model-visible guidance states the non-extendable 60-second limit and no-retry rule", () => {
		expect(ZVEC_GREP_GUIDELINES.join(" ")).toContain("60-second");
		expect(ZVEC_GREP_GUIDELINES.join(" ")).toContain("do not retry");
		expect(ZVEC_GREP_GUIDELINES.join(" ")).toContain("zvec_grep_rg");
	});
});

describe("what the boundary refuses", () => {
	test("an unknown parameter is a ValueError that names it", async () => {
		const { host } = harness();
		const error = await raised(() => host.zvec_grep_search({ query: "x", limit: 3, queryGroup: "y" } as never));
		expect(error.name).toBe("ValueError");
		expect(error.message).toBe('zvec_grep_search: unknown parameter "queryGroup"');
	});

	test("a wrong type is a TypeError, and nothing runs", async () => {
		const { calls, host } = harness();
		const error = await raised(() => host.zvec_grep_search({ query: "x", limit: "7" } as never));
		expect(error.name).toBe("TypeError");
		expect(error.message).toContain('"limit" must be a finite number');
		expect(calls).toHaveLength(0);
	});

	test("an enum value outside the set is a ValueError that lists the set", async () => {
		const { host } = harness();
		const error = await raised(() => host.zvec_grep_search({ query: "x", preview: "medium" } as never));
		expect(error.name).toBe("ValueError");
		expect(error.message).toBe('zvec_grep_search: "preview" must be one of none, short, full');
	});

	test("a dict from the cell is a wrong type, not a silent drop", async () => {
		// monty maps a Python dict to a JS `Map`, which is why ask-user-question needs `fromMonty`.
		// Nothing here takes a dict, so the boundary refuses one instead of reading it wrong.
		const { host } = harness();
		const error = await raised(() =>
			host.zvec_grep_search({ query: new Map([["a", "b"]]) } as never),
		);
		expect(error.name).toBe("TypeError");
	});

	test("two positionals are refused", async () => {
		const { host } = harness();
		expect((await raised(() => host.zvec_grep_search("a", "b" as never))).name).toBe("ValueError");
	});

	test("a search with no query at all is refused before anything runs", async () => {
		const { calls, host } = harness();
		const error = await raised(() => host.zvec_grep_search({ limit: 5 } as never));
		expect(error.name).toBe("ValueError");
		expect(error.message).toContain("at least one of query, queries, fts or vector");
		expect(calls).toHaveLength(0);
	});
});


describe("the run's signal (long-work ticket 08)", () => {
	test("hands the executor the run's signal, and nothing when the kernel publishes none", async () => {
		// The kernel's reader, as a session's handle answers it. `undefined` is the honest answer between
		// cells, and a contributor must not read it as "never aborted".
		const controller = new AbortController();
		const withSignal = harness({ signal: () => controller.signal, reply: { stdout: "hit" } });
		await withSignal.host.zvec_grep_rg({ command: "rg -n -F hit" });
		expect(withSignal.calls[0]?.signal).toBe(controller.signal);

		const without = harness({ reply: { stdout: "hit" } });
		await without.host.zvec_grep_rg({ command: "rg -n -F hit" });
		expect(without.calls[0]?.signal).toBeUndefined();
	});

	test("the executor the extension ships kills the process group at the abort", async () => {
		// `spawnExec` is the extension's own executor — the call `pi.exec` makes, without pi — so this is
		// the real thing rather than a fake: a shell that would outlive the turn, killed by the signal a
		// handler hands it. `timeout: 0` is the unbounded case, so the abort is the only thing that can
		// kill it.
		const dir = mkdtempSync(join(tmpdir(), "zvec-sig-"));
		dirs.push(dir);
		const pidFile = join(dir, "pid");
		const controller = new AbortController();
		const running = spawnExec("bash", ["-lc", `echo $$ >> ${pidFile}; sleep 60`], {
			cwd: dir,
			timeout: 0,
			signal: controller.signal,
		});
		let pid = 0;
		for (let waited = 0; waited < 300 && pid === 0; waited += 10) {
			try {
				pid = Number(readFileSync(pidFile, "utf8").trim().split("\n")[0]);
			} catch {
				/* not written yet */
			}
			if (!Number.isFinite(pid)) pid = 0;
			await new Promise((resolve) => setTimeout(resolve, 10));
		}
		expect(pid).toBeGreaterThan(0);
		controller.abort();
		await running;
		// The kill is a signal (SIGTERM, escalating to SIGKILL after five seconds), so the process is
		// reaped a moment after it is sent.
		const alive = () => {
			try {
				process.kill(pid, 0);
				return true;
			} catch {
				return false;
			}
		};
		for (let waited = 0; waited < 3000 && alive(); waited += 50) await new Promise((resolve) => setTimeout(resolve, 50));
		expect(alive()).toBe(false);
	});
});

describe("index on demand", () => {
	const NO_INDEX = {
		code: 1,
		stderr:
			"Error[ZG.ENGINE.NOT_FOUND]: No index found in /ws. Run `zg --index --embedding <model>` to build it, then retry the query.",
	};

	test("a search with no index starts a build and says so, instead of failing", async () => {
		const { builds, host, progress } = harness({ reply: NO_INDEX });
		const text = await host.zvec_grep_search({ query: "where is auth" } as never);
		expect(builds).toEqual([{ root: workspace, rebuild: false }]);
		expect(text).toContain("no usable index");
		expect(text).toContain("nothing is indexed there yet");
		expect(text).toContain("pid 4242");
		expect(text).toContain("zvec_grep_rg");
		expect(text).not.toContain("Error[ZG.ENGINE.NOT_FOUND]");
		expect(progress).toContain("Starting an index build…");
	});

	test("the build is requested once per root, not once per search", async () => {
		const { builds, host } = harness({ reply: NO_INDEX });
		await host.zvec_grep_search({ query: "a" } as never);
		const second = await host.zvec_grep_search({ query: "b" } as never);
		expect(builds).toHaveLength(1);
		expect(second).toContain("still running");
	});

	test("an index another zg version wrote is rebuilt, not just built", async () => {
		const { builds, host } = harness({
			reply: {
				code: 1,
				stderr:
					"This index is incompatible with the current version of zg.\n\nRebuild the index for /ws to continue:\n  zg --index --rebuild /ws",
			},
		});
		await host.zvec_grep_search({ query: "x" } as never);
		expect(builds).toEqual([{ root: workspace, rebuild: true }]);
	});

	test("a failure that is not about the index still raises", async () => {
		const { builds, host } = harness({ reply: { code: 2, stderr: "connection refused" } });
		const error = await raised(() => host.zvec_grep_search({ query: "x" } as never));
		expect(error.name).toBe("RuntimeError");
		expect(builds).toHaveLength(0);
	});

	test("with implicit indexing off, the old refusal stands", async () => {
		const { builds, host } = harness({ reply: NO_INDEX, autoIndex: false });
		const error = await raised(() => host.zvec_grep_search({ query: "x" } as never));
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("No index found");
		expect(builds).toHaveLength(0);
	});

	test("one indexed root answers while the other starts its build", async () => {
		const { builds, host } = harness({ perRoot: { "/a": { stdout: "hit-a" }, "/b": NO_INDEX } });
		const text = await host.zvec_grep_search({ query: "x", roots: ["/a", "/b"] } as never);
		expect(builds).toEqual([{ root: "/b", rebuild: false }]);
		expect(text.startsWith("### /a\nhit-a")).toBe(true);
		expect(text).toContain("no usable index for /b");
	});

	test("the shipped seam is what starts the build: binary, argv, detached default", async () => {
		const seen: Array<{ command: string; args: string[]; cwd: string }> = [];
		const { host } = harness({
			reply: NO_INDEX,
			style: "modern",
			startBuild: async (root, build) => {
				seen.push({ command: "zg", args: ["--index", ...(build.rebuild ? ["--rebuild"] : [])], cwd: root });
				return { args: ["--index"], pid: 7 };
			},
		});
		await host.zvec_grep_search({ query: "x" } as never);
		expect(seen).toEqual([{ command: "zg", args: ["--index"], cwd: workspace }]);
	});
});
