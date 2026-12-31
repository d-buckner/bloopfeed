import { describe, expect, it } from 'vitest';
import { jobProgress, jobTitle, splitJobs } from './jobs';
import type { JobView } from './types';

const job: JobView = {
  id: 'job-1',
  episode_id: 10,
  episode_title: 'Episode One',
  status: 'running',
  attempts: 1,
  max_attempts: 3,
  progress: 42,
  step: 'processing',
  error: null,
  created_at: '2026-04-10T10:00:00Z',
  updated_at: '2026-04-10T10:05:00Z'
};

describe('jobs helpers', () => {
  it('splits active and recent jobs', () => {
    const jobs = [
      job,
      { ...job, id: 'job-2', status: 'queued' as const },
      { ...job, id: 'job-3', status: 'succeeded' as const },
      { ...job, id: 'job-4', status: 'failed' as const }
    ];
    const result = splitJobs(jobs);
    expect(result.active.map((j) => j.id)).toEqual(['job-1', 'job-2']);
    expect(result.recent.map((j) => j.id)).toEqual(['job-3', 'job-4']);
  });

  it('clamps progress to 0..100', () => {
    expect(jobProgress({ ...job, progress: 42 })).toBe(42);
    expect(jobProgress({ ...job, progress: -5 })).toBe(0);
    expect(jobProgress({ ...job, progress: 150 })).toBe(100);
    expect(jobProgress({ ...job, progress: Number.NaN })).toBe(0);
  });

  it('falls back to the episode id when no title exists', () => {
    expect(jobTitle(job)).toBe('Episode One');
    expect(jobTitle({ ...job, episode_title: null })).toBe('Episode 10');
  });
});
