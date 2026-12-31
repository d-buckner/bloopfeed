import { describe, expect, it } from 'vitest';
import { jobProgress, jobStageSummary, jobStages, jobTitle, splitJobs } from './jobs';
import type { JobView } from './types';

const job: JobView = {
  id: 'job-1',
  episode_id: 10,
  episode_title: 'Episode One',
  status: 'running',
  attempts: 1,
  max_attempts: 3,
  progress: 68,
  stage_progress: 50,
  step: 'detect',
  skipped_stages: [],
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

describe('jobStages', () => {
  it('marks previous stages done, the current stage partial, and later stages pending', () => {
    expect(jobStages(job)).toEqual([
      { key: 'download', label: 'Get episode', state: 'done', fill: 100 },
      { key: 'transcribe', label: 'Make transcript', state: 'done', fill: 100 },
      { key: 'detect', label: 'Find ads', state: 'current', fill: 50 },
      { key: 'cut', label: 'Cut ads', state: 'pending', fill: 0 }
    ]);
  });

  it('marks skipped stages and fills them', () => {
    const stages = jobStages({ ...job, skipped_stages: ['transcribe'], step: 'detect' });
    expect(stages[1]).toEqual({
      key: 'transcribe',
      label: 'Make transcript',
      state: 'skipped',
      fill: 100
    });
  });

  it('starts queued jobs as pending until the worker reports a stage', () => {
    const stages = jobStages({ ...job, status: 'queued', step: null, stage_progress: 0 });
    expect(stages.every((stage) => stage.state === 'pending')).toBe(true);
  });

  it('marks all stages done when the job succeeds', () => {
    const stages = jobStages({
      ...job,
      status: 'succeeded',
      step: 'done',
      progress: 100,
      stage_progress: 100
    });
    expect(stages.every((stage) => stage.state === 'done' && stage.fill === 100)).toBe(true);
  });
});

describe('jobStageSummary', () => {
  it('describes the current stage in plain language', () => {
    expect(jobStageSummary(job)).toEqual({
      name: 'Finding ads',
      hint: 'Checking the transcript for ads',
      active: true
    });
    expect(jobStageSummary({ ...job, step: 'transcribe' }).name).toBe('Making a transcript');
  });

  it('describes queued and finished jobs without a live dot', () => {
    expect(jobStageSummary({ ...job, status: 'queued', step: null })).toEqual({
      name: 'Waiting to start',
      hint: 'Queued for the worker',
      active: false
    });
    expect(jobStageSummary({ ...job, status: 'succeeded', step: 'done' })).toEqual({
      name: 'Done',
      hint: 'Episode is ready',
      active: false
    });
  });
});
