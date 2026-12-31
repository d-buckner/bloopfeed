import { redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { ApiError, apiFetch, cookieHeader } from '$lib/server/api';
import type { JobsResponse } from '$lib/types';

export const load: PageServerLoad = async ({ request }) => {
  try {
    const { jobs } = await apiFetch<JobsResponse>('/api/jobs', {
      cookie: cookieHeader(request)
    });
    return { jobs, now: Date.now() };
  } catch (cause) {
    if (cause instanceof ApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
};
