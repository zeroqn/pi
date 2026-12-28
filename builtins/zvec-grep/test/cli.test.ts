import { describe, expect, test } from "bun:test";
import {
	INDEX_TIMEOUT_MS,
	MAX_OUTPUT_CHARS,
	MAX_SEARCH_TIMEOUT_MS,
	RG_TIMEOUT_MS,
	SEARCH_TIMEOUT_MS,
	SERVER_TIMEOUT_MS,
	STATUS_TIMEOUT_MS,
	VERSION_TIMEOUT_MS,
	type Exec,
	boundOutput,
	buildRgArgs,
	buildSearchArgs,
	clampSearchTimeout,
	createZgCli,
	daemonPid,
	ensureServer,
	explainFailure,
	indexBuildArgs,
	indexRepairFor,
	formatRootResults,
	indexWorkspace,
	lastNonEmptyLine,
	parseIndexArgs,
	runAcrossRoots,
	searchTimeoutError,
	serverAction,
	spawnExec,
	styleForVersion,
	tokenizeRgCommand,
	withSearchLimit,
} from "../src/cli.ts";

/** A `zg` that answers `--version` and records everything it was asked to do. */
function fakeZg(options: { version?: string; stdout?: string; stderr?: string; code?: number } = {}) {
	const all: Array<{ args: string[]; cwd: string; timeout: number }> = [];
	const exec: Exec = async (_command, args, execOptions) => {
		all.push({ args, cwd: execOptions.cwd, timeout: execOptions.timeout });
		if (args[0] === "--version") {
			return { stdout: options.version ?? "zvec-grep 0.2.0", stderr: "", code: 0 };
		}
		return { stdout: options.stdout ?? "", stderr: options.stderr ?? "", code: options.code ?? 0 };
	};
	return { all, exec, runs: () => all.filter((call) => call.args[0] !== "--version") };
}

describe("styleForVersion", () => {
	test("0.2.1 is the first modern CLI", () => {
		expect(styleForVersion("zvec-grep 0.2.0")).toBe("legacy");
		expect(styleForVersion("zvec-grep 0.2.1")).toBe("modern");
		expect(styleForVersion("0.2.2")).toBe("modern");
		expect(styleForVersion("0.3.0")).toBe("modern");
		expect(styleForVersion("1.0.0")).toBe("modern");
		expect(styleForVersion("no version here")).toBe("modern");
	});
});

describe("argv", () => {
	test("the legacy generation keeps the `query` subcommand", () => {
		expect(buildSearchArgs("legacy", { query: "where is auth" })).toEqual(["query", "where is auth"]);
		expect(buildSearchArgs("modern", { query: "where is auth" })).toEqual(["where is auth"]);
	});

	test("every search parameter becomes its flag", () => {
		const args = buildSearchArgs("modern", {
			queries: ["a", "b"],
			fts: ["AuthService"],
			vector: ["token refresh"],
			fuse: true,
			limit: 7,
			globs: ["src/**", "!**/*.test.ts"],
			iglobs: ["*.TS"],
			fileTypes: ["ts"],
			excludedFileTypes: ["json"],
			symbolType: "function",
			preferSymbol: true,
			modifiedAfter: "2026-01-01",
			modifiedBefore: "2026-02-01",
			preview: "short",
			refresh: "off",
			mode: "direct",
		});
		expect(args).toEqual([
			"--hybrid", "a", "--hybrid", "b",
			"--fts", "AuthService",
			"--vector", "token refresh",
			"--fuse",
			"--limit", "7",
			"-g", "src/**", "-g", "!**/*.test.ts",
			"--iglob", "*.TS",
			"-t", "ts",
			"-T", "json",
			"--symbol-type", "function",
			"--prefer-symbol",
			"--modified-after", "2026-01-01",
			"--modified-before", "2026-02-01",
			"--preview", "short",
			"--refresh", "off",
			"--mode", "direct",
		]);
	});

	test("a query beginning with - is escaped, and stays last", () => {
		expect(buildSearchArgs("modern", { query: "--weird", limit: 3 })).toEqual([
			"--limit", "3", "--", "--weird",
		]);
	});

	test("managed rg carries the generation's selector", () => {
		expect(buildRgArgs("legacy", ["-n", "x"])).toEqual(["query", "--rg", "-n", "x"]);
		expect(buildRgArgs("modern", ["-n", "x"])).toEqual(["--rg", "-n", "x"]);
	});
});

