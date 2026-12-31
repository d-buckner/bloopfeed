import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { isRedirect } from '@sveltejs/kit';
import type { EpisodeView, FeedSummary } from '$lib/types';
import { load as homeLoad } from './+page.server';
import { load as feedLoad } from './feeds/[id]/+page.server';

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

function loadEvent(url: string, cookie = 'bloopfeed_session=token') {
  return {
    url: new URL(url),
    request: new Request(url, { headers: { cookie } }),
    params: {},
    route: { id: null },
    locals: {},
    fetch
  } as unknown as Parameters<typeof homeLoad>[0];
}

describe('SSR loads', () => {
  beforeEach(() => {
    process.env.BLOOPFEED_API_URL = 'http://api.test:8080';
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    delete process.env.BLOOPFEED_API_URL;
  });

  it('loads feeds and the selected feed episodes with the request cookie', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL, _init?: RequestInit) => {
      const url = String(input);
      if (url === 'http://api.test:8080/api/feeds') {
        return jsonResponse({ feeds: [feed] });
      }
      if (url === 'http://api.test:8080/api/feeds/1/episodes') {
        return jsonResponse({ episodes: [episode] });
      }
      return jsonResponse({ error: 'not found' }, 404);
    });
    vi.stubGlobal('fetch', fetchMock);

    const result = (await homeLoad(loadEvent('http://localhost/?feed=1'))) as {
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
    for (const [, init] of fetchMock.mock.calls) {
      expect(new Headers(init?.headers).get('cookie')).toBe('bloopfeed_session=token');
    }
  });

  it('loads only feeds when no feed is selected', async () => {
    const fetchMock = vi.fn(async () => jsonResponse({ feeds: [feed] }));
    vi.stubGlobal('fetch', fetchMock);

    const result = (await homeLoad(loadEvent('http://localhost/'))) as {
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
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => jsonResponse({ error: 'unauthorized' }, 401))
    );

    let thrown: unknown;
    try {
      await homeLoad(loadEvent('http://localhost/'));
    } catch (cause) {
      thrown = cause;
    }

    expect(isRedirect(thrown)).toBe(true);
    expect(thrown).toMatchObject({ status: 303, location: '/login' });
  });

  it('loads feed detail by id', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === 'http://api.test:8080/api/feeds') {
        return jsonResponse({ feeds: [feed] });
      }
      if (url === 'http://api.test:8080/api/feeds/1/episodes') {
        return jsonResponse({ episodes: [episode] });
      }
      return jsonResponse({ error: 'not found' }, 404);
    });
    vi.stubGlobal('fetch', fetchMock);

    const event = {
      ...loadEvent('http://localhost/feeds/1'),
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
