export const SEARCH_SECONDS = 60;

export function searchTimeout(seconds = SEARCH_SECONDS): Error {
	const error = new Error(
		`Search exceeded ${seconds} seconds. Do not retry the same search. Narrow the path or glob, split the search by directory, ` +
		"or use zvec_grep_search for conceptual searches.",
	);
	error.name = "RuntimeError";
	return error;
}

// One deadline covers the index and any fallback. An engine may not observe cancellation.
export function limitedSearch<T>(parent: AbortSignal | undefined, search: (signal: AbortSignal, check: () => void, ...args: unknown[]) => Promise<T>, seconds = SEARCH_SECONDS) {
	return async (...args: unknown[]): Promise<T> => {
		const controller = new AbortController();
		const signal = parent ? AbortSignal.any([parent, controller.signal]) : controller.signal;
		const deadline = performance.now() + seconds * 1000;
		const expire = () => controller.abort(searchTimeout(seconds));
		const timer = setTimeout(expire, seconds * 1000);
		// Synchronous native calls can delay the timer. Check before accepting results or falling back.
		const check = () => {
			if (performance.now() >= deadline) expire();
			signal.throwIfAborted();
		};
		let rejectAbort!: () => void;
		const cancelled = new Promise<never>((_, reject) => {
			rejectAbort = () => reject(signal.reason);
			signal.addEventListener("abort", rejectAbort, { once: true });
		});
		try {
			signal.throwIfAborted();
			const result = await Promise.race([search(signal, check, ...args), cancelled]);
			check();
			return result;
		} finally {
			clearTimeout(timer);
			signal.removeEventListener("abort", rejectAbort);
		}
	};
}
