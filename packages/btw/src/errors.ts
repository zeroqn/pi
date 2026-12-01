/**
 * errors — the one way this package fails.
 *
 * A host function's failure reaches Python as however monty maps the thrown JS error, and it maps by
 * `.name`: `RuntimeError` becomes a Python `RuntimeError`, `ValueError` a `ValueError`. The name is part of
 * the contract, not decoration: a fault must never be mistakable for an answer, so `btw()` raises rather
 * than returning an error field (the rule `advisor` already holds).
 *
 * `fail` returns the error rather than throwing it so a call site reads `throw fail("RuntimeError", …)` and
 * TypeScript still sees the throw as the terminator of the branch.
 */
export function fail(name: "RuntimeError" | "ValueError" | "TypeError", message: string): Error {
	const error = new Error(message);
	error.name = name;
	return error;
}
