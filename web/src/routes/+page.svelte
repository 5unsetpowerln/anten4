<script lang="ts">
	import { onMount } from 'svelte';
	import ArticleRow from '#lib/ArticleRow.svelte';
	import { addDays, addWeeks, formatDate, weekLabel } from '#lib/week.ts';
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
		<a class="btn" href="/?week={formatDate(addWeeks(data.start, weeks))}">{name}</a>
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

<p class="tools">
	<a class="btn ghost" href="/offline?from={formatDate(data.start)}&to={formatDate(addDays(data.start, 6))}">
		Download for offline
	</a>
</p>

{#if data.articles.length === 0}
	<p class="muted">No articles in this week.</p>
{:else}
	<ul>
		{#each data.articles as article (article.id)}
			<li>
				<ArticleRow {article} href="/articles/{article.id}" {now} />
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

	.tools {
		display: flex;
		justify-content: flex-end;
		margin: 0 0 var(--space-2);
	}

	.tools a {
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
</style>
