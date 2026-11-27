<script lang="ts">
	import type { Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import { innerHeight, innerWidth } from 'svelte/reactivity/window';
	import { dock } from './dock.svelte.ts';

	let {
		children,
		resizeLabel,
		storageKey
	}: {
		children: Snippet;
		resizeLabel: string;
		/** Where the size is kept for the next time, with `-right` or `-bottom` appended. */
		storageKey: string;
	} = $props();

	type Edge = 'right' | 'bottom';

	/**
	 * In rem: the panel's smallest size, and how much of the window the page keeps beside it,
	 * enough to read the article side by side and to see some of it above the panel on a phone.
	 */
	const LIMITS: Record<Edge, { min: number; page: number }> = {
		right: { min: 18, page: 30 },
		bottom: { min: 12, page: 10 }
	};
	const KEY_STEP = 0.05;

	const wide = new MediaQuery('(min-width: 768px)');
	const edge: Edge = $derived(wide.current ? 'right' : 'bottom');
	const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
	const viewport = $derived((edge === 'right' ? innerWidth.current : innerHeight.current) ?? 0);

	/** The size asked for by dragging, per edge; null until the panel is first resized. */
	const wanted = $state<Record<Edge, number | null>>({ right: load('right'), bottom: load('bottom') });
	const initial = $derived(edge === 'right' ? 34 * rem : viewport / 2);
	const size = $derived(Math.round(clamp(wanted[edge] ?? initial)));

	let panel = $state<HTMLElement | null>(null);
	let dragging = $state(false);
	/** How far the pointer was from the panel's inner edge when it grabbed the separator. */
	let grab = 0;

	function load(at: Edge): number | null {
		try {
			const saved = Number(localStorage.getItem(`${storageKey}-${at}`));
			return saved > 0 ? saved : null;
		} catch {
			// Storage can be blocked; the initial size still works.
			return null;
		}
	}

	function resize(value: number) {
		wanted[edge] = clamp(value);
		try {
			localStorage.setItem(`${storageKey}-${edge}`, String(wanted[edge]));
		} catch {
			// The size then lasts only for this page.
		}
	}

	function clamp(value: number): number {
		const min = LIMITS[edge].min * rem;
		const max = viewport - LIMITS[edge].page * rem;
		return Math.min(Math.max(value, min), Math.max(min, max));
	}

	$effect(() => {
		dock.right = edge === 'right' ? size : 0;
		dock.bottom = edge === 'bottom' ? size : 0;
		return () => {
			dock.right = 0;
			dock.bottom = 0;
		};
	});

	function onpointerdown(event: PointerEvent) {
		if (event.button !== 0 || !panel) return;
		(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
		const box = panel.getBoundingClientRect();
		grab = edge === 'right' ? event.clientX - box.left : event.clientY - box.top;
		dragging = true;
	}

	function onpointermove(event: PointerEvent) {
		if (!dragging || !panel) return;
		const box = panel.getBoundingClientRect();
		resize(edge === 'right' ? box.right - (event.clientX - grab) : box.bottom - (event.clientY - grab));
	}

	function onkeydown(event: KeyboardEvent) {
		const grow = edge === 'right' ? 'ArrowLeft' : 'ArrowUp';
		const shrink = edge === 'right' ? 'ArrowRight' : 'ArrowDown';
		if (event.key !== grow && event.key !== shrink) return;
		event.preventDefault();
		resize(size + (event.key === grow ? 1 : -1) * KEY_STEP * viewport);
	}
</script>

<div
	class="dock"
	data-edge={edge}
	data-dragging={dragging || undefined}
	style:--size="{size}px"
	bind:this={panel}
>
	<!-- A focusable separator is a widget, moved with the pointer and the arrow keys. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="handle"
		role="separator"
		tabindex="0"
		aria-label={resizeLabel}
		aria-orientation={edge === 'right' ? 'vertical' : 'horizontal'}
		aria-valuenow={Math.round((size / viewport) * 100)}
		aria-valuemin={0}
		aria-valuemax={100}
		{onpointerdown}
		{onpointermove}
		onpointerup={() => (dragging = false)}
		onlostpointercapture={() => (dragging = false)}
		{onkeydown}
	></div>
	<div class="content">{@render children()}</div>
</div>

<style>
	.dock {
		position: fixed;
		z-index: 30;
		display: flex;
		flex-direction: column;
		background: var(--bg);
	}

	.dock[data-edge='right'] {
		top: 0;
		right: 0;
		bottom: 0;
		width: var(--size);
		/* A line outside the panel, so the panel is exactly as wide as the room the page leaves. */
		box-shadow: -1px 0 0 var(--border);
	}

	.dock[data-edge='bottom'] {
		right: 0;
		bottom: 0;
		left: 0;
		height: var(--size);
		box-shadow: var(--shadow);
	}

	.content {
		display: grid;
		flex: 1;
		grid-template: minmax(0, 1fr) / minmax(0, 1fr);
		min-height: 0;
	}

	.handle {
		touch-action: none;
		user-select: none;
	}

	/* Beside the page, a strip over the panel's left border that is wider than the border. */
	[data-edge='right'] .handle {
		position: absolute;
		z-index: 1;
		top: 0;
		bottom: 0;
		left: -5px;
		width: 9px;
		cursor: col-resize;
	}

	[data-edge='right'] .handle:hover,
	[data-edge='right'][data-dragging] .handle {
		background: linear-gradient(var(--accent), var(--accent)) center / 3px 100% no-repeat;
	}

	/* Below the page on a phone, a bar with a grip that is easy to touch. */
	[data-edge='bottom'] .handle {
		position: relative;
		flex: none;
		height: 16px;
		border-top: 1px solid var(--border);
		background: var(--surface);
		cursor: row-resize;
	}

	[data-edge='bottom'] .handle::after {
		content: '';
		position: absolute;
		inset: 0;
		width: 36px;
		height: 4px;
		margin: auto;
		border-radius: 2px;
		background: var(--border-strong);
	}

	[data-edge='bottom'] .handle:hover::after,
	[data-edge='bottom'][data-dragging] .handle::after {
		background: var(--accent);
	}
</style>
