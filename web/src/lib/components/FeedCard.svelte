<script lang="ts">
  import { relativeDate } from '$lib/format';
  import type { FeedSummary } from '$lib/types';

  let { feed, selected = false, now }: { feed: FeedSummary; selected?: boolean; now: number } =
    $props();
</script>

<a
  class="feed-card card {selected ? 'selected' : ''}"
  href={`/?feed=${feed.id}`}
  aria-current={selected ? 'page' : undefined}
>
  {#if feed.image_url}
    <img class="feed-art" src={feed.image_url} alt="" width="48" height="48" loading="lazy" />
  {:else}
    <div class="feed-art feed-art-fallback" aria-hidden="true">
      {feed.title.slice(0, 1).toUpperCase()}
    </div>
  {/if}
  <div class="feed-meta">
    <div class="feed-title">{feed.title}</div>
    <div class="feed-sub muted">{feed.author ?? feed.rss_url}</div>
    <div class="feed-summary">
      <span class="mono">{feed.ready_count}/{feed.episode_count} ready</span>
      <span aria-hidden="true">·</span>
      <span>{relativeDate(feed.last_changed_at, new Date(now))}</span>
    </div>
  </div>
</a>

<style>
  .feed-card {
    display: flex;
    gap: 12px;
    padding: 10px;
    color: var(--ink);
    transition:
      border-color 120ms ease,
      box-shadow 120ms ease,
      transform 120ms ease;
  }

  .feed-card:hover {
    text-decoration: none;
    border-color: var(--hairline-strong);
  }

  .feed-card:active {
    transform: scale(0.99);
  }

  .feed-card:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .feed-card.selected {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .feed-art {
    flex: 0 0 48px;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-control);
    object-fit: cover;
    background: var(--surface-muted);
  }

  .feed-art-fallback {
    display: grid;
    place-items: center;
    font-weight: 600;
    color: var(--muted);
  }

  .feed-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .feed-title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .feed-sub {
    font-size: 12px;
    line-height: 16px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .feed-summary {
    display: flex;
    gap: 4px;
    font-size: 12px;
    line-height: 16px;
    color: var(--muted);
  }
</style>
