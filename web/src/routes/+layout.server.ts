import type { LayoutServerLoad } from './$types';
import { apiFetch, cookieHeader } from '$lib/server/api';
import type { HealthResponse, JobsResponse, MeResponse } from '$lib/types';

async function ignore<T>(promise: Promise<T>): Promise<T | null> {
  try {
    return await promise;
  } catch {
    return null;
  }
}

export const load: LayoutServerLoad = async ({ request, url }) => {
  if (url.pathname === '/login') {
    return { username: null, workerOnline: false, activeJobs: 0 };
  }
  const cookie = cookieHeader(request);
  const [me, health, jobs] = await Promise.all([
    ignore(apiFetch<MeResponse>('/api/me', { cookie })),
    ignore(apiFetch<HealthResponse>('/api/health', { cookie })),
    ignore(apiFetch<JobsResponse>('/api/jobs', { cookie }))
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
