// The article list has one page per week. Weeks run from Monday 0:00 to the next
// Monday 0:00 in the browser's local time; all arithmetic goes through local
// dates so days that are not 24 hours long (daylight saving) stay correct.

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** Monday 0:00 (local time) of the week that contains `date`. */
export function weekStart(date: Date): Date {
	const daysSinceMonday = (date.getDay() + 6) % 7;
	return new Date(date.getFullYear(), date.getMonth(), date.getDate() - daysSinceMonday);
}

export function addDays(date: Date, days: number): Date {
	return new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);
}

export function addWeeks(start: Date, weeks: number): Date {
	return addDays(start, 7 * weeks);
}

/** The local date as in URLs and date inputs, e.g. "2026-11-23". */
export function formatDate(date: Date): string {
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** Reads a YYYY-MM-DD value as 0:00 of that local date, or null if it is not one. */
export function parseDate(value: string): Date | null {
	const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
	if (!match) return null;
	const [year, month, day] = match.slice(1).map(Number);
	const date = new Date(year, month - 1, day);
	// Date rolls invalid days over (2026-02-31 becomes March 3), so check that nothing changed.
	if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day) return null;
	return date;
}

/** Reads a `week` URL value as the week containing that date, or null if it is not a YYYY-MM-DD date. */
export function parseWeek(value: string): Date | null {
	const date = parseDate(value);
	return date && weekStart(date);
}

/** "Nov 23 - Nov 29, 2026", or "Dec 28, 2026 - Jan 3, 2027" across years; both days are included. */
export function rangeLabel(first: Date, last: Date): string {
	const day = (date: Date) => `${MONTHS[date.getMonth()]} ${date.getDate()}`;
	if (formatDate(first) === formatDate(last)) return `${day(first)}, ${first.getFullYear()}`;
	return first.getFullYear() === last.getFullYear()
		? `${day(first)} - ${day(last)}, ${last.getFullYear()}`
		: `${day(first)}, ${first.getFullYear()} - ${day(last)}, ${last.getFullYear()}`;
}

export function weekLabel(start: Date): string {
	return rangeLabel(start, addDays(start, 6));
}
