// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { DATA_ID, offlineHtml, type OfflineCopy } from './offline.ts';

const hostile = 'Ends </script><script>window.injected = true</script> and <!-- opens a comment';

const copy: OfflineCopy = {
	from: '2026-11-23',
	to: '2026-11-29',
	sources: ['Hacker News'],
	saved_at: '2026-11-28T12:00:00.000Z',
	articles: [
		{
			id: 1,
			// Non-ASCII text must survive the base64 of the viewer and the JSON of the data.
			title: `${hostile} \u65e5\u672c\u8a9e`,
			url: 'https://example.com/a',
			domain: 'example.com',
			added_at: '2026-11-27T03:00:00.000Z',
			sources: [{ name: 'Hacker News', color: '#ff6600' }],
			ad: null,
			original: hostile,
			translation: '\u8a33 </SCRIPT>',
			summary: null
		}
	]
};

const fromDataUrl = (url: string) =>
	new TextDecoder().decode(Uint8Array.from(atob(url.split(',')[1]), (c) => c.charCodeAt(0)));

describe('offlineHtml', () => {
	it('keeps the data and the viewer intact even when they contain markup', () => {
		const viewer = { js: `const s = "</script><!--"; /* \u65e5\u672c\u8a9e */`, css: `.a::before { content: "</style>"; }` };
		const page = new DOMParser().parseFromString(offlineHtml(copy, viewer, `anten4 <${hostile}>`), 'text/html');

		const scripts = [...page.querySelectorAll('script')];
		expect(scripts.map((s) => s.type || s.src.split(',')[0])).toEqual(['application/json', 'data:text/javascript;base64']);
		expect(JSON.parse(page.getElementById(DATA_ID)!.textContent!)).toEqual(copy);
		expect(fromDataUrl(scripts[1].src)).toBe(viewer.js);
		expect(fromDataUrl(page.querySelector('link')!.href)).toBe(viewer.css);
		expect(page.title).toBe(`anten4 <${hostile}>`);
		expect(page.getElementById('app')).not.toBeNull();
	});
});
