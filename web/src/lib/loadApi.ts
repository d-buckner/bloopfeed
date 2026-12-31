import { error, redirect } from '@sveltejs/kit';
import type { EpisodeView, EpisodesResponse, FeedSummary, FeedsResponse } from './types';

export class LoadApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'LoadApiError';
    this.status = status;
  }
}

export async function getJson<T>(fetchFn: typeof fetch, path: string): Promise<T> {
  let response: Response;
  try {
    response = await fetchFn(path);
  } catch {
    throw new LoadApiError(0, 'Could not reach the server.');
  }
  if (response.status === 204 || response.status === 205) {
    return undefined as T;
  }
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    const message =
      data && typeof data === 'object' && 'error' in data && typeof data.error === 'string'
        ? data.error
        : `API request failed with status ${response.status}`;
    throw new LoadApiError(response.status, message);
  }
  return data as T;
}

export async function loadFeedWorkspace(
  fetchFn: typeof fetch,
  url: URL,
  feedId?: number
): Promise<{
  feeds: FeedSummary[];
  selectedFeed: FeedSummary | null;
  episodes: EpisodeView[];
  now: number;
}> {
  try {
    const { feeds } = await getJson<FeedsResponse>(fetchFn, '/api/feeds');
    const rawFeed =
      feedId ?? (url.searchParams.get('feed') ? Number(url.searchParams.get('feed')) : null);
    const selectedId = rawFeed !== null && Number.isInteger(rawFeed) ? rawFeed : null;
    const selectedFeed: FeedSummary | null =
      selectedId !== null ? (feeds.find((feed) => feed.id === selectedId) ?? null) : null;

    let episodes: EpisodeView[] = [];
    if (selectedId !== null) {
      if (!selectedFeed) {
        throw error(404, 'Feed not found');
      }
      const result = await getJson<EpisodesResponse>(
        fetchFn,
        `/api/feeds/${selectedId}/episodes`
      );
      episodes = result.episodes;
    }

    return { feeds, selectedFeed, episodes, now: Date.now() };
  } catch (cause) {
    if (cause instanceof LoadApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
}
