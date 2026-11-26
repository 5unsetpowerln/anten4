import { describe, expect, it } from 'vitest';
import { relativeTime, resumeCommand } from './format.ts';

describe('relativeTime', () => {
	const now = Date.parse('2026-11-26T12:00:00Z');
	const ago = (ms: number) => new Date(now - ms).toISOString();
	const minute = 60_000;
	const hour = 60 * minute;
	const day = 24 * hour;

	it.each([
		[0, 'just now'],
		[59_999, 'just now'],
		[minute, '1m ago'],
		[59 * minute, '59m ago'],
		[hour, '1h ago'],
		[23 * hour + 59 * minute, '23h ago'],
		[day, '1d ago'],
		[29 * day, '29d ago'],
		[30 * day, '1mo ago'],
		[364 * day, '12mo ago'],
		[365 * day, '1y ago'],
		[800 * day, '2y ago']
	])('%i ms ago is "%s"', (ms, expected) => {
		expect(relativeTime(ago(ms), now)).toBe(expected);
	});

	it('treats a timestamp slightly in the future as just now', () => {
		expect(relativeTime(ago(-5000), now)).toBe('just now');
	});

	it('accepts RFC 3339 with an offset', () => {
		expect(relativeTime('2026-11-26T18:00:00+09:00', now)).toBe('3h ago');
	});
});

describe('resumeCommand', () => {
	it('resumes the session when there is one', () => {
		expect(resumeCommand({ dir: '/srv/anten4/articles/42', session_id: 'abc-123' })).toBe(
			'cd /srv/anten4/articles/42 && claude --resume abc-123'
		);
	});

	it('starts claude when there is no session yet', () => {
		expect(resumeCommand({ dir: '/srv/anten4/articles/42', session_id: null })).toBe(
			'cd /srv/anten4/articles/42 && claude'
		);
	});

	it('quotes a directory that the shell would split', () => {
		expect(resumeCommand({ dir: "/data/it's here", session_id: null })).toBe(
			"cd '/data/it'\\''s here' && claude"
		);
	});
});
