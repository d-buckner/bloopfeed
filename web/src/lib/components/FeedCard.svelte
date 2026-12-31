<script lang="ts">
  import { feedStatusLabel, relativeDate } from '$lib/format';
  import type { FeedSummary } from '$lib/types';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let { feed, selected = false, now }: { feed: FeedSummary; selected?: boolean; now: number } =
    $props();

  let status = $derived(feedStatusLabel(feed));
</script>

<a
  class="feed-card {selected ? 'selected' : ''}"
  href={`/?feed=${feed.id}`}
  aria-current={selected ? 'page' : undefined}
>
  <FeedArt seed={feed.uuid} imageUrl={feed.image_url} />
  <div class="feed-meta">
    <div class="feed-title-row">
      <span class="feed-title">{feed.title}</span>
    </div>
    <div class="feed-author">{feed.author ?? feed.rss_url}</div>
    <div class="feed-sub">
      <span class="feed-status tone-{status.tone}">{status.text}</span>
      <span class="sep">·</span>
      <span title={`Last changed ${new Date(feed.last_changed_at).toLocaleString()}`}>
        {relativeDate(feed.last_changed_at, new Date(now))}
      </span>
    </div>
  </div>
  <span class="chev"><Icon name="chevron" /></span>
</a>

<style>
  .feed-card {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px;
    border-radius: 10px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink);
    text-align: left;
    text-decoration: none;
    transition:
      background-color 140ms ease,
      border-color 140ms ease,
      box-shadow 140ms ease,
      transform 120ms ease;
  }

  .feed-card:hover {
    background: var(--surface-muted);
    text-decoration: none;
    color: var(--ink);
  }

  .feed-card:active {
    transform: scale(0.992);
  }

  .feed-card:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .feed-card.selected {
    background: var(--surface-raised);
    background: color-mix(in srgb, var(--surface-raised) 86%, transparent);
    border-color: var(--accent);
    box-shadow:
      inset 0 0 0 1px var(--accent),
      var(--shadow-card);
  }

  .feed-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .feed-title-row {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .feed-title {
    font-weight: 600;
    font-size: 14px;
    letter-spacing: -0.01em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .feed-author {
    font-size: 12px;
    line-height: 16px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .feed-sub {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-top: 2px;
    font-size: 11.5px;
    line-height: 16px;
    color: var(--faint);
  }

  .feed-card.selected .feed-sub {
    color: var(--muted);
  }

  .feed-status {
    font-weight: 500;
  }

  .feed-status.tone-warning {
    color: var(--warning-ink);
  }

  .feed-status.tone-accent {
    color: var(--sky-ink);
  }

  .feed-status.tone-neutral {
    color: var(--muted);
  }

  .feed-status.tone-success {
    color: var(--success-ink);
  }

  .feed-status.tone-danger {
    color: var(--danger);
  }

  .sep {
    opacity: 0.6;
  }

  .chev {
    color: var(--faint);
    opacity: 0;
    transition:
      opacity 140ms ease,
      transform 140ms ease;
  }

  .feed-card:hover .chev {
    opacity: 0.8;
  }

  .feed-card.selected .chev {
    opacity: 1;
    color: var(--accent-bright);
  }
</style>
