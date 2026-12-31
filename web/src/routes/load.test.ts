import { describe, expect, it, vi } from 'vitest';
import { isRedirect } from '@sveltejs/kit';
import type { EpisodeView, FeedSummary } from '$lib/types';
import { load as homeLoad } from './+page';
import { load as feedLoad } from './feeds/[id]/+page';

const feed: FeedSummary = {
  id: 1,
  uuid: 'feed-uuid',
  title: 'Example Podcast',
  description: null,
  author: 'Example Author',
  image_url: null,
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'http://localhost:3000/feeds/feed-uuid/rss.xml',
  episode_count: 2,
  ready_count: 1,
  last_changed_at: '2026-04-10T10:00:00Z'
};

const episode: EpisodeView = {
  id: 10,
  uuid: 'episode-uuid',
  title: 'Episode One',
  description: null,
  release_date: '2026-04-01T00:00:00Z',
  duration_secs: 1800,
  image_url: null,
  whitelisted: true,
  status: 'ready',
  processing_failed: false,
  ad_count: 1,
  ad_seconds: 45
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' }
  });
}

type FetchFn = typeof fetch;

function loadEvent(url: string, fetchFn: FetchFn) {
  return {
    url: new URL(url),
    fetch: fetchFn,
    params: {},
    route: { id: null },
    locals: {},
    depends: () => {},
    parent: async () => ({}),
    untrack: <T>(fn: () => T) => fn()
  } as unknown as Parameters<typeof homeLoad>[0];
}

describe('client loads', () => {
  it('loads feeds and the selected feed episodes from the same-origin API', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL, _init?: RequestInit) => {
      const url = String(input);
      if (url === '/api/feeds') {
        return jsonResponse({ feeds: [feed] });
      }
      if (url === '/api/feeds/1/episodes') {
        return jsonResponse({ episodes: [episode] });
      }
      return jsonResponse({ error: 'not found' }, 404);
    });
    const result = (await homeLoad(loadEvent('http://localhost/?feed=1', fetchMock))) as {
      feeds: FeedSummary[];
      selectedFeed: FeedSummary | null;
      episodes: EpisodeView[];
      now: number;
    };

    expect(result.feeds).toEqual([feed]);
    expect(result.selectedFeed).toEqual(feed);
    expect(result.episodes).toEqual([episode]);
    expect(typeof result.now).toBe('number');
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(fetchMock.mock.calls.map(([input]) => String(input))).toEqual([
      '/api/feeds',
      '/api/feeds/1/episodes'
    ]);
  });

  it('loads only feeds when no feed is selected', async () => {
    const fetchMock = vi.fn(async () => jsonResponse({ feeds: [feed] }));
    const result = (await homeLoad(loadEvent('http://localhost/', fetchMock))) as {
      feeds: FeedSummary[];
      selectedFeed: FeedSummary | null;
      episodes: EpisodeView[];
    };

    expect(result.feeds).toEqual([feed]);
    expect(result.selectedFeed).toBeNull();
    expect(result.episodes).toEqual([]);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it('redirects to /login on 401', async () => {
    const fetchMock = vi.fn(async () => jsonResponse({ error: 'unauthorized' }, 401));

    let thrown: unknown;
    try {
      await homeLoad(loadEvent('http://localhost/', fetchMock));
    } catch (cause) {
      thrown = cause;
    }

    expect(isRedirect(thrown)).toBe(true);
    expect(thrown).toMatchObject({ status: 303, location: '/login' });
  });

  it('loads feed detail by id', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/api/feeds') {
        return jsonResponse({ feeds: [feed] });
      }
      if (url === '/api/feeds/1/episodes') {
        return jsonResponse({ episodes: [episode] });
      }
      return jsonResponse({ error: 'not found' }, 404);
    });
    const event = {
      ...loadEvent('http://localhost/feeds/1', fetchMock),
      params: { id: '1' }
    } as unknown as Parameters<typeof feedLoad>[0];

    const result = (await feedLoad(event)) as {
      selectedFeed: FeedSummary | null;
      episodes: EpisodeView[];
    };

    expect(result.selectedFeed).toEqual(feed);
    expect(result.episodes).toEqual([episode]);
  });
});
