/** "just now", "5m ago", "3h ago", "2d ago", "4mo ago", "1y ago". */
export function relativeTime(iso: string, now: number = Date.now()): string {
	const minutes = Math.floor((now - Date.parse(iso)) / 60_000);
	if (minutes < 1) return 'just now';
	if (minutes < 60) return `${minutes}m ago`;
	const hours = Math.floor(minutes / 60);
	if (hours < 24) return `${hours}h ago`;
	const days = Math.floor(hours / 24);
	if (days < 30) return `${days}d ago`;
	if (days < 365) return `${Math.floor(days / 30)}mo ago`;
	return `${Math.floor(days / 365)}y ago`;
}

/** 950 -> "950", 1234 -> "1.2K", 1234567 -> "1.2M", 2500000000 -> "2.5B". */
export function compactNumber(n: number): string {
	for (const [size, unit] of [
		[1e9, 'B'],
		[1e6, 'M'],
		[1e3, 'K']
	] as const) {
		if (n >= size) return `${(n / size).toFixed(1).replace(/\.0$/, '')}${unit}`;
	}
	return String(n);
}

/** Short names of the plan's windows as Claude Code reports them, e.g. "seven_day" -> "7d". */
export function windowLabel(name: string): string {
	const known: Record<string, string> = { five_hour: '5h', seven_day: '7d' };
	return known[name] ?? name.replaceAll('_', ' ');
}

/** What a kind of Claude Code run is called in the UI, e.g. "polish" -> "Polishing (yomiyasu)". */
export function kindLabel(kind: string): string {
	const known: Record<string, string> = {
		translation: 'Translation drafts',
		summary: 'Summary drafts',
		polish: 'Polishing (yomiyasu)',
		chat: 'Chat'
	};
	return known[kind] ?? kind;
}

/** 0.104 -> "10%". */
export function percent(fraction: number): string {
	return `${Math.round(fraction * 100)}%`;
}

function shellQuote(word: string): string {
	return /^[\w@%+=:,./-]+$/.test(word) ? word : `'${word.replaceAll("'", `'\\''`)}'`;
}

/** The terminal command that continues an article's Claude Code session on the server. */
export function resumeCommand(workspace: { dir: string; session_id: string | null }): string {
	const cd = `cd ${shellQuote(workspace.dir)}`;
	return workspace.session_id === null
		? `${cd} && claude`
		: `${cd} && claude --resume ${shellQuote(workspace.session_id)}`;
}
