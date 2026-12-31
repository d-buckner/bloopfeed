import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ApiRequestError,
  addFeed,
  cancelJob,
  createPrivateLink,
  listEndpointModels,
  saveConfig,
  searchPodcasts
} from './apiClient';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' }
  });
}

describe('apiClient', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('posts a new feed and returns the created feed', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse({ id: 7, title: 'Show' }, 201)
    );
    vi.stubGlobal('fetch', fetchMock);
    const feed = await addFeed('https://example.com/feed.xml');
    expect(feed).toMatchObject({ id: 7, title: 'Show' });
    const [url, init] = fetchMock.mock.calls[0]!;
    expect(url).toBe('/api/feeds');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ rss_url: 'https://example.com/feed.xml' }));
  });

  it('sends the backfill choice when one is selected', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse({ id: 8, title: 'Show' }, 201)
    );
    vi.stubGlobal('fetch', fetchMock);
    await addFeed('https://example.com/feed.xml', 10);
    expect(JSON.parse(String(fetchMock.mock.calls[0]![1]?.body))).toEqual({
      rss_url: 'https://example.com/feed.xml',
      backfill: 10
    });
    await addFeed('https://example.com/feed.xml', 'all');
    expect(JSON.parse(String(fetchMock.mock.calls[1]![1]?.body))).toEqual({
      rss_url: 'https://example.com/feed.xml',
      backfill: 'all'
    });
    await addFeed('https://example.com/feed.xml', 0);
    expect(JSON.parse(String(fetchMock.mock.calls[2]![1]?.body))).toEqual({
      rss_url: 'https://example.com/feed.xml'
    });
  });

  it('surfaces the server error message', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => jsonResponse({ error: 'feed exists' }, 409)));
    await expect(addFeed('https://example.com/feed.xml')).rejects.toThrow('feed exists');
    await expect(addFeed('https://example.com/feed.xml')).rejects.toBeInstanceOf(ApiRequestError);
  });

  it('uses the fallback message when the error body is not JSON', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('', { status: 500 })));
    await expect(saveConfig({})).rejects.toThrow('Could not save settings.');
  });

  it('reports network failures', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('fetch failed');
      })
    );
    await expect(cancelJob('job-1')).rejects.toThrow('Could not reach the server.');
  });

  it('handles 204 responses and returns the feed url for private links', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(null, { status: 204 })));
    await expect(cancelJob('job-1')).resolves.toBeUndefined();

    vi.stubGlobal(
      'fetch',
      vi.fn(async () =>
        jsonResponse({ feed_url: 'https://podcasts.example.com/feeds/x/rss.xml?token=t' }, 201)
      )
    );
    await expect(createPrivateLink(7)).resolves.toBe(
      'https://podcasts.example.com/feeds/x/rss.xml?token=t'
    );
  });
});

describe('searchPodcasts', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('sends the search term and returns catalog results', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse({
        query: 'hard fork',
        results: [
          {
            id: '1',
            title: 'Hard Fork',
            author: 'The New York Times',
            category: 'Technology',
            episode_count: 48,
            image_url: 'https://img/art.jpg',
            feed_url: 'https://feeds.simplecast.com/6HKOhNgS'
          }
        ]
      })
    );
    vi.stubGlobal('fetch', fetchMock);
    const results = await searchPodcasts(' hard fork ');
    expect(results[0]?.title).toBe('Hard Fork');
    const [url, init] = fetchMock.mock.calls[0]!;
    expect(url).toBe('/api/podcasts/search?q=hard+fork');
    expect(init?.method).toBe('GET');
  });

  it('omits q for the trending list', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse({ query: '', results: [] })
    );
    vi.stubGlobal('fetch', fetchMock);
    await expect(searchPodcasts('  ')).resolves.toEqual([]);
    expect(fetchMock.mock.calls[0]![0]).toBe('/api/podcasts/search');
  });
});

describe('listEndpointModels', () => {
  it('posts the endpoint details and returns the model ids', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse({ models: ['qwen', 'whisper'] })
    );
    vi.stubGlobal('fetch', fetchMock);
    await expect(
      listEndpointModels({ target: 'llm', endpoint_id: 'local', base_url: 'http://local/v1' })
    ).resolves.toEqual(['qwen', 'whisper']);
    const [url, init] = fetchMock.mock.calls[0]!;
    expect(url).toBe('/api/endpoints/models');
    expect(init?.method).toBe('POST');
    expect(JSON.parse(String(init?.body))).toEqual({
      target: 'llm',
      endpoint_id: 'local',
      base_url: 'http://local/v1'
    });
    vi.unstubAllGlobals();
  });
});
