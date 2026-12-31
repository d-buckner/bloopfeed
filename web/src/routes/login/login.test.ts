import { describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { MeResponse } from '$lib/types';
import { load } from './+page';
import LoginPage from './+page.svelte';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' }
  });
}

function loadEvent(url: string, fetchFn: typeof fetch) {
  return {
    url: new URL(url),
    fetch: fetchFn,
    params: {},
    route: { id: null },
    locals: {},
    depends: () => {},
    parent: async () => ({}),
    untrack: <T>(fn: () => T) => fn()
  } as unknown as Parameters<typeof load>[0];
}

const ssoMe: MeResponse = {
  authenticated: false,
  username: null,
  auth_required: true,
  local_login_enabled: false,
  sso: {
    enabled: true,
    login_url: '/api/auth/oidc/login',
    button_label: 'Sign in with SSO'
  }
};

const localMe: MeResponse = {
  authenticated: false,
  username: null,
  auth_required: true,
  local_login_enabled: true,
  sso: {
    enabled: false,
    login_url: '/api/auth/oidc/login',
    button_label: 'Sign in with SSO'
  }
};

describe('login page load', () => {
  it('loads auth settings from /api/me and reads sso_error', async () => {
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) =>
      jsonResponse(ssoMe)
    );

    const result = (await load(loadEvent('http://localhost/login?sso_error=1', fetchMock))) as {
      me: MeResponse;
      ssoError: boolean;
    };

    expect(result.me).toEqual(ssoMe);
    expect(result.ssoError).toBe(true);
    expect(String(fetchMock.mock.calls[0]![0])).toBe('/api/me');
  });

  it('reports no sso error without the query flag', async () => {
    const fetchMock = vi.fn(async () => jsonResponse(localMe));
    const result = (await load(loadEvent('http://localhost/login', fetchMock))) as {
      me: MeResponse;
      ssoError: boolean;
    };
    expect(result.me).toEqual(localMe);
    expect(result.ssoError).toBe(false);
  });
});

describe('login page SSR', () => {
  it('renders the SSO button and hides the password form when local login is disabled', () => {
    const { body } = render(LoginPage, {
      props: { data: { username: null, workerOnline: false, activeJobs: 0, me: ssoMe, ssoError: true } }
    });
    expect(body).toContain('href="/api/auth/oidc/login"');
    expect(body).toContain('data-sveltekit-reload');
    expect(body).toContain('Sign in with SSO');
    expect(body).toContain('Single sign-on failed');
    expect(body).not.toContain('name="password"');
  });

  it('renders the password form and hides the SSO button when SSO is disabled', () => {
    const { body } = render(LoginPage, {
      props: { data: { username: null, workerOnline: false, activeJobs: 0, me: localMe, ssoError: false } }
    });
    expect(body).toContain('name="password"');
    expect(body).not.toContain('/api/auth/oidc/login');
    expect(body).not.toContain('Single sign-on failed');
  });
});
