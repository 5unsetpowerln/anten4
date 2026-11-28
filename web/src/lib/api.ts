import type { OfflineArticle } from './offline.ts';

/** A feed the article was found in, or "Manual" for articles added by URL. */
export type Source = {
	name: string;
	/** The feed's configured #RRGGBB color; null for the manual source and removed feeds. */
	color: string | null;
};

export type ArticleSummary = {
	id: number;
	title: string;
	url: string;
	domain: string;
	added_at: string;
	sources: Source[];
	/** True for Hacker News job posts; null until checked and for articles not from Hacker News. */
	ad: boolean | null;
};

/** Every article added in a period, and whether any were added before or after it. */
export type ArticlePage = {
	articles: ArticleSummary[];
	has_older: boolean;
	has_newer: boolean;
};

export type GenKind = 'translation' | 'summary';
export type StreamKind = GenKind | 'chat';

export type ArticleDetail = ArticleSummary & {
	extract: { state: 'pending' | 'ready' | 'failed'; error: string | null };
	original: string | null;
	translation: string | null;
	summary: string | null;
	running: Record<StreamKind, boolean>;
	workspace: { dir: string; session_id: string | null };
	/** Tokens used by this article's runs. */
	usage: { tokens: Tokens; total: number; by_kind: UsageBreakdown[] };
};

export type ChatMessage = {
	id: number;
	role: 'user' | 'assistant' | 'error';
	content: string;
	created_at: string;
};

export type ChatHistory = {
	messages: ChatMessage[];
	running: boolean;
};

export type Tokens = { input: number; output: number; cache_creation: number; cache_read: number };
export type UsageBreakdown = { name: string; tokens: Tokens; total: number };
/** One window of the plan's limits as last reported by Claude Code; account-wide. */
export type PlanWindow = {
	name: string;
	/** From 0 to 1. */
	utilization: number;
	resets_at: string;
	status: string;
	observed_at: string;
};
export type UsageSummary = {
	tokens: Tokens;
	total: number;
	by_kind: UsageBreakdown[];
	by_model: UsageBreakdown[];
	counting_since: string | null;
	plan: PlanWindow[];
};

export function errorMessage(e: unknown): string {
	return e instanceof Error ? e.message : String(e);
}

export class ApiError extends Error {
	constructor(
		readonly status: number,
		message: string
	) {
		super(message);
	}
}

async function request<T>(path: string, init?: RequestInit, fetchFn = fetch): Promise<T> {
	const res = await fetchFn(path, init);
	// Error responses carry { error }, but a proxy in between may answer with plain text.
	const body = await res.json().catch(() => null);
	if (!res.ok) {
		throw new ApiError(res.status, body?.error ?? `HTTP ${res.status} ${res.statusText}`);
	}
	return body as T;
}

function post<T>(path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
	return request<T>(path, {
		method: 'POST',
		headers: body === undefined ? undefined : { 'content-type': 'application/json' },
		body: body === undefined ? undefined : JSON.stringify(body),
		signal
	});
}

export function listArticles(since: Date, until: Date, fetchFn = fetch): Promise<ArticlePage> {
	const query = new URLSearchParams({ since: since.toISOString(), until: until.toISOString() });
	return request(`/api/articles?${query}`, undefined, fetchFn);
}

export function addArticle(url: string, signal?: AbortSignal): Promise<{ id: number }> {
	return post('/api/articles', { url }, signal);
}

export function getArticle(id: number): Promise<ArticleDetail> {
	return request(`/api/articles/${id}`);
}

export async function generate(id: number, kind: GenKind): Promise<void> {
	await post(`/api/articles/${id}/generate/${kind}`);
}

export function getChat(id: number): Promise<ChatHistory> {
	return request(`/api/articles/${id}/chat`);
}

export async function sendChat(id: number, message: string): Promise<void> {
	await post(`/api/articles/${id}/chat`, { message });
}

export type StreamEvent =
	| { type: 'text'; text: string }
	| { type: 'tool'; name: string; input: string }
	/** The job moved on, e.g. to `polishing` the draft it streamed with yomiyasu. */
	| { type: 'stage'; stage: string }
	| { type: 'done' }
	| { type: 'error'; message: string };

