import type { JobView } from './types';

export function splitJobs(jobs: JobView[]): { active: JobView[]; recent: JobView[] } {
  return {
    active: jobs.filter((job) => job.status === 'queued' || job.status === 'running'),
    recent: jobs.filter((job) => job.status !== 'queued' && job.status !== 'running')
  };
}

export function jobProgress(job: JobView): number {
  if (!Number.isFinite(job.progress)) return 0;
  return Math.min(100, Math.max(0, job.progress));
}

export function jobTitle(job: JobView): string {
  return job.episode_title ?? `Episode ${job.episode_id}`;
}
