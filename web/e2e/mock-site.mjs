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

// A second source: one story is also in the RSS feed, one only here.
const atom = `<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>Mock Blog</title><id>urn:mock-blog</id><updated>2026-11-27T00:00:00Z</updated>
<entry><title>Chat about clocks</title><id>urn:clocks</id><updated>2026-11-27T00:00:00Z</updated><link href="${base}/articles/clocks"/></entry>
<entry><title>Blog only story</title><id>urn:blog-only</id><updated>2026-11-27T00:00:00Z</updated><link href="${base}/articles/blog-only"/></entry>
</feed>`;

function article(name) {
	// SLOW makes the fake claude stream its answer in visible steps; HANG makes it wait until it is killed.
	const marker = name === 'hang' ? 'HANG' : 'SLOW';
	const paragraph =
		`${marker} The ${name} story begins on a quiet morning. Engineers studied the problem for weeks, ` +
		'wrote careful notes about every failure, and shared what they learned with the whole team. ' +
		'A_very_long_unbroken_identifier_that_must_not_widen_the_page_on_a_narrow_phone_screen_ever.';
	return `<!doctype html><html><head><title>${name} | Mock Site</title></head><body>
<nav><a href="/">Home</a></nav>
<article><h1>The ${name} story</h1>
<p>${paragraph}</p><p>${paragraph}</p><p>${paragraph}</p>
<pre><code>${'x'.repeat(300)}</code></pre>
<p>${paragraph}</p></article></body></html>`;
}

// A Hacker News feed with a story and a job post (an ad), and the API that tells them apart.
const hn = `<?xml version="1.0"?>
<rss version="2.0"><channel><title>Mock HN</title><link>${base}</link><description>mock</description>
<item><title>HN story</title><link>${base}/articles/hn-story</link><comments>https://news.ycombinator.com/item?id=901</comments></item>
<item><title>Acme is looking for engineers</title><link>${base}/articles/hn-job</link><comments>https://news.ycombinator.com/item?id=902</comments></item>
</channel></rss>`;

// Feeds of their own for downloading for offline reading, which no other test opens.
const offline = `<?xml version="1.0"?>
<rss version="2.0"><channel><title>Mock Offline</title><link>${base}</link><description>mock</description>
<item><title>Offline one</title><link>${base}/articles/offline-one</link></item>
<item><title>Offline two</title><link>${base}/articles/offline-two</link></item>
</channel></rss>`;

const hang = `<?xml version="1.0"?>
<rss version="2.0"><channel><title>Mock Hang</title><link>${base}</link><description>mock</description>
<item><title>Hanging story</title><link>${base}/articles/hang</link></item>
</channel></rss>`;

createServer((req, res) => {
	if (req.url === '/offline.xml' || req.url === '/hang.xml') {
		res.writeHead(200, { 'content-type': 'application/rss+xml' }).end(req.url === '/hang.xml' ? hang : offline);
		return;
	}
	if (req.url === '/hn.xml') {
		res.writeHead(200, { 'content-type': 'application/rss+xml' }).end(hn);
		return;
	}
	const item = req.url?.match(/^\/hn\/v0\/item\/(\d+)\.json$/);
	if (item) {
		const type = item[1] === '902' ? 'job' : 'story';
		res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ id: Number(item[1]), type }));
		return;
	}
	if (req.url === '/rss.xml') {
		res.writeHead(200, { 'content-type': 'application/rss+xml' }).end(feed);
		return;
	}
	if (req.url === '/atom.xml') {
		res.writeHead(200, { 'content-type': 'application/atom+xml' }).end(atom);
		return;
	}
	const match = req.url?.match(/^\/articles\/([\w-]+)$/);
	if (match) {
		res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(article(match[1]));
		return;
	}
	res.writeHead(404).end('not found');
}).listen(port, '127.0.0.1');
