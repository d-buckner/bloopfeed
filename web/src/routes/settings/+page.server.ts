import { redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { ApiError, apiFetch, cookieHeader } from '$lib/server/api';
import type { ConfigResponse } from '$lib/types';

export const load: PageServerLoad = async ({ request }) => {
  try {
    return await apiFetch<ConfigResponse>('/api/config', {
      cookie: cookieHeader(request)
    });
  } catch (cause) {
    if (cause instanceof ApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
};
