import { redirect } from '@sveltejs/kit';
import { getJson, LoadApiError } from '$lib/loadApi';
import type { FeedsResponse, PodcastDiscoverResponse } from '$lib/types';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
  try {
    const [catalog, feeds] = await Promise.all([
      getJson<PodcastDiscoverResponse>(fetch, '/api/podcasts/discover'),
      getJson<FeedsResponse>(fetch, '/api/feeds')
    ]);
    return { shows: catalog.results ?? [], feeds: feeds.feeds ?? [] };
  } catch (cause) {
    if (cause instanceof LoadApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
};
