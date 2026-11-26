<script lang="ts">
	import { Button, Dialog } from 'bits-ui';
	import { goto } from '$app/navigation';
	import { addArticle, errorMessage } from './api.ts';

	let open = $state(false);
	let url = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	let controller: AbortController | null = null;

	function onOpenChange(next: boolean) {
		if (next) {
			url = '';
			error = null;
		} else {
			// The server keeps adding the article; the user just does not want to wait for it.
			controller?.abort();
		}
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const current = new AbortController();
		controller = current;
		busy = true;
		error = null;
		try {
			const { id } = await addArticle(url.trim(), current.signal);
			open = false;
			await goto(`/articles/${id}`);
		} catch (e) {
			if (!current.signal.aborted) error = errorMessage(e);
		} finally {
			busy = false;
			controller = null;
		}
	}
</script>

<Dialog.Root bind:open {onOpenChange}>
	<Dialog.Trigger class="btn primary">Add link</Dialog.Trigger>
	<Dialog.Portal>
		<Dialog.Overlay class="overlay" />
		<Dialog.Content class="add-link">
			<Dialog.Title class="add-link-title">Add link</Dialog.Title>
			<Dialog.Description class="add-link-description">
				The page is fetched and extracted right away, which can take about 30 seconds.
			</Dialog.Description>
			<form onsubmit={submit}>
				<input
					class="field"
					type="url"
					inputmode="url"
					autocomplete="off"
					placeholder="https://..."
					aria-label="URL"
					required
					readonly={busy}
					bind:value={url}
				/>
				{#if error}
					<p class="error" role="alert">{error}</p>
				{/if}
				<div class="actions">
					<Dialog.Close class="btn">Cancel</Dialog.Close>
					<Button.Root type="submit" class="btn primary" disabled={busy}>
						{#if busy}
							<span class="spinner"></span> Adding...
						{:else}
							Add
						{/if}
					</Button.Root>
				</div>
			</form>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	form {
		display: grid;
		gap: var(--space-3);
		margin-top: var(--space-4);
	}

	form p {
		margin: 0;
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: var(--space-2);
	}

	/* Bits UI renders these elements (in a portal), so they are styled globally. */
	:global {
		.add-link {
			position: fixed;
			z-index: 50;
			top: 18vh;
			left: 50%;
			translate: -50% 0;
			width: min(30rem, calc(100vw - 2 * var(--gutter)));
			padding: var(--space-5);
			border: 1px solid var(--border);
			border-radius: var(--radius-3);
			background: var(--surface);
			box-shadow: var(--shadow);
			transition:
				opacity 150ms ease,
				scale 150ms ease;
		}

		.add-link[data-starting-style],
		.add-link[data-ending-style] {
			opacity: 0;
			scale: 0.97;
		}

		.add-link-title {
			margin: 0 0 var(--space-2);
			font-size: 1.125rem;
			font-weight: 650;
		}

		.add-link-description {
			color: var(--muted);
			font-size: var(--text-sm);
		}
	}
</style>
