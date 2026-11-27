<script lang="ts">
	import { Tabs } from 'bits-ui';
	import type { Snippet } from 'svelte';

	let {
		original,
		translation,
		summary,
		busy = { translation: false, summary: false },
		actions
	}: {
		original: Snippet;
		translation: Snippet;
		summary: Snippet;
		/** Marks the tabs whose text is being generated. */
		busy?: { translation: boolean; summary: boolean };
		/** Buttons placed after the tabs. */
		actions?: Snippet;
	} = $props();

	let tab = $state('original');
	let root = $state<HTMLElement | null>(null);

	// Switching tabs deep inside a long text would otherwise land somewhere in the middle of the other one.
	function keepTabsInView() {
		if (!root) return;
		const top = root.getBoundingClientRect().top + window.scrollY;
		if (window.scrollY > top) window.scrollTo({ top });
	}
</script>

<div class="reader">
	<Tabs.Root bind:value={tab} bind:ref={root} onValueChange={keepTabsInView}>
		<div class="bar">
			<Tabs.List class="tab-list">
				<Tabs.Trigger class="tab" value="original">Original</Tabs.Trigger>
				<Tabs.Trigger class="tab" value="translation" data-busy={busy.translation || undefined}>
					Japanese
				</Tabs.Trigger>
				<Tabs.Trigger class="tab" value="summary" data-busy={busy.summary || undefined}>Summary</Tabs.Trigger>
			</Tabs.List>
			{@render actions?.()}
		</div>

		<Tabs.Content class="panel" value="original">{@render original()}</Tabs.Content>
		<Tabs.Content class="panel" value="translation">{@render translation()}</Tabs.Content>
		<Tabs.Content class="panel" value="summary">{@render summary()}</Tabs.Content>
	</Tabs.Root>
</div>

<style>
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

	/* Bits UI renders the tab elements, so reach them through this component's wrapper. */
	.reader :global {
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
