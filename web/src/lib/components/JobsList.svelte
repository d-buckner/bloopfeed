<script lang="ts">
  import { onMount } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import { cancelJob } from '$lib/apiClient';
  import { relativeDate } from '$lib/format';
  import { jobProgress, jobStageSummary, jobStages, jobTitle, splitJobs } from '$lib/jobs';
  import { toast } from '$lib/toast.svelte';
  import type { JobView } from '$lib/types';
  import Icon from './Icon.svelte';
  import StatusChip from './StatusChip.svelte';

  let { jobs, now }: { jobs: JobView[]; now: number } = $props();

  type Pending =
    | { kind: 'idle' }
    | { kind: 'refreshing' }
    | { kind: 'cancelling'; jobId: string };

  let pending = $state<Pending>({ kind: 'idle' });
  let error = $state<string | null>(null);

  let split = $derived(splitJobs(jobs));
  let activeJobs = $derived(
    split.active.map((job) => ({
      job,
      stages: jobStages(job),
      summary: jobStageSummary(job),
      progress: jobProgress(job)
    }))
  );
  let recentJobs = $derived(split.recent);

  onMount(() => {
    const timer = setInterval(() => {
      void invalidateAll();
    }, 5000);
    return () => clearInterval(timer);
  });

  async function refresh() {
    pending = { kind: 'refreshing' };
    error = null;
    try {
      await invalidateAll();
      toast('Job list refreshed');
    } finally {
      pending = { kind: 'idle' };
    }
  }

  async function onCancel(jobId: string) {
    pending = { kind: 'cancelling', jobId };
    error = null;
    try {
      await cancelJob(jobId);
      await invalidateAll();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not cancel the job.';
    } finally {
      pending = { kind: 'idle' };
    }
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <div class="eyebrow">Queue</div>
        <h1>Activity</h1>
        <p>Bloopfeed cleans new episodes in the background. You can close this page and come back.</p>
      </div>
      <button class="btn" type="button" onclick={refresh} disabled={pending.kind === 'refreshing'}>
        <Icon name="refresh" /> {pending.kind === 'refreshing' ? 'Refreshing…' : 'Refresh'}
      </button>
    </div>

    {#if error}
      <p class="alert alert-error" role="alert">{error}</p>
    {/if}

    <section class="card panel" aria-label="Active jobs">
      <div class="panel-head">
        <h2>Active</h2>
        <span class="count-pill mono">{activeJobs.length} running</span>
      </div>
      <p class="panel-sub">Each step shows its own progress. Cancel stops the job safely.</p>

      {#if activeJobs.length === 0}
        <p class="muted panel-empty">No active jobs.</p>
      {:else}
        {#each activeJobs as item (item.job.id)}
          <div class="job">
            <div class="job-top">
              <div class="job-title-wrap">
                <div class="job-title">{jobTitle(item.job)}</div>
              </div>
              <div class="job-pct mono">{Math.round(item.progress)}%</div>
            </div>
            <div class="job-stage-line">
              <span class="job-stage-name">
                {#if item.summary.active}<span class="live-dot"></span>{/if}
                {item.summary.name}
              </span>
            </div>
            <div
              class="job-rail"
              role="progressbar"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={Math.round(item.progress)}
              aria-label={`${jobTitle(item.job)} progress`}
            >
              {#each item.stages as stage (stage.key)}
                <div class="rail-seg {stage.state}">
                  <div class="rail-track"><span style={`width: ${stage.fill}%`}></span></div>
                  <span class="rail-label">{stage.label}</span>
                </div>
              {/each}
            </div>
            <div class="job-hint">{item.summary.hint}</div>
            <div class="job-foot">
              <span>
                {item.job.status === 'queued' ? 'Queued' : 'Started'}
                {relativeDate(item.job.created_at, new Date(now))}
              </span>
              <button
                class="btn btn-compact"
                type="button"
                onclick={() => onCancel(item.job.id)}
                disabled={pending.kind === 'cancelling' && pending.jobId === item.job.id}
              >
                {pending.kind === 'cancelling' && pending.jobId === item.job.id
                  ? 'Cancelling…'
                  : 'Cancel job'}
              </button>
            </div>
          </div>
        {/each}
      {/if}
    </section>

    <section class="card panel" aria-label="Recent jobs">
      <div class="panel-head">
        <h2>Recent</h2>
        <span class="count-pill mono">{recentJobs.length} finished</span>
      </div>
      {#if recentJobs.length === 0}
        <p class="muted panel-empty">No recent jobs.</p>
      {:else}
        <div class="job-table">
          <div class="job-row header">
            <div>Episode</div>
            <div>Status</div>
            <div class="col-attempts">Attempts</div>
            <div class="col-when">When</div>
          </div>
          {#each recentJobs as job (job.id)}
            <div class="job-row">
              <div class="job-name">
                <strong>{jobTitle(job)}</strong>
                {#if job.error}
                  <span class="job-error">{job.error}</span>
                {/if}
              </div>
              <div><StatusChip status={job.status} /></div>
              <div class="job-cell col-attempts mono">{job.attempts}/{job.max_attempts}</div>
              <div class="job-cell col-when">{relativeDate(job.updated_at, new Date(now))}</div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
  }

  .page-inner {
    max-width: 1040px;
    margin: 0 auto;
    padding: 28px 30px 48px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .page-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .page-head h1 {
    font-size: 26px;
    line-height: 32px;
    font-weight: 600;
    letter-spacing: -0.025em;
    margin-top: 3px;
  }

  .page-head p {
    margin-top: 4px;
    font-size: 13px;
    color: var(--muted);
    max-width: 62ch;
  }

  .panel {
    padding: 18px 20px 20px;
  }

  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 6px;
  }

  .panel-head h2 {
    font-size: 15px;
    line-height: 22px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .count-pill {
    font-size: 11px;
    color: var(--muted);
    padding: 3px 8px;
    border-radius: 999px;
    border: 1px solid var(--hairline);
    background: var(--surface-muted);
    white-space: nowrap;
  }

  .panel-sub {
    font-size: 12px;
    color: var(--muted);
    margin-bottom: 10px;
  }

  .panel-empty {
    padding: 14px 0 2px;
    font-size: 12.5px;
  }

  .job {
    padding: 16px 0;
    border-top: 1px solid var(--hairline);
  }

  .job:first-of-type {
    border-top: none;
    padding-top: 8px;
  }

  .job-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .job-title-wrap {
    min-width: 0;
  }

  .job-title {
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.01em;
    margin-top: 2px;
  }

  .job-pct {
    font-size: 13px;
    font-weight: 600;
    color: var(--sky-ink);
  }

  .job-stage-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 12px;
    font-size: 12px;
  }

  .job-stage-name {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
    color: var(--ink);
  }

  .job-stage-name .live-dot {
    width: 7px;
    height: 7px;
    box-shadow: none;
  }

  .job-rail {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
    margin-top: 8px;
  }

  .rail-seg {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .rail-track {
    height: 5px;
    border-radius: 999px;
    background: var(--surface-muted);
    border: 1px solid var(--hairline);
    overflow: hidden;
  }

  .rail-track > span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--accent), var(--accent-bright));
  }

  .rail-seg.done .rail-track > span {
    opacity: 0.8;
  }

  .rail-seg.skipped .rail-track > span {
    background: var(--hairline-strong);
    opacity: 1;
  }

  .rail-seg.pending .rail-track {
    opacity: 0.65;
  }

  .rail-seg.current .rail-track {
    border-color: rgba(37, 99, 235, 0.35);
    background: var(--accent-soft);
  }

  .rail-seg.current .rail-track > span {
    animation: stage-glow 1.6s ease-in-out infinite alternate;
  }

  @keyframes stage-glow {
    from {
      filter: brightness(0.92);
    }
    to {
      filter: brightness(1.18);
    }
  }

  .rail-label {
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rail-seg.done .rail-label,
  .rail-seg.skipped .rail-label {
    color: var(--muted);
  }

  .rail-seg.current .rail-label {
    color: var(--ink);
    font-weight: 600;
  }

  .job-hint {
    margin-top: 9px;
    font-size: 12px;
    line-height: 17px;
    color: var(--muted);
  }

  .job-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 12px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .job-table {
    display: flex;
    flex-direction: column;
  }

  .job-row {
    display: grid;
    grid-template-columns: minmax(0, 2.5fr) minmax(0, 1fr) 86px 76px;
    gap: 12px;
    align-items: center;
    padding: 12px 0;
    border-top: 1px solid var(--hairline);
  }

  .job-row.header {
    border-top: none;
    padding: 6px 0 8px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
  }

  .job-name {
    min-width: 0;
  }

  .job-name strong {
    display: block;
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .job-error {
    display: block;
    font-size: 11.5px;
    color: var(--danger);
    margin-top: 3px;
  }

  .job-cell {
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (max-width: 1023px) {
    .job-row {
      grid-template-columns: minmax(0, 1.8fr) 118px 76px;
    }

    .job-row .col-attempts {
      display: none;
    }

    .page-inner {
      padding: 20px 16px 40px;
    }
  }

  @media (max-width: 720px) {
    .job-row {
      grid-template-columns: minmax(0, 1fr) 112px;
    }

    .job-row .col-when {
      display: none;
    }

    .rail-label {
      display: none;
    }

    .job-rail {
      gap: 4px;
    }

    .job-hint {
      margin-top: 8px;
    }
  }
</style>
