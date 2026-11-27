import { describe, expect, it } from 'vitest';
import { addWeeks, formatWeek, parseWeek, weekLabel, weekStart } from './week.ts';

// Local dates: the expectations hold in every time zone.
const local = (year: number, month: number, day: number, hour = 0, minute = 0) =>
	new Date(year, month - 1, day, hour, minute);

describe('weekStart', () => {
	it('goes back to Monday 0:00 of the same week', () => {
		expect(weekStart(local(2026, 11, 25, 15, 30))).toEqual(local(2026, 11, 23));
		expect(weekStart(local(2026, 11, 29, 23, 59)), 'Sunday night ends the week').toEqual(local(2026, 11, 23));
		expect(weekStart(local(2026, 11, 30)), 'Monday 0:00 starts the next week').toEqual(local(2026, 11, 30));
	});

	it('crosses month and year boundaries', () => {
		expect(weekStart(local(2027, 1, 1))).toEqual(local(2026, 12, 28));
		expect(weekStart(local(2026, 3, 1))).toEqual(local(2026, 2, 23));
	});
});

describe('addWeeks', () => {
	it('moves by whole weeks', () => {
		expect(addWeeks(local(2026, 12, 28), 1)).toEqual(local(2027, 1, 4));
		expect(addWeeks(local(2026, 11, 23), -1)).toEqual(local(2026, 11, 16));
	});
});

describe('the week URL value', () => {
	it('round-trips through formatWeek and parseWeek', () => {
		expect(formatWeek(local(2026, 3, 2))).toBe('2026-03-02');
		expect(parseWeek('2026-03-02')).toEqual(local(2026, 3, 2));
	});

	it('reads any day as the week containing it', () => {
		expect(parseWeek('2026-11-26')).toEqual(local(2026, 11, 23));
	});

	it('rejects values that are not dates', () => {
		for (const value of ['', 'not-a-date', '2026-1-5', '2026-02-31', '2026-13-01', '2026-11-23x']) {
			expect(parseWeek(value), value).toBeNull();
		}
	});
});

describe('weekLabel', () => {
	it('names the first and last day of the week', () => {
		expect(weekLabel(local(2026, 11, 23))).toBe('Nov 23 - Nov 29, 2026');
		expect(weekLabel(local(2026, 12, 28))).toBe('Dec 28, 2026 - Jan 3, 2027');
	});
});
