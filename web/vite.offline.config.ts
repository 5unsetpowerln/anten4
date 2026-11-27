import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

// The viewer of offline copies, built after the app into build/offline as one script and one
// stylesheet, which the app puts into each saved copy.
export default defineConfig({
	plugins: [
		svelte({
			compilerOptions: {
				runes: ({ filename }) => (filename.split(/[/\\]/).includes('node_modules') ? undefined : true)
			}
		})
	],
	// Library builds leave this to the code that uses the library; the viewer is the whole page.
	define: { 'process.env.NODE_ENV': JSON.stringify('production') },
	build: {
		outDir: 'build/offline',
		emptyOutDir: true,
		lib: {
			entry: 'src/offline/main.ts',
			formats: ['iife'],
			name: 'anten4Offline',
			fileName: () => 'viewer.js',
			cssFileName: 'viewer'
		}
	}
});
