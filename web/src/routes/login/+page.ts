import type { PageLoad } from './$types';
import { getJson } from '$lib/loadApi';
import type { MeResponse } from '$lib/types';

export const load: PageLoad = async ({ fetch, url }) => {
  const me = await getJson<MeResponse>(fetch, '/api/me');
  return {
    me,
    ssoError: url.searchParams.get('sso_error') === '1'
  };
};
