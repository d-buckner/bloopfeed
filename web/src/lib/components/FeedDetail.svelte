<script lang="ts">
  import { onDestroy } from 'svelte';
  import { goto, invalidateAll } from '$app/navigation';
  import { formatDate, formatDuration, relativeDate } from '$lib/format';
  import type { EpisodeView, FeedSummary } from '$lib/types';
  import StatusChip from './StatusChip.svelte';

  let {
    feed,
    episodes,
    now
  }: { feed: FeedSummary; episodes: EpisodeView[]; now: number } = $props();

  let busyAction = $state<string | null>(null);
  let updatingEpisodeId = $state<number | null>(null);
  let error = $state<string | null>(null);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  let privateUrl = $state<string | null>(null);
  let privateCopied = $state(false);
  let privateCopiedTimer: ReturnType<typeof setTimeout> | undefined;

  onDestroy(() => {
    if (copiedTimer) clearTimeout(copiedTimer);
    if (privateCopiedTimer) clearTimeout(privateCopiedTimer);
  });

  async function copyFeedUrl() {
    try {
      await navigator.clipboard.writeText(feed.feed_url);
      copied = true;
      if (copiedTimer) clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => (copied = false), 2000);
    } catch {
      error = 'Could not copy the RSS URL.';
    }
  }

  async function createPrivateLink() {
    busyAction = 'token';
    error = null;
    try {
      const response = await fetch(`/api/feeds/${feed.id}/tokens`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: '{}'
      });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not create a private feed link.';
        return;
      }
      const data = await response.json();
      privateUrl = data.feed_url;
      privateCopied = false;
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busyAction = null;
    }
  }

  async function copyPrivateUrl() {
    if (!privateUrl) return;
    try {
      await navigator.clipboard.writeText(privateUrl);
      privateCopied = true;
      if (privateCopiedTimer) clearTimeout(privateCopiedTimer);
      privateCopiedTimer = setTimeout(() => (privateCopied = false), 2000);
    } catch {
      error = 'Could not copy the private feed URL.';
    }
  }

  async function refreshFeed() {
    busyAction = 'refresh';
    error = null;
    try {
      const response = await fetch(`/api/feeds/${feed.id}/refresh`, { method: 'POST' });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not refresh the feed.';
        return;
      }
      await invalidateAll();
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busyAction = null;
    }
  }

  async function deleteFeed() {
    if (!confirm(`Delete "${feed.title}" and its episodes?`)) return;
    busyAction = 'delete';
    error = null;
    try {
      const response = await fetch(`/api/feeds/${feed.id}`, { method: 'DELETE' });
      if (!response.ok && response.status !== 204) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not delete the feed.';
        return;
      }
      await goto('/');
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busyAction = null;
    }
  }

  async function toggleWhitelist(episode: EpisodeView, input: HTMLInputElement) {
    updatingEpisodeId = episode.id;
    error = null;
    try {
      const response = await fetch(`/api/episodes/${episode.id}`, {
        method: 'PATCH',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ whitelisted: !episode.whitelisted })
      });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        throw new Error(data.error ?? 'Could not update the episode.');
      }
      await invalidateAll();
    } catch (cause) {
      input.checked = episode.whitelisted;
      error = cause instanceof Error ? cause.message : 'Could not update the episode.';
    } finally {
      updatingEpisodeId = null;
    }
  }

  async function processEpisode(episode: EpisodeView) {
    updatingEpisodeId = episode.id;
    error = null;
    try {
      const response = await fetch(`/api/episodes/${episode.id}/process`, { method: 'POST' });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not start processing.';
        return;
      }
      await invalidateAll();
    } catch {
      error = 'Could not reach the server.';
    } finally {
      updatingEpisodeId = null;
    }
  }
</script>

