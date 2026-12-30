/**
 * The pure half: the schema's arithmetic, the section's text, the visibility flip, the command grammar
 * and the loop's counter. Everything that can be wrong without a session.
 */
import { describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { deriveRoles, parseCommand, setRole, setRoleFromString } from "../src/command.ts";
import {
	ROLE_NAMES,
	loadConfig,
	parseModelRef,
	shift,
	staleRoles,
	stripJsonc,
} from "../src/config.ts";
import { aliasEntries, descriptionOf, readAlias, stripFrontmatter } from "../src/aliases.ts";
import { GH_PROBE_TTL_MS, ghFlowsEnabled, makeGhDetector } from "../src/gh.ts";
import { offeredRungs } from "../src/levels.ts";
import { continuation, parseMax } from "../src/loop.ts";
import { ADAPTER_SKILL, SECTION, sectionText } from "../src/section.ts";
import { applyVisibility } from "../src/visibility.ts";

describe("the model reference", () => {
	test("splits provider, id and level", () => {
		expect(parseModelRef("deepseek/deepseek-v4-pro:xhigh")).toEqual({
			kind: "model",
			provider: "deepseek",
			id: "deepseek-v4-pro",
			level: "xhigh",
		});
	});

	test("reads a reference without a level", () => {
		expect(parseModelRef("deepseek/deepseek-flash")).toEqual({
			kind: "model",
			provider: "deepseek",
			id: "deepseek-flash",
			level: undefined,
		});
	});

	test("reads the inherit alias", () => {
		expect(parseModelRef("inherit")).toEqual({ kind: "inherit" });
	});

	test("refuses what is not a reference", () => {
		for (const bad of ["", "  ", "deepseek", "deepseek/", "/x"]) expect(parseModelRef(bad)).toBeUndefined();
	});
});

describe("the budget", () => {
	test("moves a base down the five rungs", () => {
		expect(shift("max", "large")).toBe("max");
		expect(shift("max", "medium")).toBe("xhigh");
		expect(shift("max", "small")).toBe("high");
		expect(shift("xhigh", "large")).toBe("xhigh");
		expect(shift("xhigh", "medium")).toBe("high");
		expect(shift("xhigh", "small")).toBe("medium");
		expect(shift("medium", "small")).toBe("low");
	});

	test("never falls below low", () => {
		expect(shift("low", "small")).toBe("low");
	});

	// kimi k3.1 pro hides xhigh and offers max, so pi's own clamp would take xhigh upward to max: a
	// budget that meant to lower effort would raise it.
	const kimi = ["low", "high", "max"] as const;

	test("steps past a rung the model hides, never up to one above it", () => {
		expect(shift("max", "large", kimi)).toBe("max");
		// A `medium` target straddles the gap: `max` and `high` are both one rung away, so the higher one
		// stands — the budget asked for a step kimi cannot take.
		expect(shift("max", "medium", kimi)).toBe("max");
		expect(shift("max", "small", kimi)).toBe("high");
		expect(shift("xhigh", "large", kimi)).toBe("high");
		// The case this rule was written for: `arena runners` keeps kimi at `high` under `medium`.
		expect(shift("high", "medium", kimi)).toBe("high");
		expect(shift("high", "small", kimi)).toBe("low");
	});

	test("falls back to the base's own rung when the model has a gap below it", () => {
		// deepseek-flash offers max, xhigh and high: a small budget asks for medium, then for low, and
		// neither exists. Its floor is `high`, which is also the nearest real rung under the base.
		expect(shift("xhigh", "small", ["max", "xhigh", "high"])).toBe("high");
		expect(shift("high", "small", ["max", "xhigh", "high"])).toBe("high");
	});

	test("keeps the target when the model offers it, and when the caller knows nothing", () => {
		expect(shift("max", "medium", ["xhigh", "high", "max"])).toBe("xhigh");
		// Nothing offered at or below the target: the target stands, and the section names the mismatch.
		expect(shift("max", "medium", [])).toBe("xhigh");
		expect(shift("max", "medium")).toBe("xhigh");
	});
});

describe("the rungs a model offers", () => {
	// The maps below are the shapes in `~/.pi/agent/models.json`, one per rule pi applies.
	test("offers everything a model maps, and hides what is null", () => {
		expect(
			offeredRungs({ reasoning: true, thinkingLevelMap: { xhigh: null, low: null, high: "high", max: "max" } }),
		).toEqual(["max", "high", "medium"]);
	});

	test("treats xhigh and max as opt-in", () => {
		// deepseek-flash: both top rungs named, and `low` and `medium` hidden.
		expect(
			offeredRungs({
				reasoning: true,
				thinkingLevelMap: { minimal: null, low: null, medium: null, high: "high", xhigh: "max", max: "max" },
			}),
		).toEqual(["max", "xhigh", "high"]);
		// glm-5.3 names xhigh but not max, so max is not offered.
		expect(
			offeredRungs({ reasoning: true, thinkingLevelMap: { off: "low", low: "low", high: "high", xhigh: "max" } }),
		).toEqual(["xhigh", "high", "medium", "low"]);
	});

	test("a non-reasoning model offers no rung, and an unknown model says so", () => {
		expect(offeredRungs({ reasoning: false })).toEqual([]);
		expect(offeredRungs(undefined)).toBeUndefined();
		expect(offeredRungs(null)).toBeUndefined();
	});
});

describe("the config file", () => {
	test("strips comments and trailing commas", () => {
		const raw = '{\n // a comment\n "budget": "medium",\n "roles": {},\n}';
		expect(JSON.parse(stripJsonc(raw))).toEqual({ budget: "medium", roles: {} });
	});

	test("is unconfigured when the file is absent", () => {
		const loaded = loadConfig("/nonexistent-agent-dir-for-pstack-tests");
		expect(loaded.present).toBe(false);
		expect(loaded.config).toEqual({});
	});

	function loadWith(body: string) {
		const dir = mkdtempSync(join(tmpdir(), "pstack-ghflows-"));
		try {
			const file = join(dir, "extension-configs", "pstack", "pstack.jsonc");
			mkdirSync(dirname(file), { recursive: true });
			writeFileSync(file, body, "utf8");
			return loadConfig(dir);
		} finally {
			rmSync(dir, { recursive: true, force: true });
		}
	}

	test("reads ghFlows and warns on an unknown value without failing other keys", () => {
		for (const value of ["auto", "on", "off"] as const) {
			const loaded = loadWith(`{ "ghFlows": "${value}" }`);
			expect(loaded.config.ghFlows).toBe(value);
			expect(loaded.warnings).toEqual([]);
		}
		const bad = loadWith('{ "ghFlows": "sometimes", "budget": "medium" }');
		expect(bad.config.ghFlows).toBeUndefined();
		expect(bad.config.budget).toBe("medium");
		expect(bad.warnings.some((w) => w.includes("ghFlows"))).toBe(true);
	});
});

describe("stale levels", () => {
	const config = {
		budget: "medium" as const,
		roles: {
			"bug-fix": { models: ["deepseek/a:high"], base: ["xhigh"] },
			"perf-issue": { models: ["deepseek/b:xhigh"], base: ["xhigh"] },
		},
	};

	test("names a role whose stored level disagrees with the budget", () => {
		expect(staleRoles(config)).toEqual(["perf-issue"]);
	});

	test("agrees with a max role whose base is max", () => {
		expect(
			staleRoles({ budget: "large", roles: { "arena cross-judge pool": { models: ["deepseek/a:max"], base: ["max"] } } }),
		).toEqual([]);
	});

	test("names a max role whose base was left lower, so the budget would drop it", () => {
		expect(
			staleRoles({ budget: "large", roles: { "arena cross-judge pool": { models: ["deepseek/a:max"], base: ["high"] } } }),
		).toEqual(["arena cross-judge pool"]);
	});

	test("says nothing when every role agrees", () => {
		expect(staleRoles({ budget: "medium", roles: { "bug-fix": { models: ["deepseek/a:high"], base: ["xhigh"] } } })).toEqual([]);
	});
});

describe("the section", () => {
	const unset = sectionText({ config: {}, mode: "off", resolves: () => true, warnings: [] });

	test("always names the adapter skill, never a path", () => {
		expect(unset).toContain(ADAPTER_SKILL);
		expect(unset).not.toContain("/packages/pstack");
		expect(SECTION).toBe("pstack");
	});

	test("says the roles are unset", () => {
		expect(unset).toContain("roles: unset");
	});

	test("adds the mode reminder when the mode is on", () => {
		const on = sectionText({ config: {}, mode: "poteto", resolves: () => true, warnings: [] });
		expect(on).toContain("poteto mode is on");
		expect(on.length).toBeGreaterThan(unset.length);
	});

	test("prints every role, the base and the budget", () => {
		const text = sectionText({
			config: { budget: "medium", roles: { "bug-fix": { models: ["deepseek/x:high"], base: ["xhigh"] } } },
			mode: "off",
			resolves: () => true,
			warnings: [],
		});
		expect(text).toContain("bug-fix=deepseek/x:high (base xhigh, budget medium)");
		for (const name of ROLE_NAMES) expect(text).toContain(name);
	});

	test("names an unresolvable model and keeps the line", () => {
		const text = sectionText({
			config: { roles: { "bug-fix": { models: ["deepseek/gone:xhigh"], base: ["xhigh"] } } },
			mode: "off",
			resolves: () => false,
			warnings: [],
		});
		expect(text).toContain("deepseek/gone:xhigh (unavailable, inherits the session model");
	});

	test("prints a max seat with its base and no level complaint", () => {
		const text = sectionText({
			config: { budget: "large", roles: { "arena cross-judge pool": { models: ["deepseek/a:max"], base: ["max"] } } },
			mode: "off",
			resolves: () => true,
			warnings: [],
		});
		expect(text).toContain("arena cross-judge pool=deepseek/a:max (base max, budget large)");
		expect(text).not.toContain("not one of");
		expect(text).not.toContain("budget changed since /pstack");
	});

	test("names a rung the model does not offer, and the ones it does", () => {
		const text = sectionText({
			config: { budget: "large", roles: { "arena runners": { models: ["deepseek/kimi:max", "deepseek/a:xhigh"], base: ["max", "xhigh"] } } },
			mode: "off",
			resolves: () => true,
			offers: () => ["low", "high", "max"],
			warnings: [],
		});
		expect(text).toContain('this model does not offer "xhigh"; it offers low/high/max');
		expect(text).toContain("deepseek/kimi:max (base max, budget large)");
	});

	test("says nothing about a level when the model's rungs are unknown", () => {
		const text = sectionText({
			config: { roles: { "bug-fix": { models: ["deepseek/a:xhigh"], base: ["xhigh"] } } },
			mode: "off",
			resolves: () => true,
			warnings: [],
		});
		expect(text).not.toContain("does not offer");
	});

	test("still names a level pstack does not know", () => {
		const text = sectionText({
			config: { roles: { "bug-fix": { models: ["deepseek/a:ultra"], base: ["xhigh"] } } },
			mode: "off",
			resolves: () => true,
			warnings: [],
		});
		expect(text).toContain('level "ultra" is not one of max/xhigh/high/medium/low');
	});

	test("prints the stale-budget line once", () => {
		const text = sectionText({
			config: { budget: "small", roles: { "bug-fix": { models: ["deepseek/x:xhigh"], base: ["xhigh"] } } },
			mode: "off",
			resolves: () => true,
			warnings: [],
		});
		expect(text).toContain("budget changed since /pstack wrote the roles");
	});
});

describe("gh flows", () => {
	const base = { mode: "poteto" as const, resolves: () => true, warnings: [] };

	test("auto follows gh detection, defaulting to skipped when detection was not passed", () => {
		expect(sectionText({ ...base, config: {}, ghAvailable: true })).toContain("gh PR flows are enabled (gh CLI found)");
		expect(sectionText({ ...base, config: {}, ghAvailable: false })).toContain("gh PR flows are skipped (gh CLI not found)");
		expect(sectionText({ ...base, config: {} })).toContain("gh PR flows are skipped");
	});

	test("on and off override detection, and section text names every gated playbook", () => {
		const on = sectionText({ ...base, config: { ghFlows: "on" }, ghAvailable: false });
		expect(on).toContain('gh PR flows are enabled (ghFlows is "on")');
		for (const name of ["opening-a-pr", "babysit", "shipping", "autopilot-full", "autopilot-stack"]) {
			expect(on).toContain(name);
		}
		expect(sectionText({ ...base, config: { ghFlows: "off" }, ghAvailable: true })).toContain(
			'gh PR flows are skipped (ghFlows is "off")',
		);
	});

	test("ghFlowsEnabled matrix", () => {
		expect(ghFlowsEnabled(undefined, true)).toBe(true);
		expect(ghFlowsEnabled(undefined, false)).toBe(false);
		expect(ghFlowsEnabled("auto", true)).toBe(true);
		expect(ghFlowsEnabled("auto", false)).toBe(false);
		expect(ghFlowsEnabled("on", false)).toBe(true);
		expect(ghFlowsEnabled("off", true)).toBe(false);
	});

	test("makeGhDetector caches within the TTL and re-probes after it", async () => {
		let clock = 1_000;
		let present = false;
		let calls = 0;
		const detect = makeGhDetector(
			() => {
				calls += 1;
				return present;
			},
			() => clock,
		);
		expect(await detect()).toBe(false);
		present = true;
		expect(await detect()).toBe(false);
		expect(calls).toBe(1);
		clock += GH_PROBE_TTL_MS;
		expect(await detect()).toBe(true);
		expect(calls).toBe(2);
	});

	test("makeGhDetector shares one in-flight probe between concurrent callers", async () => {
		let calls = 0;
		let release!: (present: boolean) => void;
		const probe = new Promise<boolean>((resolve) => {
			release = resolve;
		});
		const detect = makeGhDetector(
			() => {
				calls += 1;
				return probe;
			},
			() => 1_000,
		);
		const first = detect();
		const second = detect();
		expect(calls).toBe(1);
		release(true);
		expect(await Promise.all([first, second])).toEqual([true, true]);
		expect(calls).toBe(1);
	});

	test("the shipped adapter follows the section rather than a static gh absence", () => {
		const adapter = readFileSync(resolve(new URL("../ours/pstack-pi/SKILL.md", import.meta.url).pathname), "utf8");
		expect(adapter).toContain("gh PR flows are enabled");
		expect(adapter).toContain("gh PR flows are skipped");
		expect(adapter).not.toContain("no `gh` on this host, so the whole playbook is unavailable");
	});
});

describe("visibility", () => {
	/** Fresh entries per test: the flip writes on them, and a shared list would leak one test into the next. */
	const fresh = () => [
		{ name: "poteto-mode", disableModelInvocation: true },
		{ name: "setup-pstack", disableModelInvocation: false },
		{ name: "tdd", disableModelInvocation: false },
		{ name: "teach", disableModelInvocation: true },
		{ name: "arena", disableModelInvocation: true },
		{ name: "someone-elses", disableModelInvocation: true },
	];

	test("mode off: shows poteto-mode, hides setup-pstack, and leaves tdd and teach as they arrive", () => {
		const skills = fresh();
		const changed = applyVisibility(skills, "off");
		expect(changed.sort()).toEqual(["poteto-mode", "setup-pstack"]);
		expect(skills).toEqual([
			{ name: "poteto-mode", disableModelInvocation: false },
			{ name: "setup-pstack", disableModelInvocation: true },
			{ name: "tdd", disableModelInvocation: false },
			{ name: "teach", disableModelInvocation: true },
			{ name: "arena", disableModelInvocation: true },
			{ name: "someone-elses", disableModelInvocation: true },
		]);
	});

	test("mode on: hides tdd and teach as well", () => {
		const skills = fresh();
		const changed = applyVisibility(skills, "poteto");
		expect(changed.sort()).toEqual(["poteto-mode", "setup-pstack", "tdd"]);
		expect(skills[2]).toEqual({ name: "tdd", disableModelInvocation: true });
		expect(skills[3]).toEqual({ name: "teach", disableModelInvocation: true });
	});

	test("switching the mode off restores the flag each entry arrived with", () => {
		const once = [{ name: "tdd", disableModelInvocation: false }, { name: "teach", disableModelInvocation: true }];
		expect(applyVisibility(once, "poteto")).toEqual(["tdd"]);
		expect(applyVisibility(once, "off")).toEqual(["tdd"]);
		expect(once).toEqual([
			{ name: "tdd", disableModelInvocation: false },
			{ name: "teach", disableModelInvocation: true },
		]);
	});

	test("is idempotent", () => {
		const once = [{ name: "poteto-mode", disableModelInvocation: false }];
		expect(applyVisibility(once, "poteto")).toEqual([]);
		expect(applyVisibility(once, "poteto")).toEqual([]);
	});
});

describe("the shadowed-skill aliases", () => {
	const skillsDir = resolve(new URL("../skills", import.meta.url).pathname);

	test("lists exactly the two names, shown while the mode is off", () => {
		const entries = aliasEntries(skillsDir, "off").filter((entry) => !entry.disableModelInvocation);
		expect(entries.map((entry) => entry.name)).toEqual(["pstack-tdd", "pstack-teach"]);
		expect(entries.every((entry) => entry.disableModelInvocation === false)).toBe(true);
		expect(entries.every((entry) => entry.location.endsWith("/SKILL.md"))).toBe(true);
	});

	test("hides both names while poteto mode is on, and keeps the bodies readable", () => {
		const entries = aliasEntries(skillsDir, "poteto");
		expect(entries.every((entry) => entry.disableModelInvocation === true)).toBe(true);
		expect(readAlias(skillsDir, "pstack-tdd")?.content).toContain("# TDD Bug");
	});

	test("reads the verbatim upstream body, not a copy of it", () => {
		const content = readAlias(skillsDir, "pstack-tdd")?.content ?? "";
		expect(content).toContain("# TDD Bug");
		expect(content.startsWith("---")).toBe(false);
		const upstream = readFileSync(resolve(skillsDir, "tdd/SKILL.md"), "utf8");
		expect(content).toBe(stripFrontmatter(upstream));
	});

	test("pstack-prototype reads the playbook, not Matt's skill or a copy", () => {
		const playbook = readFileSync(resolve(skillsDir, "poteto-mode/playbooks/prototype.md"), "utf8");
		expect(readAlias(skillsDir, "pstack-prototype")?.content).toBe(playbook);
		expect(aliasEntries(skillsDir, "wayfinder").filter((e) => !e.disableModelInvocation).map((e) => e.name))
			.toEqual(["pstack-prototype"]);
	});

	test("refuses a name it does not own", () => {
		expect(readAlias(skillsDir, "tdd")).toBeUndefined();
	});

	test("quotes a description and survives one that wraps", () => {
		expect(descriptionOf('---\ndescription: "a b c"\n---\nbody', "fallback")).toBe("a b c");
		expect(descriptionOf("---\nname: x\n---\nbody", "fallback")).toBe("fallback");
	});
});

describe("the command grammar", () => {
	test("bare /pstack toggles the mode", () => {
		expect(parseCommand("")).toEqual({ kind: "toggle" });
	});

	test("the picker has its own verb", () => {
		expect(parseCommand("roles")).toEqual({ kind: "picker" });
		expect(parseCommand("picker")).toEqual({ kind: "picker" });
	});

	test("roles takes a role and a model, without a dialog", () => {
		expect(parseCommand("roles bug-fix deepseek/x:xhigh")).toEqual({
			kind: "roles-set",
			role: "bug-fix",
			model: "deepseek/x:xhigh",
		});
		// A role whose name carries a space and a comma.
		expect(parseCommand("roles feature, refactoring deepseek/x:high")).toEqual({
			kind: "roles-set",
			role: "feature, refactoring",
			model: "deepseek/x:high",
		});
	});

	test("roles with only a role says what it holds", () => {
		expect(parseCommand("roles bug-fix")).toEqual({ kind: "roles-show", role: "bug-fix" });
		expect(parseCommand("roles arena runners")).toEqual({ kind: "roles-show", role: "arena runners" });
	});

	test("an unknown role is refused by name", () => {
		expect(parseCommand("roles nope deepseek/x:high").kind).toBe("unknown");
	});

	test("the mode verbs", () => {
		expect(parseCommand("on")).toEqual({ kind: "mode", on: true });
		expect(parseCommand("off")).toEqual({ kind: "mode", on: false });
	});

	test("the loop verbs", () => {
		expect(parseCommand("loop on")).toEqual({ kind: "loop", on: true, max: 8, problem: undefined });
		expect(parseCommand("loop on 3")).toEqual({ kind: "loop", on: true, max: 3, problem: undefined });
		expect(parseCommand("loop off")).toEqual({ kind: "loop", on: false });
	});

	test("the budget verb", () => {
		expect(parseCommand("budget small")).toEqual({ kind: "budget", budget: "small" });
	});

	test("anything else is unknown, with the text kept", () => {
		expect(parseCommand("nope")).toEqual({ kind: "unknown", text: "nope" });
		expect(parseCommand("budget huge")).toEqual({ kind: "unknown", text: "budget huge" });
	});
});

describe("the loop", () => {
	test("counts down and stops at zero", () => {
		expect(continuation({ max: 2, left: 2, goal: "ship it" })).toEqual({
			left: 1,
			content: expect.stringContaining("1 continuation(s) left"),
		});
		expect(continuation({ max: 2, left: 0, goal: "" })).toBeUndefined();
	});

	test("restates the goal, and says something when it has none", () => {
		expect(continuation({ max: 1, left: 1, goal: "ship it" })?.content).toContain("Continue ship it.");
		expect(continuation({ max: 1, left: 1, goal: "" })?.content).toContain("the task you were given");
	});

	test("refuses a bad count and caps a huge one", () => {
		expect(parseMax("0").problem).toBeDefined();
		expect(parseMax("x").max).toBe(8);
		expect(parseMax("1000").max).toBe(100);
	});
});

describe("writing roles", () => {
	test("derives the effective level from the base and the budget", () => {
		const next = deriveRoles({ roles: { "bug-fix": { models: ["deepseek/x:xhigh"], base: ["xhigh"] } } }, "small");
		expect(next.budget).toBe("small");
		expect(next.roles?.["bug-fix"]?.models).toEqual(["deepseek/x:medium"]);
		expect(next.roles?.["bug-fix"]?.base).toEqual(["xhigh"]);
	});

	test("the scripted form requires a level from the five rungs", () => {
		const base = { roles: { "bug-fix": { models: ["deepseek/a:xhigh"], base: ["xhigh"] } } };
		expect(setRoleFromString(base, "bug-fix", "deepseek/b", "large").ok).toBe(false);
		expect(setRoleFromString(base, "bug-fix", "deepseek/b:max", "large")).toEqual({
			ok: true,
			next: { budget: "large", roles: { "bug-fix": { models: ["deepseek/b:max"], base: ["max"] } } },
			effective: "deepseek/b:max",
		});
		expect(setRoleFromString(base, "bug-fix", "deepseek/b:ultra", "large")).toEqual({
			ok: false,
			problem: 'level "ultra" is not one of max, xhigh, high, medium, low',
		});
		const ok = setRoleFromString(base, "bug-fix", "deepseek/b:high", "medium");
		expect(ok.ok).toBe(true);
		if (ok.ok) {
			expect(ok.effective).toBe("deepseek/b:medium");
			expect(ok.next.roles?.["bug-fix"]).toEqual({ models: ["deepseek/b:medium"], base: ["high"] });
		}
	});

	test("derives a level down to the nearest rung the model offers", () => {
		const config = { roles: { "arena cross-judge pool": { models: ["deepseek/kimi-k3.1-pro:max"], base: ["max"] } } };
		const kimi = () => ["low", "high", "max"] as const;
		// `medium` straddles kimi's gap, so the seat stands at `max`; `small` reaches `high`.
		expect(deriveRoles(config, "medium", kimi).roles?.["arena cross-judge pool"]?.models).toEqual([
			"deepseek/kimi-k3.1-pro:max",
		]);
		expect(deriveRoles(config, "small", kimi).roles?.["arena cross-judge pool"]?.models).toEqual([
			"deepseek/kimi-k3.1-pro:high",
		]);
		expect(deriveRoles(config, "large", kimi).roles?.["arena cross-judge pool"]?.models).toEqual([
			"deepseek/kimi-k3.1-pro:max",
		]);
	});

	test("the scripted form reports the level it actually wrote", () => {
		const base = { roles: { "arena cross-judge pool": { models: ["deepseek/a:max"], base: ["max"] } } };
		const kimi = () => ["low", "high", "max"] as const;
		expect(setRoleFromString(base, "arena cross-judge pool", "deepseek/kimi-k3.1-pro:max", "small", kimi)).toEqual({
			ok: true,
			next: { budget: "small", roles: { "arena cross-judge pool": { models: ["deepseek/kimi-k3.1-pro:high"], base: ["max"] } } },
			effective: "deepseek/kimi-k3.1-pro:high",
		});
	});

	test("sets every seat of a list role", () => {
		const config = {
			roles: {
				"arena runners": {
					models: ["a/one:xhigh", "a/two:xhigh", "a/three:xhigh"],
					base: ["xhigh", "xhigh", "xhigh"],
				},
			},
		};
		const next = setRole(config, "arena runners", { provider: "deepseek", id: "glm-5.3" }, "high", "medium");
		expect(next.roles?.["arena runners"]?.models).toEqual([
			"deepseek/glm-5.3:medium",
			"deepseek/glm-5.3:medium",
			"deepseek/glm-5.3:medium",
		]);
		expect(next.roles?.["arena runners"]?.base).toEqual(["high", "high", "high"]);
	});
});