describe("tokenizeRgCommand", () => {
	test("quotes survive and the leading selector is dropped", () => {
		expect(tokenizeRgCommand("rg -n -F 'loadTheme' -g '*.ts' src").args).toEqual([
			"-n", "-F", "loadTheme", "-g", "*.ts", "src",
		]);
		expect(tokenizeRgCommand("zg --rg -n x").args).toEqual(["-n", "x"]);
		expect(tokenizeRgCommand('rg "two words"').args).toEqual(["two words"]);
		expect(tokenizeRgCommand("").args).toEqual([]);
	});

	test("a trailing pipe into head becomes a bound, not an argument", () => {
		expect(tokenizeRgCommand("rg -n x | head -20")).toEqual({ args: ["-n", "x"], head: 20 });
		expect(tokenizeRgCommand("rg -n x | head -n 5").head).toBe(5);
		expect(tokenizeRgCommand("rg -n x | head -n5").head).toBe(5);
		expect(tokenizeRgCommand("rg -n x | head 5").head).toBe(5);
		expect(tokenizeRgCommand("rg -n x | head").head).toBeUndefined();
	});
});

describe("boundOutput", () => {
	test("head slices lines, and the character bound is the last word", () => {
		expect(boundOutput("a\nb\nc", 2)).toBe("a\nb");
		const long = "x".repeat(MAX_OUTPUT_CHARS + 50);
		const bounded = boundOutput(long);
		expect(bounded.length).toBeGreaterThan(MAX_OUTPUT_CHARS);
		expect(bounded.endsWith(`characters]`)).toBe(true);
		expect(bounded.startsWith("x".repeat(100))).toBe(true);
	});
});

describe("createZgCli", () => {
	test("the binary comes from ZVEC_GREP_BIN, and the style override skips the probe", async () => {
		const { all, exec } = fakeZg();
		const cli = createZgCli({ exec, env: { ZVEC_GREP_BIN: "/custom/zg", ZVEC_GREP_CLI_STYLE: "legacy" } });
		expect(cli.binary).toBe("/custom/zg");
		expect(await cli.style("/tmp")).toBe("legacy");
		expect(all).toHaveLength(0);
	});

	test("the probe answers once for the life of the instance", async () => {
		const { all, exec } = fakeZg({ version: "zvec-grep 0.2.0" });
		const cli = createZgCli({ exec, env: {} });
		expect(await cli.style("/tmp")).toBe("legacy");
		expect(await cli.style("/other")).toBe("legacy");
		expect(all.filter((call) => call.args[0] === "--version")).toHaveLength(1);
	});

	test("a probe that cannot run is modern", async () => {
		const exec: Exec = async () => {
			throw new Error("no zg here");
		};
		expect(await createZgCli({ exec, env: {} }).style("/tmp")).toBe("modern");
	});

	test("run passes the cwd and the timeout through", async () => {
		const { exec, runs } = fakeZg();
		await createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } }).run(["--status"], {
			cwd: "/work",
			timeout: 1234,
		});
		expect(runs()).toEqual([{ args: ["--status"], cwd: "/work", timeout: 1234 }]);
	});
});

