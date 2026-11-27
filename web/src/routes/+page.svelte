<script lang="ts">
	import { Button } from 'bits-ui';
	import { onMount } from 'svelte';
	import { errorMessage, listArticles } from '#lib/api.ts';
	import { relativeTime } from '#lib/format.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	// Reset by every load, extended by "Load more".
	let articles = $derived(data.articles);
	let nextBefore = $derived(data.next_before);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let now = $state(Date.now());

	onMount(() => {
		const timer = setInterval(() => (now = Date.now()), 60_000);
		return () => clearInterval(timer);
	});

	async function loadMore(before: number) {
		loading = true;
		error = null;
		try {
			const page = await listArticles(before);
			articles = [...articles, ...page.articles];
			nextBefore = page.next_before;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head>
	<title>anten4</title>
</svelte:head>

{#if articles.length === 0}
	<p class="muted">No articles yet. Use "Add link" to add one.</p>
{:else}
	<ul>
		{#each articles as article (article.id)}
			<li>
				<a href="/articles/{article.id}">{article.title}</a>
				<div class="meta">
					{#each article.sources as source (source.name)}
						<span class="source" style:--source-color={source.color}>{source.name}</span>
					{/each}
					<span class="domain">{article.domain}</span>
					<time datetime={article.added_at} title={new Date(article.added_at).toLocaleString()}>
						{relativeTime(article.added_at, now)}
					</time>
				</div>
			</li>
		{/each}
	</ul>
{/if}

{#if nextBefore !== null}
	{@const before = nextBefore}
	<div class="more">
		<Button.Root class="btn" disabled={loading} onclick={() => loadMore(before)}>
			{loading ? 'Loading...' : 'Load more'}
		</Button.Root>
		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
	</div>
{/if}

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		padding: var(--space-3) 0;
		border-bottom: 1px solid var(--border);
	}

	li a {
		color: var(--text);
		font-size: 1.0625rem;
		font-weight: 600;
		line-height: 1.4;
		text-decoration: none;
		overflow-wrap: anywhere;
	}

	li a:visited {
		color: var(--visited);
	}

	li a:hover {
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

	.more {
		display: grid;
		justify-items: center;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}

	.more p {
		margin: 0;
		font-size: var(--text-sm);
	}
</style>
