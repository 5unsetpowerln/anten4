<script lang="ts">
	import type { Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';

	let {
		main,
		side,
		separatorLabel,
		storageKey
	}: {
		main: Snippet;
		/** Placed right of `main` on wide screens and below it on narrow ones. */
		side: Snippet;
		separatorLabel: string;
		/** Where the size of the side pane is kept for the next page. */
		storageKey: string;
	} = $props();

	/** The smallest each pane may get, in rem, side by side and stacked. */
	const LIMITS = {
		columns: { side: 18, main: 20 },
		rows: { side: 12, main: 8 }
	};
	const DEFAULT_SIZE = 0.4;
	const KEY_STEP = 0.05;

	const wide = new MediaQuery('(min-width: 768px)');
	const layout = $derived(wide.current ? 'columns' : 'rows');
	const limits = $derived(LIMITS[layout]);

	let container = $state<HTMLElement | null>(null);
	/** The side pane's share of the container along the split. */
	let size = $state(load());
	let dragging = $state(false);

	function load(): number {
		try {
			const saved = Number(localStorage.getItem(storageKey));
			if (saved > 0 && saved < 1) return saved;
		} catch {
			// Storage can be blocked; the default size still works.
		}
		return DEFAULT_SIZE;
	}

	function save() {
		try {
			localStorage.setItem(storageKey, String(size));
		} catch {
			// The size then lasts only for this page.
		}
	}

	/** Keeps both panes above their limits, as the CSS does when the window is resized. */
	function clamp(value: number): number {
		if (!container) return value;
		const box = container.getBoundingClientRect();
		const length = layout === 'columns' ? box.width : box.height;
		const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
		const min = (limits.side * rem) / length;
		const max = 1 - (limits.main * rem) / length;
		return Math.min(Math.max(value, min), Math.max(min, max));
	}

	/** How far the side pane's edge was from the pointer when it grabbed the separator. */
	let grab = 0;

	function onpointerdown(event: PointerEvent) {
		if (event.button !== 0) return;
		const separator = event.currentTarget as HTMLElement;
		separator.setPointerCapture(event.pointerId);
		const box = separator.getBoundingClientRect();
		// Otherwise the separator would jump under the pointer on the first move.
		grab = layout === 'columns' ? box.right - event.clientX : box.bottom - event.clientY;
		dragging = true;
	}

	function onpointermove(event: PointerEvent) {
		if (!dragging || !container) return;
		const box = container.getBoundingClientRect();
		const share =
			layout === 'columns'
				? (box.right - event.clientX - grab) / box.width
				: (box.bottom - event.clientY - grab) / box.height;
		size = clamp(share);
	}

	function stopDragging() {
		if (!dragging) return;
		dragging = false;
		save();
	}

	function onkeydown(event: KeyboardEvent) {
		const grow = layout === 'columns' ? 'ArrowLeft' : 'ArrowUp';
		const shrink = layout === 'columns' ? 'ArrowRight' : 'ArrowDown';
		if (event.key !== grow && event.key !== shrink) return;
		event.preventDefault();
		size = clamp(clamp(size) + (event.key === grow ? KEY_STEP : -KEY_STEP));
		save();
	}
</script>

<div
	class="split"
	data-layout={layout}
	data-dragging={dragging || undefined}
	style:--size={size}
	style:--side-min="{limits.side}rem"
	style:--main-min="{limits.main}rem"
	bind:this={container}
>
	<div class="pane">{@render main()}</div>
	<!-- A focusable separator is a widget, moved with the pointer and the arrow keys. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="separator"
		role="separator"
		tabindex="0"
		aria-label={separatorLabel}
		aria-orientation={layout === 'columns' ? 'vertical' : 'horizontal'}
		aria-valuenow={Math.round(size * 100)}
		aria-valuemin={0}
		aria-valuemax={100}
		{onpointerdown}
		{onpointermove}
		onpointerup={stopDragging}
		onlostpointercapture={stopDragging}
		{onkeydown}
	></div>
	<div class="pane">{@render side()}</div>
</div>

<style>
	.split {
		display: grid;
		height: 100%;
	}

	.split[data-layout='columns'] {
		grid-template-columns:
			minmax(0, 1fr) auto
			clamp(var(--side-min), calc(var(--size) * 100%), calc(100% - var(--main-min)));
	}

	.split[data-layout='rows'] {
		grid-template-rows:
			minmax(0, 1fr) auto
			clamp(var(--side-min), calc(var(--size) * 100%), calc(100% - var(--main-min)));
	}

	.split[data-dragging] {
		user-select: none;
	}

	.pane {
		display: grid;
		grid-template: minmax(0, 1fr) / minmax(0, 1fr);
		overflow: hidden;
	}

	.separator {
		position: relative;
		z-index: 1;
		background: var(--border);
		touch-action: none;
	}

	.separator:hover,
	[data-dragging] .separator {
		background: var(--accent);
	}

	/* A thin line side by side, with a wider area to grab. */
	[data-layout='columns'] .separator {
		width: 1px;
		cursor: col-resize;
	}

	[data-layout='columns'] .separator::before {
		content: '';
		position: absolute;
		inset: 0 -5px;
	}

	/* Stacked on a phone, a bar with a grip that is easy to touch. */
	[data-layout='rows'] .separator {
		height: 14px;
		border-block: 1px solid var(--border);
		background: var(--surface);
		cursor: row-resize;
	}

	[data-layout='rows'] .separator::after {
		content: '';
		position: absolute;
		inset: 0;
		width: 36px;
		height: 4px;
		margin: auto;
		border-radius: 2px;
		background: var(--border-strong);
	}

	[data-layout='rows'] .separator:hover::after,
	[data-layout='rows'][data-dragging] .separator::after {
		background: var(--accent);
	}
</style>
