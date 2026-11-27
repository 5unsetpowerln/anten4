import { error } from '@sveltejs/kit';
import { ApiError, errorMessage, listArticles } from '#lib/api.ts';
import { addWeeks, formatWeek, parseWeek, weekStart } from '#lib/week.ts';
import type { PageLoad } from './$types';

// Loading here (instead of in the component) lets SvelteKit restore the scroll position on "back".
export const load: PageLoad = async ({ fetch, url }) => {
	const value = url.searchParams.get('week');
	const thisWeek = weekStart(new Date());
	const start = value === null ? thisWeek : parseWeek(value);
	if (start === null) error(400, `"${value}" is not a date; use YYYY-MM-DD`);
	try {
		const page = await listArticles(start, addWeeks(start, 1), fetch);
		return { ...page, start, isThisWeek: formatWeek(start) === formatWeek(thisWeek) };
	} catch (e) {
		error(e instanceof ApiError ? e.status : 503, errorMessage(e));
	}
};
