<script lang="ts">
	import '../app.css';
	import { beforeNavigate } from '$app/navigation';
	import { page, updated } from '$app/state';
	import { onMount } from 'svelte';
	import favicon from '#lib/assets/favicon.svg';
	import AddLink from '#lib/AddLink.svelte';
	import { compactNumber, percent, windowLabel } from '#lib/format.ts';
	import { followUsage, usage } from '#lib/usage.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	onMount(followUsage);

	// The app switches pages without reloading, so an open tab keeps running the client it loaded.
	// Once SvelteKit sees that a new one was deployed, load the next page from the server instead.
	beforeNavigate(({ willUnload, to }) => {
		if (updated.current && !willUnload && to?.url) location.href = to.url.href;
	});

	// An article's page splits the screen below the header between the article and its chat,
	// each scrolling on its own, so the chat stays in view while reading.
	const split = $derived(page.route.id === '/articles/[id]');
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

<div class:split>
	<header>
		<div class="bar">
			<a class="brand" href="/">anten4</a>
			<a class="usage" href="/usage" aria-label="Usage">
				{#if usage.summary}
					<span>{compactNumber(usage.summary.total)} tokens</span>
					{#each usage.summary.plan as window (window.name)}
						<span>{windowLabel(window.name)} {percent(window.utilization)}</span>
					{/each}
				{:else}
					<span>Usage</span>
				{/if}
			</a>
			<AddLink />
		</div>
	</header>

	<main>
		{@render children()}
	</main>
</div>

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
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
		min-height: 56px;
	}

	.usage {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 0 var(--space-2);
		min-width: 0;
		margin-left: auto;
		color: var(--muted);
		font-size: var(--text-xs);
		font-variant-numeric: tabular-nums;
		text-decoration: none;
	}

	.usage:hover {
		color: var(--text);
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

	.split {
		display: flex;
		flex-direction: column;
		height: 100dvh;
	}

	.split main {
		flex: 1;
		min-height: 0;
		max-width: none;
		padding: 0;
	}
</style>
