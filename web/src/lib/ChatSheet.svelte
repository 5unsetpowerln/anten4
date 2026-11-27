<script lang="ts">
	import { Button, Dialog, Tooltip } from 'bits-ui';
	import { onDestroy, tick } from 'svelte';
	import Markdown from './Markdown.svelte';
	import {
		ApiError,
		errorMessage,
		getChat,
		openStream,
		sendChat,
		type ArticleDetail,
		type ChatMessage
	} from './api.ts';
	import { resumeCommand } from './format.ts';

	let {
		articleId,
		workspace,
		onTurnEnd
	}: {
		articleId: number;
		workspace: ArticleDetail['workspace'];
		/** Called after a turn ends, e.g. to pick up a new session id. */
		onTurnEnd: () => void;
	} = $props();

	/** The running turn as it streams in: text interleaved with the tools Claude used. */
	type Segment = { kind: 'text'; text: string } | { kind: 'tool'; name: string; input: string };

	let open = $state(false);
	let messages = $state<ChatMessage[]>([]);
	let live = $state<Segment[]>([]);
	let running = $state(false);
	let notice = $state<string | null>(null);
	let draft = $state('');
	let log = $state<HTMLElement | null>(null);
	let stopStream: (() => void) | null = null;

	const command = $derived(resumeCommand(workspace));

	function stop() {
		stopStream?.();
		stopStream = null;
	}

	onDestroy(stop);

	/** Re-reads the saved history; returns whether a turn is running. */
	async function refresh(): Promise<boolean> {
		try {
			const history = await getChat(articleId);
			messages = history.messages;
			return history.running;
		} catch (e) {
			notice = errorMessage(e);
			return false;
		}
	}

	async function onOpenChange(next: boolean) {
		stop();
		if (!next) return;
		notice = null;
		live = [];
		running = await refresh();
		if (running && open) follow();
	}

	function follow() {
		stop();
		running = true;
		stopStream = openStream(
			articleId,
			'chat',
			() => (live = []),
			async (event) => {
				if (event.type === 'text') {
					const last = live.at(-1);
					if (last?.kind === 'text') last.text += event.text;
					else live.push({ kind: 'text', text: event.text });
				} else if (event.type === 'tool') {
					live.push({ kind: 'tool', name: event.name, input: event.input });
				} else if (event.type === 'done' || event.type === 'error') {
					stopStream = null;
					// A failed turn is saved as an `error` message, so the refreshed history shows it.
					await refresh();
					live = [];
					running = false;
					onTurnEnd();
				}
			}
		);
	}

	async function send() {
		const message = draft.trim();
		if (!message || running) return;
		notice = null;
		running = true;
		try {
			await sendChat(articleId, message);
		} catch (e) {
			notice = errorMessage(e);
			// 409: a turn started elsewhere is still running, so show that one.
			if (e instanceof ApiError && e.status === 409 && open) follow();
			else running = false;
			return;
		}
		draft = '';
		await refresh();
		if (open) follow();
	}

	function onkeydown(event: KeyboardEvent) {
		// Enter also confirms IME conversion, so only Ctrl/Cmd+Enter sends.
		if (event.isComposing) return;
		if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
			event.preventDefault();
			send();
		}
	}

	const lastText = $derived.by(() => {
		const last = live.at(-1);
		return last?.kind === 'text' ? last.text : '';
	});

	// Keep the log scrolled to the bottom while new output arrives, unless the user scrolled up.
	$effect.pre(() => {
		void [messages.length, live.length, lastText, notice, running];
		if (!log) return;
		const atBottom = log.scrollHeight - log.scrollTop - log.clientHeight < 64;
		if (atBottom) tick().then(() => log?.scrollTo({ top: log.scrollHeight }));
	});

	let copyState = $state<'idle' | 'copied' | 'failed'>('idle');
	let tooltipOpen = $state(false);
	let copyTimer: ReturnType<typeof setTimeout> | undefined;

	let commandElement = $state<HTMLElement | null>(null);

	function copy() {
		// navigator.clipboard needs a secure context, but the app is served over plain HTTP
		// on the LAN, so copy the selected command instead. The selection also shows what was copied.
		const selection = window.getSelection();
		if (commandElement && selection) {
			const range = document.createRange();
			range.selectNodeContents(commandElement);
			selection.removeAllRanges();
			selection.addRange(range);
		}
		copyState = document.execCommand('copy') ? 'copied' : 'failed';
		tooltipOpen = true;
		clearTimeout(copyTimer);
		copyTimer = setTimeout(() => {
			tooltipOpen = false;
			copyState = 'idle';
		}, 1500);
	}

	onDestroy(() => clearTimeout(copyTimer));

	const tooltipText = $derived(
		{
			idle: 'Copy command',
			copied: 'Copied',
			failed: 'Could not copy. Select the command and copy it.'
		}[copyState]
	);
</script>