describe("runAcrossRoots / formatRootResults", () => {
	test("one run per root, in order, each in its own cwd", async () => {
		const { exec, runs } = fakeZg({ stdout: "hit" });
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		const outcomes = await runAcrossRoots(cli, ["/a", "/b"], ["--rg", "x"], undefined, RG_TIMEOUT_MS);
		expect(runs()).toEqual([
			{ args: ["--rg", "x"], cwd: "/a", timeout: RG_TIMEOUT_MS },
			{ args: ["--rg", "x"], cwd: "/b", timeout: RG_TIMEOUT_MS },
		]);
		expect(outcomes.map((outcome) => outcome.root)).toEqual(["/a", "/b"]);
	});

	test("a partial failure is text; a total failure is counted", async () => {
		const partial = formatRootResults(
			"zvec-grep search",
			[
				{ root: "/a", result: { stdout: "hit\n", stderr: "", code: 0 } },
				{ root: "/b", result: { stdout: "", stderr: "no index", code: 3 } },
			],
			{ header: true },
		);
		expect(partial.failed).toBe(1);
		expect(partial.text).toBe("### /a\nhit\n\n### /b\nzvec-grep search failed (exit 3).\nno index");

		const total = formatRootResults(
			"zvec-grep rg",
			[{ root: "/a", result: { stdout: "", stderr: "boom", code: 1 } }],
			{ header: false },
		);
		expect(total.failed).toBe(1);
		expect(total.text).toBe("zvec-grep rg failed (exit 1).\nboom");
	});

	test("a non-search timeout is clamped down to the 60s ceiling, not extended", async () => {
		const { exec, runs } = fakeZg({ stdout: "hit" });
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		await runAcrossRoots(cli, ["/a"], ["--rg", "x"], undefined, 600_000);
		expect(runs()[0]?.timeout).toBe(60_000);
	});

	test("a timeout in any root throws RuntimeError with no partial result and no retry", async () => {
		const calls: string[] = [];
		const exec: Exec = async (_command, _args, options) => {
			calls.push(options.cwd);
			if (options.cwd === "/slow") return { stdout: "slow partial", stderr: "", code: 1, timedOut: true };
			return { stdout: "hit-a", stderr: "", code: 0 };
		};
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		let error: Error | undefined;
		try {
			await runAcrossRoots(cli, ["/fast", "/slow"], ["--rg", "x"], undefined, SEARCH_TIMEOUT_MS);
		} catch (caught) {
			error = caught as Error;
		}
		expect(error?.name).toBe("RuntimeError");
		expect(error?.message).toContain("60 seconds");
		expect(error?.message).not.toContain("hit-a");
		expect(error?.message).not.toContain("slow partial");
		expect(calls).toEqual(["/fast", "/slow"]);
	});

	test("the deadline rejects even when an executor ignores its timeout", async () => {
		let calls = 0;
		const exec: Exec = async () => {
			calls += 1;
			return new Promise(() => {});
		};
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		const started = Date.now();
		let error: Error | undefined;
		try {
			await withSearchLimit(() => cli.run(["--rg", "x"], { cwd: "/a", timeout: 60_000 }), {
				timeout: 40,
				route: "zvec_grep_rg",
			});
		} catch (caught) {
			error = caught as Error;
		}
		expect(error?.name).toBe("RuntimeError");
		expect(error?.message).toContain("zvec_grep_rg");
		expect(Date.now() - started).toBeLessThan(2_000);
		expect(calls).toBe(1);
	});

	test("an empty success is a result, not an error", () => {
		const { text, failed } = formatRootResults(
			"zvec-grep search",
			[{ root: "/a", result: { stdout: "   ", stderr: "", code: 0 } }],
			{ header: false },
		);
		expect(failed).toBe(0);
		expect(text).toBe("(no results)");
	});
});

describe("commands", () => {
	test("parseIndexArgs reads the flags it documents", () => {
		expect(parseIndexArgs("--rebuild --root /w local/potion")).toEqual({
			rebuild: true,
			drop: false,
			root: "/w",
			model: "local/potion",
		});
		expect(parseIndexArgs("--drop")).toEqual({ rebuild: false, drop: true, root: undefined, model: undefined });
		expect(parseIndexArgs("")).toEqual({ rebuild: false, drop: false, root: undefined, model: undefined });
	});

	test("serverAction follows the generation", async () => {
		const { exec, runs } = fakeZg();
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "legacy" } });
		await serverAction(cli, "legacy", "on", "/work");
		await serverAction(cli, "modern", "off", "/work");
		expect(runs().map((call) => call.args)).toEqual([["server", "on"], ["--server", "off"]]);
	});

	test("lastNonEmptyLine ignores trailing blank lines", () => {
		expect(lastNonEmptyLine("a\n\n  \nb\n\n")).toBe("b");
		expect(lastNonEmptyLine("")).toBe("");
	});
});

