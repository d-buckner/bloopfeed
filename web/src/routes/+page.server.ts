import type { PageServerLoad } from './$types';
import { cookieHeader } from '$lib/server/api';
import { loadFeedWorkspace } from '$lib/server/feedWorkspace';

export const load: PageServerLoad = async ({ url, request }) => {
  return loadFeedWorkspace(url, cookieHeader(request));
};