<Dialog.Root bind:open {onOpenChange}>
	<Dialog.Trigger class="btn">Chat</Dialog.Trigger>
	<Dialog.Portal>
		<Dialog.Overlay class="overlay" />
		<Dialog.Content class="chat-sheet">
			<div class="head">
				<Dialog.Title class="chat-title">Chat</Dialog.Title>
				<Dialog.Close class="btn ghost">Close</Dialog.Close>
			</div>

			<div class="workspace">
				<div class="workspace-label muted">Continue this session in a terminal on the server</div>
				<div class="workspace-row">
					<code bind:this={commandElement}>{command}</code>
					<Tooltip.Provider>
						<Tooltip.Root bind:open={tooltipOpen} delayDuration={300} disableCloseOnTriggerClick>
							<Tooltip.Trigger class="btn" onclick={copy}>Copy</Tooltip.Trigger>
							<Tooltip.Portal>
								<Tooltip.Content class="chat-tooltip" side="bottom" sideOffset={6}>
									{tooltipText}
								</Tooltip.Content>
							</Tooltip.Portal>
						</Tooltip.Root>
					</Tooltip.Provider>
				</div>
			</div>

			<div class="log" bind:this={log}>
				{#if messages.length === 0 && !running}
					<p class="muted">Ask Claude anything about this article.</p>
				{/if}
				{#each messages as message (message.id)}
					{#if message.role === 'user'}
						<div class="message user">{message.content}</div>
					{:else}
						<div class="message {message.role}"><Markdown source={message.content} /></div>
					{/if}
				{/each}
				{#each live as segment}
					{#if segment.kind === 'tool'}
						<div class="tool" title="{segment.name}: {segment.input}">
							{segment.name}: {segment.input}
						</div>
					{:else}
						<div class="message assistant"><Markdown source={segment.text} /></div>
					{/if}
				{/each}
				{#if running}
					<p class="status muted"><span class="spinner"></span> Claude is working...</p>
				{/if}
				{#if notice}
					<p class="error" role="alert">{notice}</p>
				{/if}
			</div>

			<form
				class="compose"
				onsubmit={(event) => {
					event.preventDefault();
					send();
				}}
			>
				<textarea
					class="field"
					rows="3"
					placeholder="Ask about this article"
					aria-label="Message"
					bind:value={draft}
					{onkeydown}
				></textarea>
				<div class="compose-row">
					<span class="hint muted">Ctrl+Enter or Cmd+Enter to send</span>
					<Button.Root type="submit" class="btn primary" disabled={running || !draft.trim()}>
						Send
					</Button.Root>
				</div>
			</form>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: var(--space-2) var(--space-2) var(--space-2) var(--gutter);
		border-bottom: 1px solid var(--border);
	}

	.workspace {
		padding: var(--space-3) var(--gutter);
		border-bottom: 1px solid var(--border);
		background: var(--surface);
	}

	.workspace-label {
		margin-bottom: var(--space-2);
		font-size: var(--text-xs);
	}

	.workspace-row {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}

	.workspace code {
		flex: 1;
		min-width: 0;
		padding: var(--space-2);
		border-radius: var(--radius-1);
		background: var(--code-bg);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		overflow-wrap: anywhere;
		user-select: all;
	}

	.log {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		padding: var(--space-4) var(--gutter);
		font-size: 0.9375rem;
	}

	.log > p {
		margin: 0;
	}

	.message.user {
		align-self: flex-end;
		max-width: 85%;
		padding: var(--space-2) var(--space-3);
		border-radius: var(--radius-2);
		background: var(--surface-2);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.message.error {
		padding-left: var(--space-3);
		border-left: 3px solid var(--danger);
		color: var(--danger);
	}

	.tool {
		overflow: hidden;
		color: var(--muted);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.status {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
	}

	.compose {
		display: grid;
		gap: var(--space-2);
		padding: var(--space-3) var(--gutter) max(var(--space-3), env(safe-area-inset-bottom));
		border-top: 1px solid var(--border);
		background: var(--surface);
	}

	textarea {
		max-height: 40dvh;
		resize: none;
		field-sizing: content;
		min-height: 3lh;
	}

	.compose-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
	}

	.hint {
		font-size: var(--text-xs);
	}

	/* Bits UI renders these elements (in a portal), so they are styled globally. */
	:global {
		.chat-sheet {
			position: fixed;
			z-index: 50;
			inset: auto 0 0 0;
			display: flex;
			flex-direction: column;
			height: 88dvh;
			border-radius: var(--radius-3) var(--radius-3) 0 0;
			background: var(--bg);
			box-shadow: var(--shadow);
			overflow: hidden;
			transition: transform 250ms cubic-bezier(0.32, 0.72, 0, 1);
		}

		.chat-sheet[data-starting-style],
		.chat-sheet[data-ending-style] {
			transform: translateY(100%);
		}

		@media (min-width: 720px) {
			.chat-sheet {
				inset: 0 0 0 auto;
				width: min(34rem, 100vw);
				height: 100dvh;
				border-radius: 0;
				border-left: 1px solid var(--border);
			}

			.chat-sheet[data-starting-style],
			.chat-sheet[data-ending-style] {
				transform: translateX(100%);
			}
		}

		.chat-title {
			font-size: 1.0625rem;
			font-weight: 650;
		}

		.chat-tooltip {
			z-index: 60;
			max-width: min(20rem, calc(100vw - 2 * var(--gutter)));
			padding: var(--space-1) var(--space-2);
			border-radius: var(--radius-1);
			background: var(--text);
			color: var(--bg);
			font-size: var(--text-xs);
		}
	}
</style>
