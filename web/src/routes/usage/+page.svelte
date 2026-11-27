<script lang="ts">
	import type { UsageBreakdown } from '#lib/api.ts';
	import { percent, windowLabel } from '#lib/format.ts';
	import { usage } from '#lib/usage.svelte.ts';

	const kindNames: Record<string, string> = {
		translation: 'Translation drafts',
		summary: 'Summary drafts',
		polish: 'Polishing (yomiyasu)',
		chat: 'Chat'
	};

	const number = (n: number) => n.toLocaleString('en-US');
	const date = (iso: string) => new Date(iso).toLocaleString();
</script>

<svelte:head>
	<title>Usage - anten4</title>
</svelte:head>

{#snippet breakdown(caption: string, rows: UsageBreakdown[], label: (name: string) => string)}
	<div class="table">
		<table>
			<caption>{caption}</caption>
			<thead>
				<tr>
					<th scope="col"></th>
					<th scope="col">Total</th>
					<th scope="col">Input</th>
					<th scope="col">Output</th>
					<th scope="col">Cache write</th>
					<th scope="col">Cache read</th>
				</tr>
			</thead>
			<tbody>
				{#each rows as row (row.name)}
					<tr>
						<th scope="row">{label(row.name)}</th>
						<td>{number(row.total)}</td>
						<td>{number(row.tokens.input)}</td>
						<td>{number(row.tokens.output)}</td>
						<td>{number(row.tokens.cache_creation)}</td>
						<td>{number(row.tokens.cache_read)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{/snippet}

<h1>Usage</h1>

{#if usage.error}
	<p class="error" role="alert">{usage.error}</p>
{/if}

{#if !usage.summary}
	<p class="muted">Loading...</p>
{:else}
	{@const summary = usage.summary}
	<section aria-labelledby="plan">
		<h2 id="plan">Plan utilization</h2>
		<p class="muted">
			As last reported by Claude Code. This is for the whole account, so it includes Claude used outside anten4.
		</p>
		{#each summary.plan as window (window.name)}
			<div class="window">
				<div class="window-head">
					<span class="window-name">{windowLabel(window.name)}</span>
					<span class="window-value">{percent(window.utilization)}</span>
				</div>
				<div
					class="meter"
					role="meter"
					aria-label="{windowLabel(window.name)} utilization"
					aria-valuemin="0"
					aria-valuemax="100"
					aria-valuenow={Math.round(window.utilization * 100)}
				>
					<div class="fill" style:width={percent(Math.min(window.utilization, 1))}></div>
				</div>
				<p class="muted small">Resets {date(window.resets_at)} &middot; reported {date(window.observed_at)}</p>
			</div>
		{:else}
			<p class="muted">Not reported yet: it arrives with the next Claude Code run.</p>
		{/each}
	</section>

	<section aria-labelledby="tokens">
		<h2 id="tokens">Tokens used by anten4</h2>
		{#if summary.counting_since}
			<p class="muted">
				<strong class="total">{number(summary.total)}</strong> tokens since {date(summary.counting_since)}.
			</p>
			{@render breakdown('By use', summary.by_kind, (name) => kindNames[name] ?? name)}
			{@render breakdown('By model', summary.by_model, (name) => name)}
		{:else}
			<p class="muted">No Claude Code runs recorded yet.</p>
		{/if}
	</section>
{/if}

<style>
	h1 {
		margin: 0 0 var(--space-4);
		font-size: 1.5rem;
	}

	h2 {
		margin: var(--space-6) 0 var(--space-2);
		font-size: 1.125rem;
	}

	section p {
		margin: 0 0 var(--space-3);
		font-size: var(--text-sm);
	}

	.small {
		font-size: var(--text-xs);
	}

	.total {
		color: var(--text);
		font-size: 1.25rem;
		font-variant-numeric: tabular-nums;
	}

	.window {
		margin-bottom: var(--space-4);
	}

	.window-head {
		display: flex;
		justify-content: space-between;
		margin-bottom: var(--space-1);
		font-weight: 600;
	}

	.window-value {
		font-variant-numeric: tabular-nums;
	}

	.meter {
		height: 8px;
		margin-bottom: var(--space-1);
		border-radius: 4px;
		background: var(--surface-2);
		overflow: hidden;
	}

	.fill {
		height: 100%;
		background: var(--accent);
	}

	/* Wide tables scroll inside their own box on narrow screens. */
	.table {
		margin-bottom: var(--space-4);
		overflow-x: auto;
	}

	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
	}

	caption {
		margin-bottom: var(--space-1);
		font-weight: 600;
		text-align: left;
	}

	th,
	td {
		padding: var(--space-1) var(--space-2);
		border-bottom: 1px solid var(--border);
		text-align: right;
		white-space: nowrap;
	}

	th[scope='row'],
	thead th:first-child {
		text-align: left;
	}

	thead th {
		color: var(--muted);
		font-weight: 550;
	}
</style>
