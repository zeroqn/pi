/**
 * prompt — the reviewer's system prompt, embedded from `prompts/advisor-system.txt` when the module is built.
 *
 * A text import, not a file read: `new URL(..., import.meta.url)` resolves inside a compiled executable to a
 * `/$bunfs/...` path that no file backs, so a read at module load fails there and takes the extension down with
 * it. Bun inlines the import attribute under `--compile` and under its own runtime, and pi's jiti loader
 * transforms it as it loads the extension from disk, so one module serves both.
 *
 * `trimEnd` keeps the prompt byte-stable: it is the first thing a provider's prompt cache covers, so it must
 * not vary per call.
 *
 * Ticket 05 reworded one sentence of it: its `## Available Executor Surface` block replaces upstream's
 * `pi.getAllTools()` dump, so the prompt says host *surface* rather than tool inventory.
 */
import PROMPT from "../prompts/advisor-system.txt" with { type: "text" };

export const ADVISOR_SYSTEM_PROMPT = PROMPT.trimEnd();
