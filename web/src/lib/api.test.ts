import { describe, expect, it } from 'vitest';
import { parseStreamEvent } from './api.ts';

describe('parseStreamEvent', () => {
	it('parses each event type', () => {
		expect(parseStreamEvent('text', '{"text":"Hello"}')).toEqual({ type: 'text', text: 'Hello' });
		expect(parseStreamEvent('tool', '{"name":"WebSearch","input":"rust 1.97 release"}')).toEqual({
			type: 'tool',
			name: 'WebSearch',
			input: 'rust 1.97 release'
		});
		expect(parseStreamEvent('stage', '{"stage":"polishing"}')).toEqual({ type: 'stage', stage: 'polishing' });
		expect(parseStreamEvent('done', '{}')).toEqual({ type: 'done' });
		expect(parseStreamEvent('error', '{"message":"boom"}')).toEqual({
			type: 'error',
			message: 'boom'
		});
	});

	it('keeps whitespace and newlines in text', () => {
		expect(parseStreamEvent('text', '{"text":"  a\\n\\nb "}')).toEqual({ type: 'text', text: '  a\n\nb ' });
	});

	it('turns malformed payloads into an error event', () => {
		for (const [type, data] of [
			['text', 'not json'],
			['text', '{"text":1}'],
			['text', 'null'],
			['tool', '{"name":"WebSearch"}'],
			['stage', '{}'],
			['error', '{}']
		] as const) {
			expect(parseStreamEvent(type, data)).toEqual({
				type: 'error',
				message: `Malformed "${type}" event from the server`
			});
		}
	});
});
