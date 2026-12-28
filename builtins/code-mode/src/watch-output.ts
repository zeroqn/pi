import { sampleGroup, describeGroup } from "./stall";

// A quiet process may be healthy. Sample halfway through the window, then report twice per quiet spell.
export function watchOutput(pid: number, seconds: number, report: (detail: string) => void, promoted = false) {
	let timer: ReturnType<typeof setTimeout>;
	let since = performance.now() - (promoted ? seconds * 1000 : 0);
	let reports = promoted ? 1 : 0;
	function arm() {
		timer = setTimeout(() => {
			const previous = sampleGroup(pid);
			timer = setTimeout(() => {
				const quiet = Math.round((performance.now() - since) / 1000);
				const detail = describeGroup(previous, sampleGroup(pid));
				if (++reports < 2) arm();
				report(`Possible stall: no output for ${quiet}s. ${detail} Inspect the process and output before retrying.`);
			}, seconds * 500);
			timer.unref?.();
		}, seconds * 500);
		timer.unref?.();
	}
	arm();
	return {
		stop() { clearTimeout(timer); },
		reset() {
			clearTimeout(timer);
			since = performance.now();
			reports = 0;
			arm();
		},
	};
}
