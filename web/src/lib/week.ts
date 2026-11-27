// The article list has one page per week. Weeks run from Monday 0:00 to the next
// Monday 0:00 in the browser's local time; all arithmetic goes through local
// dates so days that are not 24 hours long (daylight saving) stay correct.

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** Monday 0:00 (local time) of the week that contains `date`. */
export function weekStart(date: Date): Date {
	const daysSinceMonday = (date.getDay() + 6) % 7;
	return new Date(date.getFullYear(), date.getMonth(), date.getDate() - daysSinceMonday);
}

export function addWeeks(start: Date, weeks: number): Date {
	return new Date(start.getFullYear(), start.getMonth(), start.getDate() + 7 * weeks);
}

/** The `week` URL value: the local date of the week's Monday, e.g. "2026-11-23". */
export function formatWeek(start: Date): string {
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${start.getFullYear()}-${pad(start.getMonth() + 1)}-${pad(start.getDate())}`;
}

/** Reads a `week` URL value as the week containing that date, or null if it is not a YYYY-MM-DD date. */
export function parseWeek(value: string): Date | null {
	const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
	if (!match) return null;
	const [year, month, day] = match.slice(1).map(Number);
	const date = new Date(year, month - 1, day);
	// Date rolls invalid days over (2026-02-31 becomes March 3), so check that nothing changed.
	if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day) return null;
	return weekStart(date);
}

/** "Nov 23 - Nov 29, 2026", or "Dec 28, 2026 - Jan 3, 2027" when the week crosses a year. */
export function weekLabel(start: Date): string {
	const last = new Date(start.getFullYear(), start.getMonth(), start.getDate() + 6);
	const day = (date: Date) => `${MONTHS[date.getMonth()]} ${date.getDate()}`;
	return start.getFullYear() === last.getFullYear()
		? `${day(start)} - ${day(last)}, ${last.getFullYear()}`
		: `${day(start)}, ${start.getFullYear()} - ${day(last)}, ${last.getFullYear()}`;
}
