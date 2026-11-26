<script lang="ts">
	import { renderMarkdown } from './markdown.ts';

	let { source, lang }: { source: string; lang?: string } = $props();

	const html = $derived(renderMarkdown(source));
</script>

<!-- renderMarkdown sanitizes the HTML. -->
<div class="markdown" {lang}>{@html html}</div>

<style>
	.markdown {
		line-height: 1.75;
		overflow-wrap: break-word;
	}

	.markdown:lang(ja) {
		line-height: 1.9;
		line-break: strict;
	}

	.markdown > :global(:first-child) {
		margin-top: 0;
	}

	.markdown > :global(:last-child) {
		margin-bottom: 0;
	}

	.markdown :global {
		h1,
		h2,
		h3,
		h4,
		h5,
		h6 {
			margin: 1.8em 0 0.6em;
			line-height: 1.35;
			font-weight: 650;
		}

		h1 {
			font-size: 1.6em;
		}

		h2 {
			font-size: 1.35em;
		}

		h3 {
			font-size: 1.15em;
		}

		h4,
		h5,
		h6 {
			font-size: 1em;
		}

		p,
		ul,
		ol,
		dl,
		blockquote,
		pre,
		table,
		figure {
			margin: 0 0 1em;
		}

		ul,
		ol {
			padding-left: 1.5em;
		}

		li + li,
		li > ul,
		li > ol {
			margin-top: 0.3em;
		}

		a {
			color: var(--accent);
			text-underline-offset: 0.15em;
			overflow-wrap: anywhere;
		}

		img,
		svg,
		video {
			max-width: 100%;
			height: auto;
			border-radius: var(--radius-1);
		}

		figcaption {
			margin-top: var(--space-2);
			color: var(--muted);
			font-size: var(--text-sm);
		}

		blockquote {
			margin-left: 0;
			margin-right: 0;
			padding: 0.1em 0 0.1em 1em;
			border-left: 3px solid var(--border-strong);
			color: var(--muted);
		}

		code {
			padding: 0.1em 0.35em;
			border-radius: 4px;
			background: var(--code-bg);
			font-family: var(--font-mono);
			font-size: 0.875em;
		}

		pre {
			overflow-x: auto;
			padding: var(--space-3) var(--space-4);
			border-radius: var(--radius-2);
			background: var(--code-bg);
			line-height: 1.55;
			overflow-wrap: normal;
		}

		pre code {
			padding: 0;
			background: none;
			font-size: 0.85em;
		}

		/* Wide tables scroll inside their own box instead of widening the page. */
		table {
			display: block;
			max-width: 100%;
			overflow-x: auto;
			border-collapse: collapse;
			font-size: 0.9375em;
		}

		th,
		td {
			padding: 0.4em 0.75em;
			border: 1px solid var(--border);
			text-align: left;
			vertical-align: top;
		}

		th {
			background: var(--surface-2);
			font-weight: 600;
		}

		hr {
			margin: 2em 0;
			border: 0;
			border-top: 1px solid var(--border);
		}
	}
</style>
