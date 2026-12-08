/**
 * The config: JSONC, optional, and a malformed value is a warning plus the default — never a failure.
 */
import { describe, expect, it } from "bun:test";
import * as fs from "node:fs";
import * as path from "node:path";

import { configPathFor, loadConfig, parseModelReference } from "../src/config.ts";

function withConfig(text: string): string {
	const dir = fs.mkdtempSync(path.join("/tmp", "btw-config-"));
	const file = configPathFor(dir);
	fs.mkdirSync(path.dirname(file), { recursive: true });
	fs.writeFileSync(file, text);
	return dir;
}

describe("loadConfig", () => {
	it("is silent when the file is missing", () => {
		const { config, warnings } = loadConfig("/nonexistent-agent-dir");
		expect(config).toEqual({});
		expect(warnings).toEqual([]);
	});

	it("reads JSONC: comments and a trailing comma", () => {
		const dir = withConfig(`{
			// the side thread's model
			"model": "anthropic/opus",
			"thinkingLevel": "low", /* a comment */
		}`);
		const { config, warnings } = loadConfig(dir);
		expect(warnings).toEqual([]);
		expect(config.model).toBe("anthropic/opus");
		expect(config.thinkingLevel).toBe("low");
	});

	it("warns and keeps the defaults on invalid JSONC", () => {
		const { config, warnings } = loadConfig(withConfig("{ nope"));
		expect(config).toEqual({});
		expect(warnings[0]).toContain("invalid JSONC");
	});

	it("ignores a bad model or level by field, keeping the good one", () => {
		const { config, warnings } = loadConfig(withConfig(`{ "model": "not a model", "thinkingLevel": "high" }`));
		expect(config.model).toBeUndefined();
		expect(config.thinkingLevel).toBe("high");
		expect(warnings.join("\n")).toContain("ignoring model");
	});

	it("validates guidance per field", () => {
		const { config } = loadConfig(
			withConfig(`{ "guidance": { "description": "  ", "promptGuidelines": ["one", 2, "two"] } }`),
		);
		expect(config.guidance?.description).toBeUndefined();
		expect(config.guidance?.promptGuidelines).toEqual(["one", "two"]);
	});
});

describe("parseModelReference", () => {
	it("reads both separators, and refuses a half or a space", () => {
		expect(parseModelReference("anthropic/opus")).toEqual({ provider: "anthropic", modelId: "opus" });
		expect(parseModelReference("anthropic:opus")).toEqual({ provider: "anthropic", modelId: "opus" });
		expect(parseModelReference("opus")).toBeUndefined();
		expect(parseModelReference("/opus")).toBeUndefined();
		expect(parseModelReference("anthropic/")).toBeUndefined();
		expect(parseModelReference("anthropic/opus 4")).toBeUndefined();
	});
});
