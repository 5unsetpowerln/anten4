<script lang="ts">
	import { page } from '$app/state';
	import { Button, Checkbox } from 'bits-ui';
	import { onMount } from 'svelte';
	import {
		cancelOfflineRun,
		errorMessage,
		followOfflineRun,
		getOfflineBundle,
		getOfflineStatus,
		getSources,
		startOfflineRun,
		type OfflineRun,
		type OfflineStatus,
		type OfflineTask,
		type Selection,
		type Source,
		type Tokens
	} from '#lib/api.ts';
	import { compactNumber } from '#lib/format.ts';
	import { offlineHtml, type OfflineCopy } from '#lib/offline.ts';
	import { addDays, formatDate, parseDate, rangeLabel, weekStart } from '#lib/week.ts';

	/** What the form asks for: local dates, both included, and the chosen sources. */
	type Choice = { from: string; to: string; sources: string[] };

	const thisWeek = weekStart(new Date());
	let from = $state(page.url.searchParams.get('from') ?? formatDate(thisWeek));
	let to = $state(page.url.searchParams.get('to') ?? formatDate(addDays(thisWeek, 6)));
	let sources = $state<Source[]>([]);
	let chosen = $state<string[]>([]);

	let status = $state<OfflineStatus | null>(null);
	let run = $state<OfflineRun | null>(null);
	let error = $state<string | null>(null);
	/** The choice to save once the run generating its documents has finished. */
	let pending = $state<Choice | null>(null);
	let saving = $state<AbortController | null>(null);
	let saved = $state<string | null>(null);

	const choice = $derived.by<Choice | null>(() => {
		const first = parseDate(from);
		const last = parseDate(to);
		if (!first || !last || first > last || chosen.length === 0) return null;
		return { from, to, sources: chosen };
	});
	const active = $derived(run !== null && !run.finished);

	/** The form's choice that the selection of a run was made from. */
	function choiceOf(selection: Selection): Choice {
		return {
			from: formatDate(new Date(selection.since)),
			to: formatDate(addDays(new Date(selection.until), -1)),
			sources: selection.sources
		};
	}

	function selectionOf(choice: Choice): Selection {
		return {
			since: parseDate(choice.from)!.toISOString(),
			until: addDays(parseDate(choice.to)!, 1).toISOString(),
			sources: choice.sources
		};
	}

	/** The server writes times in its own format, so compare them as times. */
	function sameSelection(a: Selection, b: Selection): boolean {
		return (
			Date.parse(a.since) === Date.parse(b.since) &&
			Date.parse(a.until) === Date.parse(b.until) &&
			a.sources.join('\n') === b.sources.join('\n')
		);
	}

	const total = (tokens: Tokens) => tokens.input + tokens.output + tokens.cache_creation + tokens.cache_read;

	onMount(() => {
		getSources()
			.then((list) => {
				sources = list;
				chosen = list.map((source) => source.name);
			})
			.catch((e) => (error = errorMessage(e)));
		return followOfflineRun((latest) => {
			run = latest;
			if (latest?.finished && pending && sameSelection(latest.selection, selectionOf(pending))) {
				finishPending(latest, pending);
			}
		});
	});

	// The counts follow the form, and are read again when a run ends.
	$effect(() => {
		const current = choice;
		void run?.finished;
		if (!current) {
			status = null;
			return;
		}
		let stale = false;
		const timer = setTimeout(async () => {
			try {
				const next = await getOfflineStatus(selectionOf(current));
				if (!stale) status = next;
			} catch (e) {
				if (!stale) error = errorMessage(e);
			}
		}, 200);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});

	function finishPending(latest: OfflineRun, waiting: Choice) {
		pending = null;
		// A cancelled run or failed documents leave the choice to the user.
		if (latest.tasks.every((task) => task.state === 'done')) save(waiting);
	}

	async function download() {
		if (!choice) return;
		error = null;
		saved = null;
		const current = choice;
		try {
			const counts = await getOfflineStatus(selectionOf(current));
			if (counts.missing === 0) return await save(current);
			pending = current;
			// The run itself arrives through the stream, which also reports when it finishes.
			const started = await startOfflineRun(selectionOf(current));
			// Nothing was left to generate after all (e.g. it was generated meanwhile).
			if (started.finished && pending === current) finishPending(started, current);
		} catch (e) {
			pending = null;
			error = errorMessage(e);
		}
	}

	/** Retries the failed documents of the last run, then saves. */
	async function retry() {
		if (!run) return;
		({ from, to, sources: chosen } = choiceOf(run.selection));
		await download();
	}

	async function save(current: Choice) {
		const controller = new AbortController();
		saving = controller;
		try {
			const text = async (path: string) => {
				const res = await fetch(path, { signal: controller.signal });
				if (!res.ok) throw new Error(`Could not load ${path}: HTTP ${res.status}`);
				return res.text();
			};
			const [bundle, js, css] = await Promise.all([
				getOfflineBundle(selectionOf(current), controller.signal),
				text('/offline/viewer.js'),
				text('/offline/viewer.css')
			]);
			const copy: OfflineCopy = { ...current, saved_at: new Date().toISOString(), articles: bundle.articles };
			const label = rangeLabel(parseDate(current.from)!, parseDate(current.to)!);
			const url = URL.createObjectURL(new Blob([offlineHtml(copy, { js, css }, `anten4 - ${label}`)], { type: 'text/html' }));
			const link = document.createElement('a');
			link.href = url;
			link.download = `anten4-${current.from}-to-${current.to}.html`;
			link.click();
			setTimeout(() => URL.revokeObjectURL(url), 60_000);
			saved = `${link.download} (${bundle.articles.length} articles)`;
		} catch (e) {
			if (!controller.signal.aborted) error = errorMessage(e);
		} finally {
			if (saving === controller) saving = null;
		}
	}

	/** Stops at once: the generation on the server and the file being put together here. */
	async function cancel() {
		pending = null;
		saving?.abort();
		saving = null;
		if (!active) return;
		try {
			run = await cancelOfflineRun();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	function toggle(name: string, on: boolean) {
		chosen = on ? [...chosen, name] : chosen.filter((source) => source !== name);
	}

	const STATES: Record<OfflineTask['state'], string> = {
		waiting: 'Waiting',
		drafting: 'Drafting',
		polishing: 'Polishing with yomiyasu',
		done: 'Done',
		failed: 'Failed',
		cancelled: 'Cancelled'
	};

	const counts = $derived.by(() => {
		const tasks = run?.tasks ?? [];
		const count = (...states: OfflineTask['state'][]) => tasks.filter((task) => states.includes(task.state)).length;
		return {
			done: count('done'),
			running: count('drafting', 'polishing'),
			waiting: count('waiting'),
			failed: count('failed'),
			tokens: tasks.reduce((sum, task) => sum + total(task.tokens), 0)
		};
	});
</script>

<svelte:head>
	<title>Download for offline - anten4</title>
</svelte:head>

<h1>Download for offline</h1>
<p class="muted intro">
	Saves the chosen articles with their translations and summaries as one HTML file that opens without a
	network. Missing translations and summaries are generated first.
</p>

<form
	onsubmit={(event) => {
		event.preventDefault();
		download();
	}}
>
	<div class="dates">
		<label>From <input class="field" type="date" bind:value={from} max={to} required /></label>
		<label>To <input class="field" type="date" bind:value={to} min={from} required /></label>
	</div>

	<fieldset>
		<legend>Sources</legend>
		{#each sources as source (source.name)}
			<label class="source">
				<Checkbox.Root
					class="checkbox"
					checked={chosen.includes(source.name)}
					onCheckedChange={(on) => toggle(source.name, on)}
					aria-label={source.name}
				>
					{#snippet children({ checked })}
						{#if checked}<span class="check" aria-hidden="true"></span>{/if}
					{/snippet}
				</Checkbox.Root>
				<span class="mark" style:--source-color={source.color}>{source.name}</span>
			</label>
		{/each}
	</fieldset>

	<p class="status" aria-live="polite">
		{#if !choice}
			Choose a period and at least one source.
		{:else if status}
			{status.articles} {status.articles === 1 ? 'article' : 'articles'} &middot; {status.generated} of {status.generated + status.missing} translations and
			summaries ready
			{#if status.without_body > 0}&middot; {status.without_body} without a body{/if}
		{/if}
	</p>

	<div class="actions">
		<Button.Root type="submit" class="btn primary" disabled={!choice || active || pending !== null || saving !== null}>
			{#if status && status.missing > 0}
				Generate {status.missing} and download
			{:else}
				Download
			{/if}
		</Button.Root>
		{#if active || saving}
			<Button.Root type="button" class="btn" onclick={cancel}>Cancel</Button.Root>
		{/if}
	</div>
</form>

{#if error}
	<p class="error" role="alert">{error}</p>
{/if}
{#if saving}
	<p class="progress"><span class="spinner"></span> Putting the file together...</p>
{/if}
{#if saved}
	<p class="progress">Saved {saved}.</p>
{/if}

{#if run && run.tasks.length > 0}
	<section aria-label="Generation">
		<h2>
			{active ? 'Generating' : 'Last generation'}:
			{counts.done} of {run.tasks.length} done
			{#if counts.running}&middot; {counts.running} running{/if}
			{#if counts.waiting}&middot; {counts.waiting} waiting{/if}
			{#if counts.failed}&middot; {counts.failed} failed{/if}
			&middot; {compactNumber(counts.tokens)} tokens
		</h2>
		{#if active}
			<p class="muted">Generation goes on on the server if you leave this page.</p>
		{/if}
		<ul class="tasks">
			{#each run.tasks as task (`${task.article_id}-${task.kind}`)}
				<li data-state={task.state}>
					<a href="/articles/{task.article_id}">{task.title}</a>
					<div class="line">
						<span class="state">
							{task.kind === 'translation' ? 'Japanese' : 'Summary'} &middot;
							{#if task.state === 'drafting' || task.state === 'polishing'}<span class="spinner"></span>{/if}
							{STATES[task.state]}
						</span>
						<span
							class="tokens"
							title="input {task.tokens.input}, output {task.tokens.output}, cache write {task.tokens
								.cache_creation}, cache read {task.tokens.cache_read}"
						>
							{compactNumber(total(task.tokens))} tokens
						</span>
					</div>
					{#if task.error}
						<p class="error">{task.error}</p>
					{/if}
				</li>
			{/each}
		</ul>
		{#if run.finished && counts.failed > 0}
			<div class="actions">
				<Button.Root class="btn" onclick={retry} disabled={saving !== null}>Retry</Button.Root>
				<Button.Root class="btn" onclick={() => run && save(choiceOf(run.selection))} disabled={saving !== null}>
					Download without them
				</Button.Root>
			</div>
		{/if}
	</section>
{/if}

<style>
	h1 {
		margin: 0 0 var(--space-2);
		font-size: 1.375rem;
	}

	.intro {
		margin: 0 0 var(--space-5);
		font-size: var(--text-sm);
	}

	form {
		display: grid;
		gap: var(--space-4);
	}

	.dates {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
	}

	.dates label {
		display: grid;
		gap: var(--space-1);
		font-size: var(--text-sm);
		font-weight: 600;
	}

	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2) var(--space-4);
		margin: 0;
		padding: 0;
		border: 0;
	}

	legend {
		margin-bottom: var(--space-2);
		padding: 0;
		font-size: var(--text-sm);
		font-weight: 600;
	}

	.source {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
		cursor: pointer;
	}

	.mark {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}

	.mark::before {
		content: '';
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--source-color, var(--muted));
	}

	/* Bits UI renders the checkbox as a button. */
	form :global(.checkbox) {
		display: inline-grid;
		place-items: center;
		width: 20px;
		height: 20px;
		padding: 0;
		border: 1px solid var(--border-strong);
		border-radius: 5px;
		background: var(--surface);
		cursor: pointer;
	}

	form :global(.checkbox[data-state='checked']) {
		border-color: var(--accent);
		background: var(--accent);
	}

	.check {
		width: 5px;
		height: 10px;
		border-right: 2px solid var(--on-accent);
		border-bottom: 2px solid var(--on-accent);
		rotate: 45deg;
		translate: 0 -1px;
	}

	.status {
		min-height: 1.5em;
		margin: 0;
		color: var(--muted);
		font-size: var(--text-sm);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}

	.progress {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
	}

	section {
		margin-top: var(--space-6);
	}

	section > p {
		margin: 0;
		font-size: var(--text-sm);
	}

	h2 {
		margin: 0 0 var(--space-1);
		font-size: 1rem;
		font-variant-numeric: tabular-nums;
	}

	.tasks {
		margin: var(--space-3) 0;
		padding: 0;
		list-style: none;
	}

	.tasks li {
		padding: var(--space-2) 0;
		border-bottom: 1px solid var(--border);
		font-size: var(--text-sm);
	}

	.tasks a {
		color: var(--text);
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.line {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 var(--space-3);
		margin-top: 2px;
	}

	.state {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		color: var(--muted);
	}

	.tokens {
		font-variant-numeric: tabular-nums;
	}

	li[data-state='done'] .state {
		color: var(--text);
	}

	li[data-state='failed'] .state {
		color: var(--danger);
	}

	.tasks .error {
		margin: var(--space-1) 0 0;
		overflow-wrap: anywhere;
	}
</style>
