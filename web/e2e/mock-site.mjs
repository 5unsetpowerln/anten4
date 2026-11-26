// A stand-in for the news sites: one RSS feed and article pages.
import { createServer } from 'node:http';

const port = Number(process.env.MOCK_SITE_PORT ?? 18081);
const base = `http://127.0.0.1:${port}`;

const feed = `<?xml version="1.0"?>
<rss version="2.0"><channel><title>Mock</title><link>${base}</link><description>mock</description>
<item><title>Lighthouse automation</title><link>${base}/articles/lighthouse</link></item>
<item><title>Chat about clocks</title><link>${base}/articles/clocks</link></item>
<item><title>Narrow screens</title><link>${base}/articles/narrow</link></item>
</channel></rss>`;

function article(name) {
	// SLOW makes the fake claude stream its answer in visible steps.
	const paragraph =
		`SLOW The ${name} story begins on a quiet morning. Engineers studied the problem for weeks, ` +
		'wrote careful notes about every failure, and shared what they learned with the whole team. ' +
		'A_very_long_unbroken_identifier_that_must_not_widen_the_page_on_a_narrow_phone_screen_ever.';
	return `<!doctype html><html><head><title>${name} | Mock Site</title></head><body>
<nav><a href="/">Home</a></nav>
<article><h1>The ${name} story</h1>
<p>${paragraph}</p><p>${paragraph}</p><p>${paragraph}</p>
<pre><code>${'x'.repeat(300)}</code></pre>
<p>${paragraph}</p></article></body></html>`;
}

createServer((req, res) => {
	if (req.url === '/rss.xml') {
		res.writeHead(200, { 'content-type': 'application/rss+xml' }).end(feed);
		return;
	}
	const match = req.url?.match(/^\/articles\/([\w-]+)$/);
	if (match) {
		res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(article(match[1]));
		return;
	}
	res.writeHead(404).end('not found');
}).listen(port, '127.0.0.1');
