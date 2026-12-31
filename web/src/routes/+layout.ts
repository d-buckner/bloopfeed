import type { LayoutLoad } from './$types';
import { getJson } from '$lib/loadApi';
import type { HealthResponse, JobsResponse, MeResponse } from '$lib/types';

export const ssr = false;

async function ignore<T>(promise: Promise<T>): Promise<T | null> {
  try {
    return await promise;
  } catch {
    return null;
  }
}

export const load: LayoutLoad = async ({ fetch, url }) => {
  if (url.pathname === '/login') {
    return { username: null, workerOnline: false, activeJobs: 0 };
  }
  const [me, health, jobs] = await Promise.all([
    ignore(getJson<MeResponse>(fetch, '/api/me')),
    ignore(getJson<HealthResponse>(fetch, '/api/health')),
    ignore(getJson<JobsResponse>(fetch, '/api/jobs'))
  ]);
  const activeJobs = jobs
    ? jobs.jobs.filter((job) => job.status === 'queued' || job.status === 'running').length
    : 0;
  return {
    username: me?.username ?? null,
    workerOnline: health?.status === 'ok',
    activeJobs
  };
};
