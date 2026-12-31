import { error, redirect } from '@sveltejs/kit';
import type { EpisodeView, EpisodesResponse, FeedSummary, FeedsResponse } from '$lib/types';
import { ApiError, apiFetch } from './api';

export async function loadFeedWorkspace(url: URL, cookie: string | null, feedId?: number) {
  try {
    const { feeds } = await apiFetch<FeedsResponse>('/api/feeds', { cookie });
    const rawFeed = feedId ?? (url.searchParams.get('feed') ? Number(url.searchParams.get('feed')) : null);
    const selectedId = rawFeed !== null && Number.isInteger(rawFeed) ? rawFeed : null;
    const selectedFeed: FeedSummary | null =
      selectedId !== null ? (feeds.find((feed) => feed.id === selectedId) ?? null) : null;

    let episodes: EpisodeView[] = [];
    if (selectedId !== null) {
      if (!selectedFeed) {
        throw error(404, 'Feed not found');
      }
      const result = await apiFetch<EpisodesResponse>(`/api/feeds/${selectedId}/episodes`, {
        cookie
      });
      episodes = result.episodes;
    }

    return { feeds, selectedFeed, episodes, now: Date.now() };
  } catch (cause) {
    if (cause instanceof ApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
}
