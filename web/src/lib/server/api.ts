export class ApiError extends Error {
  readonly status: number;
  readonly body: unknown;

  constructor(status: number, message: string, body?: unknown) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }
}

export function apiBaseUrl(): string {
  return (process.env.BLOOPFEED_API_URL || 'http://127.0.0.1:8080').replace(/\/+$/, '');
}

export interface ApiFetchOptions {
  cookie?: string | null;
  method?: string;
  body?: unknown;
  headers?: HeadersInit;
  fetchImpl?: typeof fetch;
}

export async function apiFetch<T>(path: string, options: ApiFetchOptions = {}): Promise<T> {
  const { cookie, method = 'GET', body, fetchImpl = fetch } = options;
  const headers = new Headers(options.headers);

  if (cookie) {
    headers.set('cookie', cookie);
  }

  let requestBody: BodyInit | undefined;
  if (body !== undefined) {
    if (typeof body === 'string' || body instanceof FormData || body instanceof URLSearchParams) {
      requestBody = body;
    } else {
      headers.set('content-type', 'application/json');
      requestBody = JSON.stringify(body);
    }
  }

  const response = await fetchImpl(`${apiBaseUrl()}${path}`, {
    method,
    headers,
    body: requestBody
  });

  if (response.status === 204 || response.status === 205) {
    return undefined as T;
  }

  const text = await response.text();
  let parsed: unknown;
  if (text) {
    try {
      parsed = JSON.parse(text);
    } catch {
      if (response.ok) {
        throw new ApiError(response.status, 'Invalid JSON response from API', text);
      }
      parsed = text;
    }
  }

  if (!response.ok) {
    const message =
      parsed && typeof parsed === 'object' && 'error' in parsed && typeof parsed.error === 'string'
        ? parsed.error
        : `API request failed with status ${response.status}`;
    throw new ApiError(response.status, message, parsed);
  }

  return parsed as T;
}

export function cookieHeader(request: Request): string | null {
  return request.headers.get('cookie');
}
