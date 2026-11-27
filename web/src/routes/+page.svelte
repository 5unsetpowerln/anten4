<script lang="ts">
	import { onMount } from 'svelte';
	import { relativeTime } from '#lib/format.ts';
	import { addWeeks, formatWeek, weekLabel } from '#lib/week.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const label = $derived(weekLabel(data.start));
	let now = $state(Date.now());

	onMount(() => {
		const timer = setInterval(() => (now = Date.now()), 60_000);
		return () => clearInterval(timer);
	});
</script>

<svelte:head>
	<title>{data.isThisWeek ? 'anten4' : `${label} - anten4`}</title>
</svelte:head>

{#snippet weekLink(name: string, weeks: number, enabled: boolean)}
	{#if enabled}
		<a class="btn" href="/?week={formatWeek(addWeeks(data.start, weeks))}">{name}</a>
	{:else}
		<!-- Without an href the link cannot be followed; the role keeps it announced as a disabled link. -->
		<a class="btn" role="link" aria-disabled="true">{name}</a>
	{/if}
{/snippet}

<nav class="weeks" aria-label="Weeks">
	<h1>{label}</h1>
	{@render weekLink('Previous week', -1, data.has_older)}
	{#if !data.isThisWeek}
		<a class="btn ghost" href="/">This week</a>
	{/if}
	{@render weekLink('Next week', 1, data.has_newer)}
</nav>

{#if data.articles.length === 0}
	<p class="muted">No articles in this week.</p>
{:else}
	<ul>
		{#each data.articles as article (article.id)}
			<li>
				<a href="/articles/{article.id}">{article.title}</a>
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
			</li>
		{/each}
	</ul>
{/if}

<style>
	.weeks {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		margin-bottom: var(--space-2);
	}

	.weeks h1 {
		flex-basis: 100%;
		margin: 0;
		font-size: 1.125rem;
		text-align: center;
	}

	.weeks a {
		text-decoration: none;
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
</style>
