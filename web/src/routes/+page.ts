import { error } from '@sveltejs/kit';
import { ApiError, errorMessage, listArticles } from '#lib/api.ts';
import type { PageLoad } from './$types';

// Loading here (instead of in the component) lets SvelteKit restore the scroll position on "back".
export const load: PageLoad = async ({ fetch }) => {
	try {
		return await listArticles(null, fetch);
	} catch (e) {
		error(e instanceof ApiError ? e.status : 503, errorMessage(e));
	}
};
