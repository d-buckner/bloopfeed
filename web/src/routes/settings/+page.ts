import { redirect } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import { getJson, LoadApiError } from '$lib/loadApi';
import type { ConfigResponse } from '$lib/types';

export const load: PageLoad = async ({ fetch }) => {
  try {
    return await getJson<ConfigResponse>(fetch, '/api/config');
  } catch (cause) {
    if (cause instanceof LoadApiError && cause.status === 401) {
      throw redirect(303, '/login');
    }
    throw cause;
  }
};
