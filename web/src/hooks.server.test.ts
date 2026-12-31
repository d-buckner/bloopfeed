import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Handle } from '@sveltejs/kit';
import { handle, shouldProxy } from './hooks.server';

type HandleInput = Parameters<Handle>[0];

function makeEvent(request: Request): HandleInput {
  const url = new URL(request.url);
  return {
    event: {
      url,
      request,
      locals: {},
      params: {},
      route: { id: null },
      fetch
    } as unknown as HandleInput['event'],
    resolve: async () => new Response('fallback')
  };
}

describe('shouldProxy', () => {
  it('proxies API, audio, and RSS feed routes', () => {
    expect(shouldProxy('/api/feeds')).toBe(true);
    expect(shouldProxy('/audio/episode-uuid.mp3')).toBe(true);
    expect(shouldProxy('/feeds/feed-uuid/rss.xml')).toBe(true);
  });

  it('leaves SSR pages and assets to SvelteKit', () => {
    expect(shouldProxy('/')).toBe(false);
    expect(shouldProxy('/feeds/12')).toBe(false);
    expect(shouldProxy('/feeds/12/')).toBe(false);
    expect(shouldProxy('/jobs')).toBe(false);
    expect(shouldProxy('/settings')).toBe(false);
    expect(shouldProxy('/login')).toBe(false);
  });
});

describe('handle proxy', () => {
  beforeEach(() => {
    process.env.BLOOPFEED_API_URL = 'http://127.0.0.1:8080';
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    delete process.env.BLOOPFEED_API_URL;
  });

  it('forwards method, query, cookie, and body to the Rust API', async () => {
    const upstreamFetch = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
      const body = init?.body ? await new Response(init.body).text() : '';
      return new Response(JSON.stringify({ received: body }), {
        status: 201,
        headers: { 'content-type': 'application/json' }
      });
    });
    vi.stubGlobal('fetch', upstreamFetch);

    const request = new Request('http://localhost/api/feeds?refresh=1', {
      method: 'POST',
      headers: {
        cookie: 'bloopfeed_session=secret-token',
        'content-type': 'application/json',
        host: 'localhost'
      },
      body: JSON.stringify({ rss_url: 'https://example.com/feed.xml' })
    });

    const response = await handle(makeEvent(request));

    expect(response.status).toBe(201);
    expect(upstreamFetch).toHaveBeenCalledTimes(1);
    const [target, init] = upstreamFetch.mock.calls[0]!;
    expect(String(target)).toBe('http://127.0.0.1:8080/api/feeds?refresh=1');
    expect(init?.method).toBe('POST');
    const headers = new Headers(init?.headers);
    expect(headers.get('cookie')).toBe('bloopfeed_session=secret-token');
    expect(headers.get('content-type')).toBe('application/json');
    expect(headers.get('host')).toBeNull();
    expect(await response.json()).toEqual({
      received: JSON.stringify({ rss_url: 'https://example.com/feed.xml' })
    });
  });

  it('streams the response body and preserves streaming headers and cookies', async () => {
    const chunks = ['partial-', 'audio'];
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        for (const chunk of chunks) {
          controller.enqueue(new TextEncoder().encode(chunk));
        }
        controller.close();
      }
    });

    const upstreamHeaders = new Headers({
      'content-type': 'audio/mpeg',
      'content-length': '12',
      'content-range': 'bytes 0-11/100',
      'accept-ranges': 'bytes',
      etag: '"etag-1"',
      'last-modified': 'Wed, 01 Jan 2025 00:00:00 GMT',
      'cache-control': 'private, max-age=60'
    });
    upstreamHeaders.append('set-cookie', 'bloopfeed_session=abc; Path=/; HttpOnly');
    upstreamHeaders.append('set-cookie', 'other=1; Path=/');

    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(stream, { status: 206, headers: upstreamHeaders }))
    );

    const request = new Request('http://localhost/audio/episode-uuid.mp3', {
      headers: { cookie: 'bloopfeed_session=abc', range: 'bytes=0-11' }
    });
    const response = await handle(makeEvent(request));

    expect(response.status).toBe(206);
    expect(response.headers.get('content-type')).toBe('audio/mpeg');
    expect(response.headers.get('content-length')).toBe('12');
    expect(response.headers.get('content-range')).toBe('bytes 0-11/100');
    expect(response.headers.get('accept-ranges')).toBe('bytes');
    expect(response.headers.get('etag')).toBe('"etag-1"');
    expect(response.headers.get('last-modified')).toBe('Wed, 01 Jan 2025 00:00:00 GMT');
    expect(response.headers.get('cache-control')).toBe('private, max-age=60');
    expect(response.headers.getSetCookie()).toEqual([
      'bloopfeed_session=abc; Path=/; HttpOnly',
      'other=1; Path=/'
    ]);
    expect(response.body).not.toBeNull();
    expect(await response.text()).toBe('partial-audio');
  });

  it('preserves redirects and cookies for OIDC routes', async () => {
    const upstreamHeaders = new Headers({
      location: 'https://id.example.com/authorize?client_id=bloopfeed',
      'cache-control': 'no-store'
    });
    upstreamHeaders.append(
      'set-cookie',
      'bloopfeed_session=abc; HttpOnly; Path=/; SameSite=Lax; Max-Age=2592000'
    );
    const upstreamFetch = vi.fn(
      async () => new Response(null, { status: 302, headers: upstreamHeaders })
    );
    vi.stubGlobal('fetch', upstreamFetch);

    const request = new Request('http://localhost/api/auth/oidc/login');
    const response = await handle(makeEvent(request));

    expect(response.status).toBe(302);
    expect(response.headers.get('location')).toBe(
      'https://id.example.com/authorize?client_id=bloopfeed'
    );
    expect(response.headers.get('cache-control')).toBe('no-store');
    expect(response.headers.getSetCookie()).toEqual([
      'bloopfeed_session=abc; HttpOnly; Path=/; SameSite=Lax; Max-Age=2592000'
    ]);
  });

  it('does not proxy the feed detail page', async () => {
    const upstreamFetch = vi.fn();
    vi.stubGlobal('fetch', upstreamFetch);

    const request = new Request('http://localhost/feeds/12');
    const response = await handle(makeEvent(request));

    expect(upstreamFetch).not.toHaveBeenCalled();
    expect(await response.text()).toBe('fallback');
  });
});
