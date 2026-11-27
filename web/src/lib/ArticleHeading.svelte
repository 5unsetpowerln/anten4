<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { ArticleSummary } from './api.ts';
	import { relativeTime } from './format.ts';

	let { article, children }: { article: ArticleSummary; children?: Snippet } = $props();
</script>

<header>
	<h1>{article.title}</h1>
	<p class="meta">
		{#if article.ad}
			<span class="ad">Ad</span>
		{/if}
		<span>{article.domain}</span>
		<span aria-hidden="true">&middot;</span>
		<time datetime={article.added_at} title={new Date(article.added_at).toLocaleString()}>
			Added {relativeTime(article.added_at)}
		</time>
		<span aria-hidden="true">&middot;</span>
		<a href={article.url} target="_blank" rel="noopener noreferrer">Original page</a>
	</p>
	{@render children?.()}
</header>

<style>
	header {
		margin-bottom: var(--space-4);
	}

	h1 {
		margin: 0 0 var(--space-2);
		font-size: 1.625rem;
		line-height: 1.3;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1) var(--space-2);
		margin: 0;
		color: var(--muted);
		font-size: var(--text-sm);
	}

	.meta span:first-child {
		overflow-wrap: anywhere;
	}
</style>
