import type { Handle } from '@sveltejs/kit';
import { apiBaseUrl } from '$lib/server/api';

export { ApiError, apiFetch, cookieHeader } from '$lib/server/api';

const PRESERVED_RESPONSE_HEADERS = [
  'content-type',
  'content-length',
  'content-range',
  'accept-ranges',
  'etag',
  'last-modified',
  'cache-control',
  'location'
];

// /feeds/<numeric id> is the SSR feed detail page. Every other /feeds path is
// the Rust feed and RSS route space.
export function shouldProxy(pathname: string): boolean {
  if (pathname === '/api' || pathname.startsWith('/api/')) return true;
  if (pathname === '/audio' || pathname.startsWith('/audio/')) return true;
  if (pathname.startsWith('/feeds')) {
    return !/^\/feeds\/\d+\/?$/.test(pathname);
  }
  return false;
}

export const handle: Handle = async ({ event, resolve }) => {
  if (!shouldProxy(event.url.pathname)) {
    return resolve(event);
  }

  const target = new URL(`${event.url.pathname}${event.url.search}`, apiBaseUrl());
  const headers = new Headers(event.request.headers);
  for (const name of ['host', 'connection', 'content-length', 'accept-encoding', 'transfer-encoding']) {
    headers.delete(name);
  }

  const hasBody = event.request.method !== 'GET' && event.request.method !== 'HEAD';

  let upstream: Response;
  try {
    upstream = await fetch(target, {
      method: event.request.method,
      headers,
      body: hasBody ? event.request.body : undefined,
      duplex: 'half',
      redirect: 'manual'
    } as RequestInit);
  } catch {
    return new Response('Bad Gateway', { status: 502 });
  }

  const responseHeaders = new Headers();
  for (const name of PRESERVED_RESPONSE_HEADERS) {
    const value = upstream.headers.get(name);
    if (value !== null) responseHeaders.set(name, value);
  }
  for (const cookie of upstream.headers.getSetCookie()) {
    responseHeaders.append('set-cookie', cookie);
  }

  const body = upstream.status === 204 || upstream.status === 304 ? null : upstream.body;
  return new Response(body, {
    status: upstream.status,
    statusText: upstream.statusText,
    headers: responseHeaders
  });
};
