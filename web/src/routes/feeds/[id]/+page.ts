import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import { loadFeedWorkspace } from '$lib/loadApi';

export const load: PageLoad = ({ params, url, fetch }) => {
  const feedId = Number(params.id);
  if (!Number.isInteger(feedId)) {
    throw error(404, 'Feed not found');
  }
  return loadFeedWorkspace(fetch, url, feedId);
};
