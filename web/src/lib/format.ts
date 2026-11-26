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
