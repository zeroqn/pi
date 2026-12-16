import { expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dir, "../../..");
const entries = [
	"packages/pstack/index.ts",
	"packages/magic-context/index.js",
	"builtins/code-mode/index.ts",
	"builtins/skill-bridge/index.ts",
	"builtins/web-access/host.ts",
	"builtins/host-bridge/index.ts",
];

// CI installs Pi as a peer of Magic Context, not as a global command.
function piCommand(): string[] {
	const pi = Bun.which("pi");
	if (pi) return [pi];
	const entry = Bun.resolveSync("@earendil-works/pi-coding-agent", join(root, "packages/magic-context"));
	const dir = resolve(dirname(entry), "..");
	const { bin } = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
	return ["node", join(dir, bin.pi)];
}

// A handler that returns a snapshot of event.systemPrompt loses even this last section.
// Stop before the HTTP request. The transcript alone cannot show what the provider would receive.
const capture = `import { writeFileSync } from "node:fs";
export default function (pi) {
	pi.on("before_agent_start", event => {
		event.systemPromptOptions.sections.late_probe = "last writer";
	});
	pi.on("before_provider_request", ({ payload }) => {
		writeFileSync("messages.json", JSON.stringify(payload.messages));
		process.exit(0);
	});
}`;

function providerPrompt(order: readonly string[], mode: boolean, task = "check") {
	const home = mkdtempSync(join(tmpdir(), "pstack-payload-"));
	try {
		const agent = join(home, "agent");
		mkdirSync(agent);
		writeFileSync(join(agent, "APPEND_SYSTEM.md"), "local scope rule");
		const probe = {
			api: "openai-completions",
			baseUrl: "http://127.0.0.1:1/v1",
			apiKey: "dummy",
			models: [{ id: "test" }],
		};
		writeFileSync(join(agent, "models.json"), JSON.stringify({ providers: { probe } }));
		writeFileSync(join(home, "capture.ts"), capture);
		const [command, ...prefix] = piCommand();
		const args = [
			...prefix, "--offline", "--no-session", "--no-extensions", "--no-context-files", "--no-skills",
			"--tools", "python", ...(mode ? [] : ["--no-pstack"]),
			"--skill", join(root, "packages/pstack/ours"),
			"--skill", join(root, "packages/matt-skills/ours"),
			"--skill", join(root, "packages/pstack/skills/poteto-mode/SKILL.md"),
			"--skill", join(root, "packages/pstack/skills/setup-pstack/SKILL.md"),
			"--skill", join(root, "packages/matt-skills/skills/engineering/tdd/SKILL.md"),
			"--skill", join(root, "packages/matt-skills/skills/engineering/prototype/SKILL.md"),
			"--skill", join(root, "packages/matt-skills/skills/engineering/wayfinder/SKILL.md"),
			"--skill", join(root, "packages/matt-skills/skills/engineering/domain-modeling/SKILL.md"),
			...order.flatMap((entry) => ["-e", join(root, entry)]),
			"-e", join(home, "capture.ts"), "--model", "probe/test", "-p", task,
		];
		const run = spawnSync(command, args, {
			cwd: home,
			encoding: "utf8",
			timeout: 30_000,
			env: {
				PATH: process.env.PATH,
				HOME: home,
				TMPDIR: home,
				PI_CODING_AGENT_DIR: agent,
				XDG_DATA_HOME: join(home, "data"),
				MAGIC_CONTEXT_TEST_DATA_DIR: join(home, "data"),
			},
		});
		if (run.error) throw run.error;
		if (run.status !== 0) throw new Error(`Pi exited ${run.status ?? run.signal}: ${run.stderr}`);
		const messages: { role: string; content: string | { text: string }[] }[] = JSON.parse(
			readFileSync(join(home, "messages.json"), "utf8"),
		);
		const text = (...roles: string[]) => messages
			.filter((m) => roles.includes(m.role))
			.map(({ content }) => typeof content === "string" ? content : content.map((part) => part.text).join("\n"))
			.join("\n");
		return { system: text("system", "developer"), user: text("user") };
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
}

const expected = {
	addendum: "local scope rule",
	pstack: 'skill("pstack-pi")',
	magic_context: "## Magic Context",
	skills: "<name>domain-modeling</name>",
	untrusted_external_content: "## Untrusted External Content",
	late_probe: "last writer",
};

for (const [position, order] of [["first", entries], ["last", [...entries].reverse()]] as const) {
	test(`Wayfinder takes over before the first provider request with pstack ${position}`, () => {
		const { system: prompt, user } = providerPrompt(order, true, "/skill:wayfinder inspect the failed job");
		expect(user).toContain('<skill name="wayfinder"');
		expect(user).toContain("</skill>\n\ninspect the failed job");
		expect(user).toContain("/skill:poteto-mode implement <map-path>");
		expect(prompt).toContain("wayfinder mode is on");
		expect(prompt).toContain('skill("matt-pi")');
		expect(prompt).not.toContain("poteto mode is on");
		expect(prompt).not.toContain("<name>prototype</name>");
		expect(prompt).not.toContain("<name>poteto-mode</name>");
		expect(prompt).toContain("<name>pstack-prototype</name>");
		expect(prompt).toContain("/skill:poteto-mode implement <map-path>");
		expect(prompt).not.toContain('skill("wayfinder-implement")');
		expect(prompt).toContain("last writer");
	}, 35_000);
	test(`the map command expands the workflow on the first request with pstack ${position}`, () => {
		const request = "implement .scratch/receipt/map.md";
		const { system, user } = providerPrompt(order, true, `/skill:poteto-mode ${request}`);
		expect(system).toContain("poteto mode is on");
		expect(user).toContain('<skill name="wayfinder-implement"');
		expect(user).toContain('skill("arena")');
		expect(user).toContain('skill("interrogate")');
		expect(user).toContain(`</skill>\n\n${request}`);
	}, 35_000);
	for (const mode of [true, false]) {
		test(`provider sections with pstack ${position} and mode ${mode ? "on" : "off"}`, () => {
			const { system: prompt } = providerPrompt(order, mode);
			for (const [name, marker] of Object.entries(expected)) {
				const sections = [...prompt.matchAll(new RegExp(`^<${name}>\\n(.*?)\\n</${name}>$`, "gms"))];
				expect(sections.length, `<${name}> count`).toBe(1);
				expect(sections[0][1]).toContain(marker);
			}
			expect(prompt.includes('skill("wayfinder-implement")')).toBe(mode);
			const skills = [...prompt.matchAll(/<name>([^<]+)<\/name>/g)].map((match) => match[1]);
			expect(skills.filter((name) => name === "poteto-mode")).toHaveLength(1);
			expect(skills).not.toContain("setup-pstack");
			expect(skills).not.toContain("wayfinder-implement");
			expect(skills).toContain("prototype");
			for (const name of ["tdd", "pstack-tdd", "pstack-teach"]) {
				expect(skills.includes(name), name).toBe(!mode);
			}
		}, 35_000);
	}
}