function stringFields<K extends string>(data: string, keys: K[]): Record<K, string> | null {
	try {
		const value = JSON.parse(data);
		return keys.every((key) => typeof value?.[key] === 'string') ? value : null;
	} catch {
		return null;
	}
}

/** Turns one SSE event (its `event:` name and `data:` payload) into a typed event. */
export function parseStreamEvent(type: StreamEvent['type'], data: string): StreamEvent {
	const malformed: StreamEvent = { type: 'error', message: `Malformed "${type}" event from the server` };
	switch (type) {
		case 'text': {
			const f = stringFields(data, ['text']);
			return f ? { type, text: f.text } : malformed;
		}
		case 'tool': {
			const f = stringFields(data, ['name', 'input']);
			return f ? { type, name: f.name, input: f.input } : malformed;
		}
		case 'stage': {
			const f = stringFields(data, ['stage']);
			return f ? { type, stage: f.stage } : malformed;
		}
		case 'done':
			return { type };
		case 'error': {
			const f = stringFields(data, ['message']);
			return f ? { type, message: f.message } : malformed;
		}
	}
}

/**
 * Follows the output of a running job. The stream ends with exactly one `done` or `error`.
 * Every (re)connection starts with a replay of the job's output so far, so `onOpen` must
 * discard what was accumulated before; the browser reconnects by itself after a dropped connection.
 * Returns a function that stops following.
 */
export function openStream(
	id: number,
	kind: StreamKind,
	onOpen: () => void,
	onEvent: (event: StreamEvent) => void
): () => void {
	const source = new EventSource(`/api/articles/${id}/stream/${kind}`);
	const emit = (event: StreamEvent) => {
		if (event.type === 'done' || event.type === 'error') source.close();
		onEvent(event);
	};
	source.addEventListener('open', onOpen);
	for (const type of ['text', 'tool', 'stage', 'done'] as const) {
		source.addEventListener(type, (e) => emit(parseStreamEvent(type, (e as MessageEvent).data)));
	}
	// The server's `event: error` and the browser's connection errors share the event name.
	source.addEventListener('error', (e) => {
		if (e instanceof MessageEvent) {
			emit(parseStreamEvent('error', e.data));
		} else if (source.readyState === EventSource.CLOSED) {
			emit({ type: 'error', message: 'The connection to the server failed' });
		}
	});
	return () => source.close();
}

/** The articles added in [since, until) that were found in any of `sources`. */
export type Selection = { since: string; until: string; sources: string[] };

export type OfflineStatus = {
	articles: number;
	/** Articles whose body could not be fetched; they are saved with their title and link only. */
	without_body: number;
	/** Translations and summaries that exist, and those still to be generated. */
	generated: number;
	missing: number;
};

export type TaskState = 'waiting' | 'drafting' | 'polishing' | 'done' | 'failed' | 'cancelled';

/** One translation or summary that a run generates. */
export type OfflineTask = {
	article_id: number;
	title: string;
	kind: GenKind;
	state: TaskState;
	/** Tokens used so far; zero for a document started from the article's page, which the run only waits for. */
	tokens: Tokens;
	error: string | null;
};

export type OfflineRun = { selection: Selection; tasks: OfflineTask[]; finished: boolean };

export function getSources(): Promise<Source[]> {
	return request('/api/sources');
}

export function getOfflineStatus(selection: Selection): Promise<OfflineStatus> {
	return post('/api/offline/status', selection);
}

export function startOfflineRun(selection: Selection): Promise<OfflineRun> {
	return post('/api/offline/run', selection);
}

export function cancelOfflineRun(): Promise<OfflineRun> {
	return post('/api/offline/cancel');
}

export function getOfflineBundle(selection: Selection, signal: AbortSignal): Promise<{ articles: OfflineArticle[] }> {
	return post('/api/offline/bundle', selection, signal);
}

/** Calls `onRun` with the latest run (null before the first) on connect and whenever it changes. */
export function followOfflineRun(onRun: (run: OfflineRun | null) => void): () => void {
	const source = new EventSource('/api/offline/stream');
	source.addEventListener('run', (e) => onRun(JSON.parse((e as MessageEvent).data)));
	return () => source.close();
}
