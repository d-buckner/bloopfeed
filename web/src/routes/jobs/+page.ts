import { redirect } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import { getJson, LoadApiError } from '$lib/loadApi';
import type { JobsResponse } from '$lib/types';

export const load: PageLoad = async ({ fetch }) => {
  try {
    const { jobs } = await getJson<JobsResponse>(fetch, '/api/jobs');
    return { jobs, now: Date.now() };
  } catch (cause) {
    if (cause instanceof LoadApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
};
