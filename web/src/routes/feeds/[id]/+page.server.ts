import { error } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { cookieHeader } from '$lib/server/api';
import { loadFeedWorkspace } from '$lib/server/feedWorkspace';

export const load: PageServerLoad = async ({ params, url, request }) => {
  const feedId = Number(params.id);
  if (!Number.isInteger(feedId)) {
    throw error(404, 'Feed not found');
  }
  return loadFeedWorkspace(url, cookieHeader(request), feedId);
};
