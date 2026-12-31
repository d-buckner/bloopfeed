import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import JobsList from './JobsList.svelte';
import type { JobView } from '$lib/types';

const job: JobView = {
  id: 'job-1',
  episode_id: 10,
  episode_title: 'Why Everyone Is Suddenly Talking About TPUs',
  status: 'running',
  attempts: 1,
  max_attempts: 3,
  progress: 68,
  stage_progress: 50,
  step: 'detect',
  skipped_stages: ['transcribe'],
  error: null,
  created_at: '2026-04-10T10:00:00Z',
  updated_at: '2026-04-10T10:05:00Z'
};

describe('JobsList SSR', () => {
  it('renders one overall percentage with the stage rail and plain-language copy', () => {
    const now = Date.parse('2026-04-10T10:02:00Z');
    const { body } = render(JobsList, { props: { jobs: [job], now } });

    expect(body).toContain('Finding ads');
    expect(body).toContain('68%');
    expect(body).toContain('Checking the transcript for ads');
    expect(body).toContain('Get episode');
    expect(body).toContain('Make transcript');
    expect(body).toContain('Find ads');
    expect(body).toContain('Cut ads');
    expect(body).toContain('rail-seg skipped');
    expect(body).toContain('width: 50%');
    expect(body).not.toContain('50%</span>');
    expect(body).toContain('Cancel job');
  });
});
