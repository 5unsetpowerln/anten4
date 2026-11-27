<script lang="ts">
	import ArticleHeading from '#lib/ArticleHeading.svelte';
	import ArticleRow from '#lib/ArticleRow.svelte';
	import Markdown from '#lib/Markdown.svelte';
	import ReaderTabs from '#lib/ReaderTabs.svelte';
	import type { OfflineCopy } from '#lib/offline.ts';
	import { parseDate, rangeLabel } from '#lib/week.ts';

	let { copy }: { copy: OfflineCopy } = $props();

	const period = $derived(rangeLabel(parseDate(copy.from)!, parseDate(copy.to)!));
	const now = Date.now();

	// The page is a file, so it moves between the list and an article with the URL's hash.
	let hash = $state(location.hash);
	$effect(() => {
		const onHashChange = () => {
			hash = location.hash;
			// Going back restores the list's scroll position; opening an article starts at its top.
			if (hash.startsWith('#/articles/')) scrollTo(0, 0);
		};
		addEventListener('hashchange', onHashChange);
		return () => removeEventListener('hashchange', onHashChange);
	});
	const article = $derived.by(() => {
		const id = Number(/^#\/articles\/(\d+)$/.exec(hash)?.[1]);
		return copy.articles.find((article) => article.id === id) ?? null;
	});
</script>

<svelte:head>
	<title>{article ? `${article.title} - anten4` : `${period} - anten4`}</title>
</svelte:head>

{#snippet text(source: string | null, lang: string | undefined, missing: string)}
	{#if source !== null}
		<Markdown {source} {lang} />
	{:else}
		<p class="muted">{missing}</p>
	{/if}
{/snippet}

<header>
	<div class="bar">
		<a class="brand" href="#/">anten4</a>
		<span class="muted">Offline copy &middot; {copy.sources.join(', ')}</span>
	</div>
</header>

<main>
	{#if article}
		{@const shown = article}
		<article>
			<ArticleHeading article={shown} />
			<ReaderTabs>
				{#snippet original()}
					{@render text(shown.original, undefined, 'The article could not be fetched when this copy was saved.')}
				{/snippet}
				{#snippet translation()}
					{@render text(shown.translation, 'ja', 'Not generated when this copy was saved.')}
				{/snippet}
				{#snippet summary()}
					{@render text(shown.summary, 'ja', 'Not generated when this copy was saved.')}
				{/snippet}
			</ReaderTabs>
		</article>
	{:else}
		<h1>{period}</h1>
		{#if copy.articles.length === 0}
			<p class="muted">No articles.</p>
		{:else}
			<ul>
				{#each copy.articles as listed (listed.id)}
					<li><ArticleRow article={listed} href="#/articles/{listed.id}" {now} /></li>
				{/each}
			</ul>
		{/if}
	{/if}
</main>

<style>
	header {
		border-bottom: 1px solid var(--border);
		background: var(--surface);
	}

	.bar,
	main {
		max-width: calc(var(--page-width) + 2 * var(--gutter));
		margin: 0 auto;
		padding: 0 var(--gutter);
	}

	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-4);
		min-height: 56px;
		font-size: var(--text-xs);
	}

	.brand {
		color: var(--text);
		font-size: 1.125rem;
		font-weight: 700;
		letter-spacing: -0.01em;
		text-decoration: none;
	}

	main {
		padding-top: var(--space-5);
		padding-bottom: var(--space-7);
	}

	h1 {
		margin: 0 0 var(--space-2);
		font-size: 1.125rem;
		text-align: center;
	}

	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		padding: var(--space-3) 0;
		border-bottom: 1px solid var(--border);
	}
</style>
