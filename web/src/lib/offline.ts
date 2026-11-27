// An offline copy is one HTML file that holds the viewer (a script and a stylesheet) and the
// selected articles, so it opens from a file without the server or a network.

import type { ArticleSummary } from './api.ts';

export type OfflineArticle = ArticleSummary & {
	original: string | null;
	translation: string | null;
	summary: string | null;
};

export type OfflineCopy = {
	/** The first and last local dates of the period, e.g. "2026-11-23". */
	from: string;
	to: string;
	sources: string[];
	saved_at: string;
	articles: OfflineArticle[];
};

/** The element the viewer reads the copy from. */
export const DATA_ID = 'anten4-data';

function base64(text: string): string {
	const bytes = new TextEncoder().encode(text);
	let binary = '';
	// Spreading a large array into fromCharCode at once overflows the stack.
	for (let i = 0; i < bytes.length; i += 0x8000) {
		binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
	}
	return btoa(binary);
}

function escapeHtml(text: string): string {
	return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

/**
 * The page of an offline copy. The viewer's code and styles go in as data URLs, so nothing in
 * them can end their element early, and every "<" of the data is escaped for the same reason
 * (JSON reads "<" back as "<").
 */
export function offlineHtml(copy: OfflineCopy, viewer: { js: string; css: string }, title: string): string {
	const data = JSON.stringify(copy).replaceAll('<', '\\u003c');
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<link rel="stylesheet" href="data:text/css;base64,${base64(viewer.css)}">
</head>
<body>
<script type="application/json" id="${DATA_ID}">${data}</script>
<div id="app"></div>
<script src="data:text/javascript;base64,${base64(viewer.js)}"></script>
</body>
</html>
`;
}