<div class="feed-detail">
  <header class="detail-header">
    <div class="detail-title-row">
      {#if feed.image_url}
        <img class="detail-art" src={feed.image_url} alt="" width="56" height="56" loading="lazy" />
      {/if}
      <div class="detail-title">
        <h1>{feed.title}</h1>
        <p class="muted detail-meta">
          {feed.author ?? 'Unknown author'} · <span class="mono">{feed.ready_count}/{feed.episode_count} ready</span>
          · updated {relativeDate(feed.last_changed_at, new Date(now))}
        </p>
      </div>
    </div>

    <div class="rss-row">
      <div class="rss-url">
        <span class="label muted">RSS URL</span>
        <span class="mono rss-url-value">{feed.feed_url}</span>
      </div>
      <button class="btn btn-compact" type="button" onclick={copyFeedUrl}>
        {copied ? 'Copied' : 'Copy RSS URL'}
      </button>
    </div>

    <div class="detail-actions">
      <button
        class="btn btn-compact"
        type="button"
        onclick={refreshFeed}
        disabled={busyAction !== null}
      >
        {busyAction === 'refresh' ? 'Refreshing…' : 'Refresh'}
      </button>
      <button
        class="btn btn-compact"
        type="button"
        onclick={createPrivateLink}
        disabled={busyAction !== null}
      >
        {busyAction === 'token' ? 'Creating…' : 'Create private feed link'}
      </button>
      <button
        class="btn btn-compact btn-danger"
        type="button"
        onclick={deleteFeed}
        disabled={busyAction !== null}
      >
        {busyAction === 'delete' ? 'Deleting…' : 'Delete feed'}
      </button>
    </div>
    {#if privateUrl}
      <div class="rss-row">
        <div class="rss-url">
          <span class="label muted">Private RSS URL (shown once)</span>
          <span class="mono rss-url-value">{privateUrl}</span>
        </div>
        <button class="btn btn-compact" type="button" onclick={copyPrivateUrl}>
          {privateCopied ? 'Copied' : 'Copy private URL'}
        </button>
      </div>
    {/if}
  </header>

  {#if error}
    <p class="alert alert-error" role="alert">{error}</p>
  {/if}

  <section class="episodes" aria-label="Episodes">
    <div class="episodes-head">
      <h2>Episodes</h2>
      <span class="muted label">{episodes.length} total</span>
    </div>

    {#if episodes.length === 0}
      <div class="card empty-card">
        <p class="muted">No episodes found for this feed.</p>
      </div>
    {:else}
      <ul class="episode-list">
        {#each episodes as episode (episode.id)}
          <li class="card episode-row">
            <div class="episode-main">
              <div class="episode-title-row">
                <span class="episode-title">{episode.title}</span>
                <StatusChip status={episode.status} />
                {#if episode.whitelisted}
                  <span class="chip" data-tone="neutral">Whitelisted</span>
                {/if}
              </div>
              <div class="episode-meta muted">
                <span>{formatDate(episode.release_date)}</span>
                <span aria-hidden="true">·</span>
                <span class="mono">{formatDuration(episode.duration_secs)}</span>
                {#if episode.status === 'ready' && episode.ad_count > 0}
                  <span aria-hidden="true">·</span>
                  <span class="result-summary mono">
                    {episode.ad_count} ad{episode.ad_count === 1 ? '' : 's'} removed · {formatDuration(
                      episode.ad_seconds
                    )}
                  </span>
                {/if}
              </div>
            </div>

            <div class="episode-actions">
              <label class="whitelist-toggle label">
                <input
                  type="checkbox"
                  checked={episode.whitelisted}
                  disabled={updatingEpisodeId === episode.id}
                  onchange={(event) => toggleWhitelist(episode, event.currentTarget)}
                />
                Whitelist
              </label>
              <button
                class="btn btn-compact"
                type="button"
                onclick={() => processEpisode(episode)}
                disabled={
                  updatingEpisodeId === episode.id ||
                  episode.status === 'queued' ||
                  episode.status === 'processing'
                }
              >
                {episode.status === 'ready'
                  ? 'Reprocess'
                  : episode.status === 'failed'
                    ? 'Retry'
                    : 'Process'}
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .feed-detail {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .detail-header {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .detail-title-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .detail-art {
    width: 56px;
    height: 56px;
    border-radius: var(--radius-card);
    object-fit: cover;
    background: var(--surface-muted);
  }

  .detail-title {
    min-width: 0;
  }

  .detail-meta {
    margin: 2px 0 0;
  }

  .rss-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    background: var(--surface);
    border: 1px solid var(--hairline);
    border-radius: var(--radius-card);
  }

  .rss-url {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .rss-url-value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .detail-actions {
    display: flex;
    gap: 8px;
  }

  .episodes {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .episodes-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }

  .episode-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .episode-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 12px;
  }

  .episode-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .episode-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .episode-title {
    font-weight: 500;
  }

  .episode-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
    line-height: 16px;
  }

  .result-summary {
    color: var(--success-ink);
  }

  .episode-actions {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .whitelist-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    cursor: pointer;
    white-space: nowrap;
  }

  .whitelist-toggle input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
  }

  .empty-card {
    padding: 20px;
    text-align: center;
  }

  .empty-card p {
    margin: 0;
  }

  @media (max-width: 640px) {
    .episode-row {
      flex-direction: column;
      align-items: stretch;
    }

    .episode-actions {
      justify-content: space-between;
    }
  }
</style>