describe("spawnExec", () => {
	test("captures stdout and the exit code", async () => {
		const result = await spawnExec(
			process.execPath,
			["-e", "process.stdout.write('hello'); process.exit(3)"],
			{ cwd: process.cwd(), timeout: 20_000 },
		);
		expect(result.stdout).toBe("hello");
		expect(result.code).toBe(3);
	});

	test("a missing binary is a failure with the reason in stderr", async () => {
		const result = await spawnExec("/nonexistent/zg-does-not-exist", [], {
			cwd: process.cwd(),
			timeout: 5_000,
		});
		expect(result.code).not.toBe(0);
		expect(result.stderr).toContain("/nonexistent/zg-does-not-exist");
	});

	test("a timeout is a failure, not a short success", async () => {
		const result = await spawnExec(
			process.execPath,
			["-e", "setTimeout(() => {}, 60000)"],
			{ cwd: process.cwd(), timeout: 300 },
		);
		expect(result.code).not.toBe(0);
	});

	test("a timed-out process returns no partial stdout and is marked timedOut", async () => {
		const result = await spawnExec(
			process.execPath,
			["-e", "process.stdout.write('partial result'); setTimeout(() => {}, 60000)"],
			{ cwd: process.cwd(), timeout: 150 },
		);
		expect(result.code).not.toBe(0);
		expect(result.timedOut).toBe(true);
		expect(result.stdout).toBe("");
	});

	test("both search routes are capped at 60 seconds and stricter timeouts are preserved", () => {
		expect(SEARCH_TIMEOUT_MS).toBe(60_000);
		expect(RG_TIMEOUT_MS).toBe(60_000);
		expect(MAX_SEARCH_TIMEOUT_MS).toBe(60_000);
		expect(clampSearchTimeout()).toBe(60_000);
		expect(clampSearchTimeout(0)).toBe(60_000);
		expect(clampSearchTimeout(10 * 60_000)).toBe(60_000);
		expect(clampSearchTimeout(300)).toBe(300);
		expect(VERSION_TIMEOUT_MS).toBe(15_000);
		expect(STATUS_TIMEOUT_MS).toBe(30_000);
		expect(SERVER_TIMEOUT_MS).toBe(30_000);
		expect(INDEX_TIMEOUT_MS).toBe(60 * 60 * 1000);
	});

	test("the timeout error is an actionable RuntimeError", () => {
		const error = searchTimeoutError();
		expect(error.name).toBe("RuntimeError");
		expect(error.message).toContain("60 seconds");
		expect(error.message).toContain("Do not retry the same search");
		expect(error.message).toContain("no partial results");
		expect(error.message).toContain("zvec_grep_rg");
		expect(error.message).toContain("zvec_grep_search");
		expect(error.message).toContain("Narrow");
	});
});

/** The storage engine's refusal, as the Rust zg prints it: one SQL line, no carriage control. */
const NOT_LIKE_REFUSAL =
	"[ERROR 2026-10-14 15:10:00 138656762556672 sqlengine_impl.cc:297] parse filter failed. reason:[syntax error [1 354 no viable alternative at input 'file_nameNOTLIKE']] filter:[((file_name NOT LIKE '%.cts' OR file_name = '.cts') AND (file_name NOT LIKE '%.mts' OR file_name = '.mts'))]";

/** The manifest refusal, as the Rust zg prints it (zg-engine's `rebuild_required`). */
const MANIFEST_REFUSAL =
	"error[ZG.ENGINE.STORAGE_FAILURE]: unsupported index version missing; expected 2; rebuild the index with `zg --index --rebuild`";

