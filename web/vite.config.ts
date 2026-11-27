import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// SPA: the Rust server serves build/ and falls back to index.html for client routes.
			adapter: adapter({ fallback: 'index.html' }),
			// Besides checking when the tab regains focus, check for a new deployment every minute.
			version: { pollInterval: 60_000 }
		})
	],
	server: {
		proxy: {
			'/api': process.env.ANTEN4_API ?? 'http://127.0.0.1:8080'
		}
	},
	test: {
		include: ['src/**/*.test.ts']
	}
});
