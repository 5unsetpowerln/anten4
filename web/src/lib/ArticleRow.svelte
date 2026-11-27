<script lang="ts">
	import type { ArticleSummary } from './api.ts';
	import { relativeTime } from './format.ts';

	let { article, href, now }: { article: ArticleSummary; href: string; now: number } = $props();
</script>

<a {href}>{article.title}</a>
<div class="meta">
	{#if article.ad}
		<span class="ad">Ad</span>
	{/if}
	{#each article.sources as source (source.name)}
		<span class="source" style:--source-color={source.color}>{source.name}</span>
	{/each}
	<span class="domain">{article.domain}</span>
	<time datetime={article.added_at} title={new Date(article.added_at).toLocaleString()}>
		{relativeTime(article.added_at, now)}
	</time>
</div>

<style>
	a {
		color: var(--text);
		font-size: 1.0625rem;
		font-weight: 600;
		line-height: 1.4;
		text-decoration: none;
		overflow-wrap: anywhere;
	}

	a:visited {
		color: var(--visited);
	}

	a:hover {
		text-decoration: underline;
		text-underline-offset: 0.15em;
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-2);
		margin-top: var(--space-1);
		color: var(--muted);
		font-size: var(--text-xs);
	}

	.source {
		display: inline-flex;
		flex: none;
		align-items: center;
		gap: 5px;
		font-weight: 600;
	}

	/* The colored dot is the source's mark; sources without a color (manual) get the muted color. */
	.source::before {
		content: '';
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--source-color, var(--muted));
	}

	.domain {
		max-width: 100%;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	time {
		flex: none;
	}
</style>