describe("indexWorkspace", () => {
	test("drops the seed and re-runs, but only when the engine refused the manifest", async () => {
		const runs: string[][] = [];
		const exec: Exec = async (_command, args) => {
			runs.push(args);
			return runs.length === 1
				? { stdout: "", stderr: MANIFEST_REFUSAL, code: 1 }
				: { stdout: "Workspace index", stderr: "", code: 0 };
		};
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		let discards = 0;
		const result = await indexWorkspace(cli, ["--index"], {
			cwd: "/w",
			timeout: 5000,
			discardSeed: () => {
				discards += 1;
				return true;
			},
		});
		expect(result).toEqual({ stdout: "Workspace index", stderr: "", code: 0 });
		expect(runs).toEqual([["--index"], ["--index"]]);
		expect(discards).toBe(1);
	});

	test("an ordinary index failure is reported as it is, with the seed untouched", async () => {
		const { exec, runs } = fakeZg({ stderr: "no space left on device", code: 1 });
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		let discards = 0;
		const result = await indexWorkspace(cli, ["--index"], {
			cwd: "/w",
			timeout: 5000,
			discardSeed: () => {
				discards += 1;
				return true;
			},
		});
		expect(result.stderr).toBe("no space left on device");
		expect(runs()).toHaveLength(1);
		expect(discards).toBe(0);
	});

	test("a refusal with no seed to drop stays a failure, and without a callback nothing is retried", async () => {
		const { exec, runs } = fakeZg({ stderr: MANIFEST_REFUSAL, code: 1 });
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		const kept = await indexWorkspace(cli, ["--index"], { cwd: "/w", timeout: 5000, discardSeed: () => false });
		expect(kept.code).toBe(1);
		const bare = await indexWorkspace(cli, ["--index"], { cwd: "/w", timeout: 5000 });
		expect(bare.code).toBe(1);
		expect(runs()).toHaveLength(2);
	});

	test("a success is not inspected at all", async () => {
		const { exec, runs } = fakeZg({ stdout: "indexed", code: 0 });
		const cli = createZgCli({ exec, env: { ZVEC_GREP_CLI_STYLE: "modern" } });
		let discards = 0;
		const result = await indexWorkspace(cli, ["--index"], {
			cwd: "/w",
			timeout: 5000,
			discardSeed: () => {
				discards += 1;
				return true;
			},
		});
		expect(result.stdout).toBe("indexed");
		expect(runs()).toHaveLength(1);
		expect(discards).toBe(0);
	});
});

describe("spawnExec", () => {
	test("a root that does not exist is named as the directory, not as a missing zg", async () => {
		const result = await spawnExec("zg", ["--hybrid", "x"], { cwd: "/definitely/not/here", timeout: 5000 });
		expect(result.code).toBe(1);
		expect(result.stderr).toContain("working directory does not exist: /definitely/not/here");
		// The kernel's own message ("spawn zg ENOENT") would send a reader after the binary.
		expect(result.stderr).not.toContain("spawn zg ENOENT");
	});

	test("a missing binary still reports the binary", async () => {
		const result = await spawnExec("/definitely/not/a/binary", [], { cwd: "/", timeout: 5000 });
		expect(result.code).toBe(1);
		expect(result.stderr).toContain("ENOENT");
		expect(result.stderr).not.toContain("working directory");
	});
});

describe("explainFailure", () => {
	test("the engine's filter refusal becomes the negated-glob route, with its own line bounded", () => {
		const explained = explainFailure(NOT_LIKE_REFUSAL);
		expect(explained).toContain("excluded_file_types");
		expect(explained).toContain('globs=["!*.ts"]');
		expect(explained).toContain("zg said: [ERROR");
		const last = explained.split("\n").pop()!;
		expect(last.length).toBeLessThanOrEqual("zg said: ".length + 200);
	});

	test("anything else is handed back unchanged", () => {
		expect(explainFailure("no index")).toBe("no index");
		expect(explainFailure("parse filter failed")).toBe("parse filter failed");
	});

	test("a search failure carrying it is explained through formatRootResults too", () => {
		const { text } = formatRootResults(
			"zvec-grep search",
			[{ root: "/a", result: { stdout: "", stderr: NOT_LIKE_REFUSAL, code: 1 } }],
			{ header: false },
		);
		expect(text).toContain('globs=["!*.ts"]');
		// Only the engine's own line, and only its head: the SQL tail never reaches the cell.
		expect(text).not.toContain("OR file_name = '.mts'");
	});
});

