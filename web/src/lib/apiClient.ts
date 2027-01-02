import type {
  CatalogEpisode,
  CatalogEpisodesResponse,
  ConfigResponse,
  FeedSummary,
  PodcastSearchResponse,
  PodcastSearchResult
} from './types';

export class ApiRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ApiRequestError';
  }
}

async function request<T>(
  path: string,
  init: RequestInit,
  fallbackError: string
): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, init);
  } catch {
    throw new ApiRequestError('Could not reach the server.');
  }
  if (response.status === 204 || response.status === 205) {
    return undefined as T;
  }
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    const message =
      data && typeof data === 'object' && 'error' in data && typeof data.error === 'string'
        ? data.error
        : fallbackError;
    throw new ApiRequestError(message);
  }
  return data as T;
}

function jsonInit(method: string, body?: unknown): RequestInit {
  return {
    method,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body)
  };
}

export function addFeed(rssUrl: string, backfill?: number | 'all'): Promise<FeedSummary> {
  const body: Record<string, unknown> = { rss_url: rssUrl };
  if (backfill !== undefined && backfill !== 0) body.backfill = backfill;
  return request<FeedSummary>('/api/feeds', jsonInit('POST', body), 'Could not add the feed.');
}

export function refreshFeed(feedId: number): Promise<void> {
  return request<void>(
    `/api/feeds/${feedId}/refresh`,
    { method: 'POST' },
    'Could not refresh the feed.'
  );
}

export function deleteFeed(feedId: number): Promise<void> {
  return request<void>(`/api/feeds/${feedId}`, { method: 'DELETE' }, 'Could not delete the feed.');
}

export async function createPrivateLink(feedId: number): Promise<string> {
  const data = await request<{ feed_url: string }>(
    `/api/feeds/${feedId}/tokens`,
    jsonInit('POST', {}),
    'Could not create a private feed link.'
  );
  return data.feed_url;
}

export function processEpisode(episodeId: number): Promise<void> {
  return request<void>(
    `/api/episodes/${episodeId}/process`,
    { method: 'POST' },
    'Could not start processing.'
  );
}

export function cancelJob(jobId: string): Promise<void> {
  return request<void>(
    `/api/jobs/${jobId}/cancel`,
    { method: 'POST' },
    'Could not cancel the job.'
  );
}

export function saveConfig(patch: Record<string, unknown>): Promise<ConfigResponse> {
  return request<ConfigResponse>('/api/config', jsonInit('PUT', patch), 'Could not save settings.');
}

export async function searchPodcasts(query: string): Promise<PodcastSearchResult[]> {
  const term = query.trim();
  const params = term ? `?${new URLSearchParams({ q: term })}` : '';
  const data = await request<PodcastSearchResponse>(
    `/api/podcasts/search${params}`,
    { method: 'GET' },
    'Could not search podcasts.'
  );
  return data.results ?? [];
}

export async function catalogEpisodes(id: string): Promise<CatalogEpisode[]> {
  const data = await request<CatalogEpisodesResponse>(
    `/api/podcasts/${encodeURIComponent(id)}/episodes`,
    { method: 'GET' },
    'Could not load episodes.'
  );
  return data.episodes ?? [];
}

export interface EndpointModelsRequest {
  target?: 'llm' | 'transcribe';
  endpoint_id?: string;
  base_url?: string;
  api_key?: string;
}

export async function listEndpointModels(payload: EndpointModelsRequest): Promise<string[]> {
  const data = await request<{ models: string[] }>(
    '/api/endpoints/models',
    jsonInit('POST', payload),
    'Could not load models from the endpoint.'
  );
  return data.models ?? [];
}
