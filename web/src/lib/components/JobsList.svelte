<script lang="ts">
  import { onMount } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import { cancelJob } from '$lib/apiClient';
  import { relativeDate } from '$lib/format';
  import { jobProgress, jobTitle, splitJobs } from '$lib/jobs';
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

  let { active: activeJobs, recent: recentJobs } = $derived(splitJobs(jobs));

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
        <p>
          A durable worker processes one step at a time. Jobs survive restarts and retry after a
          failed lease.
        </p>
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
      <p class="panel-sub">
        Progress persists in SQLite. Cancel stops the job at the next safe step.
      </p>

      {#if activeJobs.length === 0}
        <p class="muted panel-empty">No active jobs.</p>
      {:else}
        {#each activeJobs as job (job.id)}
          <div class="job">
            <div class="job-top">
              <div class="job-title-wrap">
                <div class="job-title">{jobTitle(job)}</div>
              </div>
              <div class="job-pct mono">{Math.round(jobProgress(job))}%</div>
            </div>
            <div
              class="progress"
              role="progressbar"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={Math.round(jobProgress(job))}
              aria-label={`${jobTitle(job)} progress`}
            >
              <span style={`width: ${jobProgress(job)}%`}></span>
            </div>
            <div class="job-meta">
              <span class="job-step">
                <span class="live-dot"></span>
                {job.step ?? 'Waiting'}
              </span>
              <span aria-hidden="true">·</span>
              <span class="mono">attempt {job.attempts}/{job.max_attempts}</span>
              <span aria-hidden="true">·</span>
              <span>updated {relativeDate(job.updated_at, new Date(now))}</span>
              <button
                class="btn btn-compact cancel-btn"
                type="button"
                onclick={() => onCancel(job.id)}
                disabled={pending.kind === 'cancelling' && pending.jobId === job.id}
              >
                {pending.kind === 'cancelling' && pending.jobId === job.id ? 'Cancelling…' : 'Cancel'}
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

  .job .progress {
    max-width: none;
    margin-top: 12px;
  }

  .job-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .job-step {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink);
    font-weight: 500;
  }

  .job-step .live-dot {
    width: 6px;
    height: 6px;
    box-shadow: none;
  }

  .cancel-btn {
    margin-left: auto;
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
  }
</style>
