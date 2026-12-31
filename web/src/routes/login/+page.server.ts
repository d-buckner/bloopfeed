import type { PageServerLoad } from './$types';
import { apiFetch, cookieHeader } from '$lib/server/api';
import type { MeResponse } from '$lib/types';

export const load: PageServerLoad = async ({ request, url }) => {
  const me = await apiFetch<MeResponse>('/api/me', {
    cookie: cookieHeader(request)
  });
  return {
    me,
    ssoError: url.searchParams.get('sso_error') === '1'
  };
};
