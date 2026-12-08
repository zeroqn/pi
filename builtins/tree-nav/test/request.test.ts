/**
 * The request one navigation takes: the ids and flags the wire has to carry, and what is refused.
 */
import { describe, expect, it } from "bun:test";

import { TreeRequestError, parseTreeRequest } from "../src/request.ts";

describe("parseTreeRequest", () => {
	it("reads the three fields", () => {
		expect(parseTreeRequest('{"to":"a1b2","summarize":false}')).toEqual({
			to: "a1b2",
			summarize: false,
			instructions: undefined,
		});
		expect(parseTreeRequest('{"to":"a1b2","summarize":true,"instructions":"keep the plan"}')).toEqual({
			to: "a1b2",
			summarize: true,
			instructions: "keep the plan",
		});
	});

	it("defaults summarize to false and drops a null instruction", () => {
		expect(parseTreeRequest('{"to":"a1b2"}')).toEqual({ to: "a1b2", summarize: false, instructions: undefined });
		expect(parseTreeRequest('{"to":"a1b2","instructions":null}')).toEqual({
			to: "a1b2",
			summarize: false,
			instructions: undefined,
		});
	});

	it("refuses an empty argument with the usage line", () => {
		expect(() => parseTreeRequest("   ")).toThrow(TreeRequestError);
		expect(() => parseTreeRequest("")).toThrow(/usage:/);
	});

	it("refuses text that is not a JSON object", () => {
		expect(() => parseTreeRequest("a1b2")).toThrow(/not JSON/);
		expect(() => parseTreeRequest("[1]")).toThrow(/must be a JSON object/);
	});

	it("refuses a key it does not take, rather than ignoring it", () => {
		expect(() => parseTreeRequest('{"to":"a1b2","replaceInstructions":true}')).toThrow(/unknown key "replaceInstructions"/);
	});

	it("refuses a bad target, a bad flag and an instruction nobody would read", () => {
		expect(() => parseTreeRequest('{"to":""}')).toThrow(/"to" must be a non-empty entry id/);
		expect(() => parseTreeRequest('{"to":1}')).toThrow(/"to" must be a non-empty entry id/);
		expect(() => parseTreeRequest('{"to":"a1b2","summarize":"yes"}')).toThrow(/"summarize" must be true or false/);
		expect(() => parseTreeRequest('{"to":"a1b2","instructions":"x"}')).toThrow(/needs "summarize": true/);
	});
});
