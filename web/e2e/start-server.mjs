// Starts the real Rust server with a fresh data directory, the fake claude and the mock feed.
import { spawn } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const web = resolve(import.meta.dirname, '..');
const work = resolve(web, '.e2e');
const port = Number(process.env.E2E_PORT ?? 18080);
const sitePort = Number(process.env.MOCK_SITE_PORT ?? 18081);

rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
const config = resolve(work, 'anten4.toml');
writeFileSync(
	config,
	`listen = "127.0.0.1:${port}"
data_dir = ${JSON.stringify(resolve(work, 'data'))}
static_dir = ${JSON.stringify(resolve(web, 'build'))}
poll_interval_minutes = 60
hacker_news_api = "http://127.0.0.1:${sitePort}/hn/v0"

[claude]
bin = ${JSON.stringify(resolve(web, '../server/tests/fixtures/fake-claude'))}
generation_model = "haiku"
max_concurrent_generations = 2
timeout_minutes = 1
yomiyasu_skill_dir = ${JSON.stringify(resolve(web, '../server/tests/fixtures/fake-yomiyasu'))}

[[feeds]]
name = "Mock News"
url = "http://127.0.0.1:${sitePort}/rss.xml"
color = "#ff6600"

[[feeds]]
name = "Mock Blog"
url = "http://127.0.0.1:${sitePort}/atom.xml"
color = "#3366cc"

[[feeds]]
name = "Mock HN"
url = "http://127.0.0.1:${sitePort}/hn.xml"
color = "#22aa55"

[[feeds]]
name = "Mock Offline"
url = "http://127.0.0.1:${sitePort}/offline.xml"
color = "#aa33aa"

[[feeds]]
name = "Mock Hang"
url = "http://127.0.0.1:${sitePort}/hang.xml"
color = "#888800"
`
);

const server = spawn('cargo', ['run', '--quiet', '--manifest-path', resolve(web, '../server/Cargo.toml'), '--', config], {
	stdio: 'inherit'
});
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => server.kill(signal));
server.on('exit', (code) => process.exit(code ?? 1));
