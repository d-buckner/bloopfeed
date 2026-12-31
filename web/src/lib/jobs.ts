import type { JobView } from './types';

export type JobStageKey = 'download' | 'transcribe' | 'detect' | 'cut';
export type JobStageState = 'done' | 'current' | 'pending' | 'skipped';

export interface JobStageView {
  key: JobStageKey;
  label: string;
  state: JobStageState;
  fill: number;
}

export interface JobStageSummary {
  name: string;
  hint: string;
  active: boolean;
}

const STAGES: Array<{ key: JobStageKey; label: string; currentLabel: string; hint: string }> = [
  { key: 'download', label: 'Get episode', currentLabel: 'Getting the episode', hint: 'Saving the episode' },
  { key: 'transcribe', label: 'Make transcript', currentLabel: 'Making a transcript', hint: 'Turning audio into text' },
  { key: 'detect', label: 'Find ads', currentLabel: 'Finding ads', hint: 'Checking the transcript for ads' },
  { key: 'cut', label: 'Cut ads', currentLabel: 'Cutting ads', hint: 'Removing the ads' }
];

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

export function jobStages(job: JobView): JobStageView[] {
  const skipped = new Set(job.skipped_stages ?? []);
  const done = job.status === 'succeeded' || job.step === 'done';
  const currentIndex = STAGES.findIndex((stage) => stage.key === job.step);
  const stageProgress = Number.isFinite(job.stage_progress)
    ? Math.min(100, Math.max(0, job.stage_progress))
    : 0;
  return STAGES.map((stage, index) => {
    if (done) {
      return {
        key: stage.key,
        label: stage.label,
        state: skipped.has(stage.key) ? 'skipped' : 'done',
        fill: 100
      };
    }
    if (skipped.has(stage.key) && index < currentIndex) {
      return { key: stage.key, label: stage.label, state: 'skipped', fill: 100 };
    }
    if (index === currentIndex) {
      return { key: stage.key, label: stage.label, state: 'current', fill: stageProgress };
    }
    if (currentIndex !== -1 && index < currentIndex) {
      return { key: stage.key, label: stage.label, state: 'done', fill: 100 };
    }
    return { key: stage.key, label: stage.label, state: 'pending', fill: 0 };
  });
}

export function jobStageSummary(job: JobView): JobStageSummary {
  if (job.status === 'queued') {
    return { name: 'Waiting to start', hint: 'Queued for the worker', active: false };
  }
  if (job.status === 'succeeded' || job.step === 'done') {
    return { name: 'Done', hint: 'Episode is ready', active: false };
  }
  const stage = STAGES.find((item) => item.key === job.step);
  if (!stage) {
    return { name: 'Working on it', hint: 'Processing episode', active: true };
  }
  return { name: stage.currentLabel, hint: stage.hint, active: true };
}