/** A `zg` whose reply is chosen per argv, so the daemon handshake can be driven. */
function serverZg(replies: Array<{ match: string; stdout?: string; stderr?: string; code?: number }>) {
	const seen: string[][] = [];
	const exec: Exec = async (_command, args) => {
		if (args[0] === "--version") return { stdout: "0.3.0", stderr: "", code: 0 };
		seen.push(args);
		for (const reply of replies) {
			if (args.join(" ").includes(reply.match)) {
				return { stdout: reply.stdout ?? "", stderr: reply.stderr ?? "", code: reply.code ?? 0 };
			}
		}
		return { stdout: "", stderr: "", code: 0 };
	};
	return { exec, seen };
}

describe("the shared daemon", () => {
	test("a daemon already answering is reused: no `on`, and its PID is reported", async () => {
		const zg = serverZg([
			{ match: "--server status", stdout: "Server: ready\nPID: 4312\nURL: http://127.0.0.1:7999/mcp\n", code: 0 },
		]);
		const cli = createZgCli({ exec: zg.exec, env: {} });
		const state = await ensureServer(cli, "modern", "/ws");
		expect(state).toEqual({ ready: true, started: false, detail: "on (PID 4312)" });
		expect(zg.seen).toEqual([["--server", "status", "--check-ready"]]);
	});

	test("a cold machine is started, and the starter says so", async () => {
		const zg = serverZg([
			{ match: "--check-ready", stderr: "", code: 1 },
			{ match: "--server on", stdout: "Server: ready\nPID: 9001\n", code: 0 },
		]);
		const cli = createZgCli({ exec: zg.exec, env: {} });
		const state = await ensureServer(cli, "modern", "/ws");
		expect(state).toEqual({ ready: true, started: true, detail: "on (PID 9001)" });
		expect(zg.seen).toEqual([["--server", "status", "--check-ready"], ["--server", "on"]]);
	});

	test("a start that fails reports the CLI's own line", async () => {
		const zg = serverZg([
			{ match: "--check-ready", code: 1 },
			{ match: "--server on", stderr: "Error: server address 127.0.0.1:7999 is already in use", code: 1 },
		]);
		const cli = createZgCli({ exec: zg.exec, env: {} });
		const state = await ensureServer(cli, "modern", "/ws");
		expect(state.ready).toBe(false);
		expect(state.detail).toContain("already in use");
	});

	test("the legacy generation has no --check-ready, so its printed state is read", async () => {
		const zg = serverZg([
			{ match: "server status", stdout: "Server: ready\n", code: 0 },
		]);
		const cli = createZgCli({ exec: zg.exec, env: {} });
		const state = await ensureServer(cli, "legacy", "/ws");
		expect(state).toEqual({ ready: true, started: false, detail: "on" });
		expect(zg.seen).toEqual([["server", "status"]]);
	});

	test("the PID is read from a status answer, and its absence is not an error", () => {
		expect(daemonPid("Server: ready\nPID: 41\n")).toBe("41");
		expect(daemonPid("Server: stopped\n")).toBeUndefined();
	});
});

describe("a background build", () => {
	test("argv carries the generation, the model and the rebuild flag", () => {
		expect(indexBuildArgs("modern")).toEqual(["--index"]);
		expect(indexBuildArgs("legacy")).toEqual(["index"]);
		expect(indexBuildArgs("modern", { model: "local/potion-code-16m-v2" })).toEqual([
			"--index", "--embedding", "local/potion-code-16m-v2",
		]);
		expect(indexBuildArgs("modern", { rebuild: true })).toEqual(["--index", "--rebuild"]);
	});

	test("a failed search is classified by what the engine said", () => {
		expect(indexRepairFor("No index found in /ws. Run `zg --index --embedding <model>` to build it")).toEqual({
			rebuild: false,
		});
		expect(
			indexRepairFor(
				"This index is incompatible with the current version of zg.\n\nRebuild the index for /ws to continue: zrg --index --rebuild /ws",
			),
		).toEqual({ rebuild: true });
		expect(indexRepairFor("unsupported index version 1; rebuild the index with `zg --index --rebuild`")).toEqual({
			rebuild: true,
		});
		expect(indexRepairFor("connection refused")).toBeUndefined();
		expect(indexRepairFor("no index")).toBeUndefined();
	});
});
