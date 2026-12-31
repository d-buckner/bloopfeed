import type { PageLoad } from './$types';
import { loadFeedWorkspace } from '$lib/loadApi';

export const load: PageLoad = ({ url, fetch }) => loadFeedWorkspace(fetch, url);
