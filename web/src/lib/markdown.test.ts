// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown.ts';

function render(source: string): HTMLElement {
	const root = document.createElement('div');
	root.innerHTML = renderMarkdown(source);
	return root;
}

describe('renderMarkdown', () => {
	it('renders Markdown', () => {
		const root = render('# Title\n\n- a\n- b\n\n```\ncode\n```');
		expect(root.querySelector('h1')?.textContent).toBe('Title');
		expect(root.querySelectorAll('li')).toHaveLength(2);
		expect(root.querySelector('pre code')?.textContent).toBe('code\n');
	});

	it('removes scripts and event handlers', () => {
		const html = renderMarkdown(
			'<script>alert(1)</script>\n\n<img src="x.png" onerror="alert(2)">\n\n<a href="javascript:alert(3)">x</a>'
		);
		expect(html).not.toMatch(/<script/i);
		expect(html).not.toMatch(/onerror/i);
		expect(html).not.toMatch(/javascript:/i);
		expect(html).toContain('src="x.png"');
	});

	it('removes styles that could restyle the app', () => {
		const html = renderMarkdown('<style>body{display:none}</style>\n\n<p style="position:fixed">x</p>');
		expect(html).not.toMatch(/<style|style=/i);
		expect(html).toContain('<p>x</p>');
	});

	it('opens links in a new tab without an opener or referrer', () => {
		const link = render('[site](https://example.com/)').querySelector('a');
		expect(link?.getAttribute('href')).toBe('https://example.com/');
		expect(link?.getAttribute('target')).toBe('_blank');
		expect(link?.getAttribute('rel')).toBe('noopener noreferrer');
	});

	it('lazy-loads images', () => {
		const img = render('![alt](https://example.com/a.png)').querySelector('img');
		expect(img?.getAttribute('loading')).toBe('lazy');
	});
});
