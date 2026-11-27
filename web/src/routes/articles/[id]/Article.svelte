<script lang="ts">
	import { Button, Toggle } from 'bits-ui';
	import { onDestroy, onMount } from 'svelte';
	import ArticleHeading from '#lib/ArticleHeading.svelte';
	import Chat from '#lib/Chat.svelte';
	import DockPanel from '#lib/DockPanel.svelte';
	import Markdown from '#lib/Markdown.svelte';
	import ReaderTabs from '#lib/ReaderTabs.svelte';
	import {
		errorMessage,
		generate,
		getArticle,
		openStream,
		type ArticleDetail,
		type GenKind
	} from '#lib/api.ts';
	import { compactNumber, kindLabel } from '#lib/format.ts';

	let { id }: { id: number } = $props();

	/** While `polishing`, `partial` holds the finished draft that yomiyasu is rewriting. */
	type Generation = { busy: boolean; partial: string; polishing: boolean; error: string | null };
	const idle = (): Generation => ({ busy: false, partial: '', polishing: false, error: null });

	let article = $state<ArticleDetail | null>(null);
	let loadError = $state<string | null>(null);
	let chatOpen = $state(false);
	/** Kept here so that closing the chat does not throw away an unsent message. */
	let chatDraft = $state('');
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

{#if loadError}
	<p class="error" role="alert">{loadError}</p>
{/if}

{#if article}
	<!-- Snippets do not see that `article` is set, but they see this constant. -->
	{@const loaded = article}
	<article>
		<ArticleHeading {article}>
			{#if article.usage.total > 0}
				<p class="usage" aria-label="Tokens used for this article">
					<span class="usage-total">{compactNumber(article.usage.total)} tokens</span>
					{#each article.usage.by_kind as kind (kind.name)}
						<span>{kindLabel(kind.name)} {compactNumber(kind.total)}</span>
					{/each}
				</p>
			{/if}
		</ArticleHeading>

		<ReaderTabs busy={{ translation: generation.translation.busy, summary: generation.summary.busy }}>
			{#snippet original()}
				{#if loaded.extract.state === 'pending'}
					<p class="status"><span class="spinner"></span> Fetching the article...</p>
				{:else if loaded.extract.state === 'failed'}
					<div class="notice" role="alert">
						<p class="error">Could not extract the article.</p>
						{#if loaded.extract.error}
							<p class="error">{loaded.extract.error}</p>
						{/if}
						<a href={loaded.url} target="_blank" rel="noopener noreferrer">Read it on the original page</a>
					</div>
				{:else if loaded.original !== null}
					<Markdown source={loaded.original} />
				{/if}
			{/snippet}
			{#snippet translation()}
				{@render generated(loaded, 'translation')}
			{/snippet}
			{#snippet summary()}
				{@render generated(loaded, 'summary')}
			{/snippet}
			{#snippet actions()}
				<Toggle.Root class="btn chat-toggle" bind:pressed={chatOpen}>Chat</Toggle.Root>
			{/snippet}
		</ReaderTabs>
	</article>

	{#if chatOpen}
		<DockPanel resizeLabel="Resize chat" storageKey="anten4.chat">
			<Chat
				articleId={article.id}
				workspace={article.workspace}
				bind:draft={chatDraft}
				onTurnEnd={refresh}
				onClose={() => (chatOpen = false)}
			/>
		</DockPanel>
	{/if}
{:else if !loadError}
	<p class="status muted"><span class="spinner"></span> Loading...</p>
{/if}

<style>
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

	/* Bits UI renders the button, so reach it through this component's <article>. */
	article :global(.chat-toggle[data-state='on']) {
		border-color: var(--accent);
		background: var(--surface-2);
	}
</style>
