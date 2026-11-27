<script lang="ts">
	import { Button, Tabs } from 'bits-ui';
	import { onDestroy, onMount } from 'svelte';
	import Chat from '#lib/Chat.svelte';
	import Markdown from '#lib/Markdown.svelte';
	import SplitView from '#lib/SplitView.svelte';
	import {
		errorMessage,
		generate,
		getArticle,
		openStream,
		type ArticleDetail,
		type GenKind
	} from '#lib/api.ts';
	import { compactNumber, kindLabel, relativeTime } from '#lib/format.ts';

	let { id }: { id: number } = $props();

	/** While `polishing`, `partial` holds the finished draft that yomiyasu is rewriting. */
	type Generation = { busy: boolean; partial: string; polishing: boolean; error: string | null };
	const idle = (): Generation => ({ busy: false, partial: '', polishing: false, error: null });

	let article = $state<ArticleDetail | null>(null);
	let loadError = $state<string | null>(null);
	let tab = $state('original');
	let tabs = $state<HTMLElement | null>(null);
	/** The article's pane, which scrolls apart from the chat. */
	let reading = $state<HTMLElement | null>(null);
	const generation = $state<Record<GenKind, Generation>>({
		translation: idle(),
		summary: idle()
	});
	const stopStreams: (() => void)[] = [];
	let pollTimer: ReturnType<typeof setTimeout> | undefined;
	let destroyed = false;

	async function refresh(): Promise<ArticleDetail | null> {
		try {
			article = await getArticle(id);
			loadError = null;
			return article;
		} catch (e) {
			loadError = errorMessage(e);
			return null;
		}
	}

	async function init() {
		const loaded = await refresh();
		if (!loaded || destroyed) return;
		if (loaded.extract.state === 'pending') {
			pollTimer = setTimeout(init, 3000);
		} else if (loaded.extract.state === 'ready') {
			start(loaded, 'translation');
			start(loaded, 'summary');
		}
	}

	/** Generates `kind` unless it exists, and follows the output live. */
	async function start(loaded: ArticleDetail, kind: GenKind) {
		if (loaded[kind] !== null) return;
		generation[kind] = { ...idle(), busy: true };
		if (!loaded.running[kind]) {
			try {
				await generate(id, kind);
			} catch (e) {
				generation[kind] = { ...idle(), error: errorMessage(e) };
				return;
			}
		}
		if (destroyed) return;
		stopStreams.push(
			openStream(
				id,
				kind,
				// Every connection replays the job from its start, the stage included.
				() => (generation[kind] = { ...idle(), busy: true }),
				async (event) => {
					if (event.type === 'text') {
						generation[kind].partial += event.text;
					} else if (event.type === 'stage') {
						generation[kind].polishing = event.stage === 'polishing';
					} else if (event.type === 'error') {
						generation[kind] = { ...idle(), error: event.message };
					} else if (event.type === 'done') {
						await refresh();
						generation[kind] = idle();
					}
				}
			)
		);
	}

	async function retry(kind: GenKind) {
		const loaded = await refresh();
		if (loaded) start(loaded, kind);
	}

	// Switching tabs deep inside a long text would otherwise land somewhere in the middle of the other one.
	function keepTabsInView() {
		if (!tabs || !reading) return;
		const top = tabs.getBoundingClientRect().top - reading.getBoundingClientRect().top + reading.scrollTop;
		if (reading.scrollTop > top) reading.scrollTo({ top });
	}

	onMount(init);

	onDestroy(() => {
		destroyed = true;
		clearTimeout(pollTimer);
		for (const stop of stopStreams) stop();
	});
</script>

<svelte:head>
	<title>{article ? `${article.title} - anten4` : 'anten4'}</title>
</svelte:head>

