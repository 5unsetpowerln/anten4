<script lang="ts">
	import '../app.css';
	import { beforeNavigate } from '$app/navigation';
	import { updated } from '$app/state';
	import favicon from '#lib/assets/favicon.svg';
	import AddLink from '#lib/AddLink.svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	// The app switches pages without reloading, so an open tab keeps running the client it loaded.
	// Once SvelteKit sees that a new one was deployed, load the next page from the server instead.
	beforeNavigate(({ willUnload, to }) => {
		if (updated.current && !willUnload && to?.url) location.href = to.url.href;
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

<header>
	<div class="bar">
		<a class="brand" href="/">anten4</a>
		<AddLink />
	</div>
</header>

<main>
	{@render children()}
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
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
		min-height: 56px;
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
</style>
