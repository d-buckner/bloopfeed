<script lang="ts">
  import { onMount } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import { relativeDate } from '$lib/format';
  import type { JobView } from '$lib/types';
  import StatusChip from './StatusChip.svelte';

  let { jobs, now }: { jobs: JobView[]; now: number } = $props();

  let cancellingId = $state<string | null>(null);
  let error = $state<string | null>(null);

  let activeJobs = $derived(
    jobs.filter((job) => job.status === 'queued' || job.status === 'running')
  );
  let recentJobs = $derived(
    jobs.filter((job) => job.status !== 'queued' && job.status !== 'running')
  );

  onMount(() => {
    const timer = setInterval(() => {
      void invalidateAll();
    }, 5000);
    return () => clearInterval(timer);
  });

  function progressPercent(job: JobView): number {
    if (!Number.isFinite(job.progress)) return 0;
    return Math.min(100, Math.max(0, job.progress));
  }

  async function cancelJob(job: JobView) {
    cancellingId = job.id;
    error = null;
    try {
      const response = await fetch(`/api/jobs/${job.id}/cancel`, { method: 'POST' });
      if (!response.ok && response.status !== 204) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not cancel the job.';
        return;
      }
      await invalidateAll();
    } catch {
      error = 'Could not reach the server.';
    } finally {
      cancellingId = null;
    }
  }
</script>

<div class="jobs">
  <header class="jobs-head">
    <h1>Jobs</h1>
    <span class="muted label">Updates every 5 seconds</span>
  </header>

  {#if error}
    <p class="alert alert-error" role="alert">{error}</p>
  {/if}

  <section class="job-section" aria-label="Active jobs">
    <h2>Active</h2>
    {#if activeJobs.length === 0}
      <div class="card job-card">
        <p class="muted no-jobs">No active jobs.</p>
      </div>
    {:else}
      <ul class="job-list">
        {#each activeJobs as job (job.id)}
          <li class="card job-card">
            <div class="job-top">
              <div class="job-title-row">
                <span class="job-title">{job.episode_title ?? `Episode ${job.episode_id}`}</span>
                <StatusChip status={job.status} />
              </div>
              <button
                class="btn btn-compact"
                type="button"
                onclick={() => cancelJob(job)}
                disabled={cancellingId === job.id}
              >
                {cancellingId === job.id ? 'Cancelling…' : 'Cancel'}
              </button>
            </div>
            <div class="progress-row">
              <div
                class="progress"
                role="progressbar"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={Math.round(progressPercent(job))}
                aria-label={`${job.episode_title ?? 'Episode'} progress`}
              >
                <span style={`width: ${progressPercent(job)}%`}></span>
              </div>
              <span class="mono progress-value">{Math.round(progressPercent(job))}%</span>
            </div>
            <div class="job-meta muted">
              <span>{job.step ?? 'Waiting'}</span>
              <span aria-hidden="true">·</span>
              <span class="mono">attempt {job.attempts}/{job.max_attempts}</span>
              <span aria-hidden="true">·</span>
              <span>updated {relativeDate(job.updated_at, new Date(now))}</span>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="job-section" aria-label="Recent jobs">
    <h2>Recent</h2>
    {#if recentJobs.length === 0}
      <div class="card job-card">
        <p class="muted no-jobs">No recent jobs.</p>
      </div>
    {:else}
      <ul class="job-list">
        {#each recentJobs as job (job.id)}
          <li class="card job-card">
            <div class="job-top">
              <div class="job-title-row">
                <span class="job-title">{job.episode_title ?? `Episode ${job.episode_id}`}</span>
                <StatusChip status={job.status} />
              </div>
            </div>
            <div class="job-meta muted">
              <span class="mono">attempt {job.attempts}/{job.max_attempts}</span>
              <span aria-hidden="true">·</span>
              <span>updated {relativeDate(job.updated_at, new Date(now))}</span>
            </div>
            {#if job.error}
              <p class="alert alert-error job-error">{job.error}</p>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .jobs {
    height: 100%;
    overflow-y: auto;
    max-width: 900px;
    margin: 0 auto;
    padding: 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .jobs-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .job-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .job-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .job-card {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .job-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .job-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .job-title {
    font-weight: 500;
  }

  .progress-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .progress {
    flex: 1;
  }

  .progress-value {
    min-width: 42px;
    text-align: right;
    font-size: 12px;
  }

  .job-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
    line-height: 16px;
  }

  .job-error {
    margin: 0;
  }

  .no-jobs {
    margin: 0;
  }
</style>