{#snippet generated(loaded: ArticleDetail, kind: GenKind)}
	{@const text = loaded[kind]}
	{@const gen = generation[kind]}
	{#if text !== null}
		<Markdown source={text} lang="ja" />
	{:else if gen.error !== null}
		<div class="notice" role="alert">
			<p class="error">{gen.error}</p>
			<Button.Root class="btn" onclick={() => retry(kind)}>Retry</Button.Root>
		</div>
	{:else if gen.busy}
		<p class="status">
			<span class="spinner"></span>
			{#if gen.polishing}
				Polishing with yomiyasu... The draft below is replaced when it is done.
			{:else}
				Generating... This takes from 30 seconds to a few minutes.
			{/if}
		</p>
		{#if gen.partial}
			<Markdown source={gen.partial} lang="ja" />
		{/if}
	{:else if loaded.extract.state === 'pending'}
		<p class="status muted">Waiting for the article to be fetched...</p>
	{:else if loaded.extract.state === 'failed'}
		<p class="status muted">Not available because the article could not be extracted.</p>
	{:else}
		<div class="notice">
			<p class="muted">Not generated yet.</p>
			<Button.Root class="btn" onclick={() => retry(kind)}>Generate</Button.Root>
		</div>
	{/if}
{/snippet}

<SplitView separatorLabel="Resize chat" storageKey="anten4.chat-size">
	{#snippet main()}
		<div class="reading" bind:this={reading}>
			<div class="content">
				{#if loadError}
					<p class="error" role="alert">{loadError}</p>
				{/if}

				{#if article}
					<article>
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
							{#if article.usage.total > 0}
								<p class="usage" aria-label="Tokens used for this article">
									<span class="usage-total">{compactNumber(article.usage.total)} tokens</span>
									{#each article.usage.by_kind as kind (kind.name)}
										<span>{kindLabel(kind.name)} {compactNumber(kind.total)}</span>
									{/each}
								</p>
							{/if}
						</header>

						<Tabs.Root bind:value={tab} bind:ref={tabs} onValueChange={keepTabsInView}>
							<div class="bar">
								<Tabs.List class="tab-list">
									<Tabs.Trigger class="tab" value="original">Original</Tabs.Trigger>
									<Tabs.Trigger class="tab" value="translation" data-busy={generation.translation.busy || undefined}>
										Japanese
									</Tabs.Trigger>
									<Tabs.Trigger class="tab" value="summary" data-busy={generation.summary.busy || undefined}>
										Summary
									</Tabs.Trigger>
								</Tabs.List>
							</div>

							<Tabs.Content class="panel" value="original">
								{#if article.extract.state === 'pending'}
									<p class="status"><span class="spinner"></span> Fetching the article...</p>
								{:else if article.extract.state === 'failed'}
									<div class="notice" role="alert">
										<p class="error">Could not extract the article.</p>
										{#if article.extract.error}
											<p class="error">{article.extract.error}</p>
										{/if}
										<a href={article.url} target="_blank" rel="noopener noreferrer">Read it on the original page</a>
									</div>
								{:else if article.original !== null}
									<Markdown source={article.original} />
								{/if}
							</Tabs.Content>
							<Tabs.Content class="panel" value="translation">
								{@render generated(article, 'translation')}
							</Tabs.Content>
							<Tabs.Content class="panel" value="summary">
								{@render generated(article, 'summary')}
							</Tabs.Content>
						</Tabs.Root>
					</article>
				{:else if !loadError}
					<p class="status muted"><span class="spinner"></span> Loading...</p>
				{/if}
			</div>
		</div>
	{/snippet}
	{#snippet side()}
		{#if article}
			<Chat articleId={article.id} workspace={article.workspace} onTurnEnd={refresh} />
		{/if}
	{/snippet}
</SplitView>

<style>
	.reading {
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	/* The column of the other pages. The pane itself has no padding, so the tab bar sticks to its top. */
	.content {
		max-width: calc(var(--page-width) + 2 * var(--gutter));
		margin: 0 auto;
		padding: var(--space-5) var(--gutter) var(--space-7);
	}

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

	.usage {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-3);
		margin: var(--space-1) 0 0;
		color: var(--muted);
		font-size: var(--text-xs);
		font-variant-numeric: tabular-nums;
	}

	.usage-total {
		color: var(--text);
		font-weight: 600;
	}

	.meta span:first-child {
		overflow-wrap: anywhere;
	}

	.bar {
		position: sticky;
		top: 0;
		z-index: 10;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) 0;
		border-bottom: 1px solid var(--border);
		background: var(--bg);
	}

	.status {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin: 0 0 var(--space-4);
		font-size: var(--text-sm);
	}

	.notice {
		display: grid;
		justify-items: start;
		gap: var(--space-2);
	}

	.notice p {
		margin: 0;
		overflow-wrap: anywhere;
	}

	/* Bits UI renders the tab elements, so reach them through this component's <article>. */
	article :global {
		.tab-list {
			display: flex;
			flex: 1;
			min-width: 0;
			gap: 2px;
			padding: 3px;
			border-radius: var(--radius-2);
			background: var(--surface-2);
		}

		.tab {
			position: relative;
			flex: 1;
			min-width: 0;
			min-height: 30px;
			padding: 0 var(--space-2);
			border: 0;
			border-radius: 7px;
			background: transparent;
			color: var(--muted);
			font-size: var(--text-sm);
			font-weight: 550;
			white-space: nowrap;
			overflow: hidden;
			text-overflow: ellipsis;
			cursor: pointer;
		}

		.tab[data-state='active'] {
			background: var(--surface);
			color: var(--text);
			box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
		}

		/* A dot on the tab while its text is being generated. */
		.tab[data-busy]::after {
			content: '';
			position: absolute;
			top: 5px;
			right: 5px;
			width: 6px;
			height: 6px;
			border-radius: 50%;
			background: var(--accent);
			animation: pulse 1.2s ease-in-out infinite;
		}

		.panel {
			max-width: var(--measure);
			padding-top: var(--space-5);
			font-size: var(--text-reading);
		}

		.panel:focus-visible {
			outline: none;
		}
	}
</style>
