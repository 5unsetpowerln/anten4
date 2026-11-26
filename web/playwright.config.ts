import { defineConfig, devices } from '@playwright/test';

// End-to-end tests against the real Rust server, which serves the built client (run `npm run build` first),
// uses the fake claude from the server tests and collects a mock feed.
export default defineConfig({
	testDir: 'e2e',
	workers: 1,
	fullyParallel: false,
	use: { baseURL: 'http://127.0.0.1:18080', trace: 'retain-on-failure' },
	projects: [
		// The server state is shared, so each test file uses its own articles and runs in one project.
		{ name: 'desktop', testMatch: 'app.test.ts', use: { ...devices['Desktop Chrome'] } },
		{
			name: 'phone',
			testMatch: 'phone.test.ts',
			use: { ...devices['Desktop Chrome'], viewport: { width: 360, height: 740 }, hasTouch: true }
		}
	],
	webServer: [
		{ command: 'node e2e/mock-site.mjs', url: 'http://127.0.0.1:18081/rss.xml' },
		{ command: 'node e2e/start-server.mjs', url: 'http://127.0.0.1:18080/api/articles', timeout: 180_000 }
	]
});
