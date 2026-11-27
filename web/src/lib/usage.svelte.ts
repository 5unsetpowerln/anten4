import type { UsageSummary } from './api.ts';

// One stream for the whole app: the header and the usage page read the same summary.
export const usage = $state<{ summary: UsageSummary | null; error: string | null }>({ summary: null, error: null });

let source: EventSource | null = null;

/** Follows /api/usage/stream; the server sends the summary on connect and after every claude run. */
export function followUsage(): void {
	if (source) return;
	source = new EventSource('/api/usage/stream');
	source.addEventListener('usage', (e) => {
		usage.summary = JSON.parse((e as MessageEvent).data);
		usage.error = null;
	});
	// A server-side `error` event carries data; a dropped connection does not and is retried by the browser.
	source.addEventListener('error', (e) => {
		if (e instanceof MessageEvent) usage.error = JSON.parse(e.data).message;
	});
}
