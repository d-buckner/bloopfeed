<script lang="ts">
  import { goto, invalidateAll } from '$app/navigation';
  import {
    createPrivateLink,
    deleteFeed,
    processEpisode,
    refreshFeed
  } from '$lib/apiClient';
  import {
    episodeFilterCounts,
    episodeRows,
    filterEpisodes,
    playlistFor,
    type EpisodeFilter
  } from '$lib/episodes';
  import { formatDuration, formatShortDate, relativeDate } from '$lib/format';
  import { feedStats, shortFeedUrl } from '$lib/feeds';
  import { feedPalette } from '$lib/palette';
  import { player } from '$lib/player.svelte';
  import { toast } from '$lib/toast.svelte';
  import type { EpisodeView, FeedSummary } from '$lib/types';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let {
    feed,
    episodes,
    now
  }: { feed: FeedSummary; episodes: EpisodeView[]; now: number } = $props();

  type FeedAction = 'refresh' | 'token' | 'delete';
  type Pending =
    | { kind: 'idle' }
    | { kind: 'feed'; action: FeedAction }
    | { kind: 'episode'; episodeId: number };

  let pending = $state<Pending>({ kind: 'idle' });
  let error = $state<string | null>(null);
  let privateUrl = $state<string | null>(null);
  let filter = $state<EpisodeFilter>('all');
  let descExpanded = $state(false);
  let longDescription = $derived((feed.description?.length ?? 0) > 170);

  let palette = $derived(feedPalette(feed.uuid));
  let stats = $derived(feedStats(feed, episodes));
  let counts = $derived(episodeFilterCounts(episodes));
  let rows = $derived(episodeRows(filterEpisodes(episodes, filter)));
  let tracks = $derived(playlistFor(feed, episodes));
  let shortUrl = $derived(shortFeedUrl(feed.feed_url));

  let feedAction = $derived(pending.kind === 'feed' ? pending.action : null);
  let feedBusy = $derived(pending.kind !== 'idle');

  function episodeBusy(episodeId: number): boolean {
    return pending.kind === 'episode' && pending.episodeId === episodeId;
  }

  async function runFeedAction(action: FeedAction, task: () => Promise<void>) {
    pending = { kind: 'feed', action };
    error = null;
    try {
      await task();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not reach the server.';
    } finally {
      pending = { kind: 'idle' };
    }
  }

  async function runEpisodeAction(episodeId: number, task: () => Promise<void>) {
    pending = { kind: 'episode', episodeId };
    error = null;
    try {
      await task();
      await invalidateAll();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not reach the server.';
    } finally {
      pending = { kind: 'idle' };
    }
  }

  async function copyFeedUrl() {
    try {
      await navigator.clipboard.writeText(feed.feed_url);
      toast('Ad-free RSS URL copied — paste it into your podcast app');
    } catch {
      error = 'Could not copy the RSS URL.';
    }
  }

  async function copyPrivateUrl() {
    if (!privateUrl) return;
    try {
      await navigator.clipboard.writeText(privateUrl);
      toast('Private RSS URL copied');
    } catch {
      error = 'Could not copy the private feed URL.';
    }
  }

  function onRefresh() {
    void runFeedAction('refresh', async () => {
      await refreshFeed(feed.id);
      toast('Feed refreshed');
      await invalidateAll();
    });
  }

  function onPrivateLink() {
    void runFeedAction('token', async () => {
      privateUrl = await createPrivateLink(feed.id);
      toast('Private feed link created');
    });
  }

  function onDelete() {
    if (!confirm(`Delete "${feed.title}" and its episodes?`)) return;
    void runFeedAction('delete', async () => {
      await deleteFeed(feed.id);
      await goto('/');
    });
  }

  function onProcess(episode: EpisodeView) {
    void runEpisodeAction(episode.id, async () => {
      await processEpisode(episode.id);
      toast(episode.status === 'ready' ? 'Episode queued to clean again' : 'Episode added to the queue');
    });
  }

  function playEpisode(episodeId: number) {
    const index = tracks.findIndex((track) => track.episodeId === episodeId);
    if (index >= 0) player.play(tracks, index);
  }
</script>

<div class="detail-inner">
  <div class="detail-topbar">
    <a class="btn btn-ghost btn-compact back-btn" href="/">
      <Icon name="back" /> Library
    </a>
    <span class="crumb">Library / <strong>{feed.title}</strong></span>
    <button
      class="feed-pill"
      type="button"
      onclick={copyFeedUrl}
      title={`Copy ad-free RSS feed: ${feed.feed_url}`}
      aria-label="Copy ad-free RSS feed"
    >
      <Icon name="rss" />
      <code class="feed-pill-url mono">{shortUrl}</code>
      <Icon name="copy" />
    </button>
    <span class="sync-note" title={`Last changed ${new Date(feed.last_changed_at).toLocaleString()}`}>
      <span class="live-dot"></span> Synced {relativeDate(feed.last_changed_at, new Date(now))}
    </span>
  </div>

  {#if error}
    <p class="alert alert-error" role="alert">{error}</p>
  {/if}

  <section
    class="hero card"
    style={`--a:${palette.a};--b:${palette.b};--c:${palette.c}`}
    aria-label="Podcast"
  >
    <div class="hero-glow" aria-hidden="true"></div>
    <div class="hero-main">
      <FeedArt seed={feed.uuid} imageUrl={feed.image_url} size="xl" />
      <div class="hero-copy">
        <div class="eyebrow">
          Podcast · {feed.episode_count
            ? `${feed.episode_count} episodes`
            : 'Syncing episodes'}
        </div>
        <h1>{feed.title}</h1>
        <div class="hero-author">{feed.author ?? feed.rss_url}</div>
        {#if feed.description}
          <p class={descExpanded ? 'hero-desc expanded' : 'hero-desc'}>{feed.description}</p>
          {#if longDescription}
            <button
              class="desc-toggle"
              type="button"
              aria-expanded={descExpanded}
              onclick={() => (descExpanded = !descExpanded)}
            >
              {descExpanded ? 'Show less' : 'Show more'}
            </button>
          {/if}
        {/if}
        <div class="hero-actions">
          <button class="btn btn-primary" type="button" onclick={copyFeedUrl}>
            <Icon name="copy" /> Copy RSS feed
          </button>
          <button class="btn" type="button" onclick={onRefresh} disabled={feedBusy}>
            <Icon name="refresh" /> {feedAction === 'refresh' ? 'Refreshing…' : 'Refresh'}
          </button>
          <button class="btn btn-ghost" type="button" onclick={onPrivateLink} disabled={feedBusy}>
            <Icon name="shield" /> {feedAction === 'token' ? 'Creating…' : 'Private feed link'}
          </button>
          <button
            class="btn btn-ghost delete-btn"
            type="button"
            onclick={onDelete}
            disabled={feedBusy}
          >
            {feedAction === 'delete' ? 'Deleting…' : 'Delete feed'}
          </button>
        </div>
        <p class="hero-hint">
          <Icon name="rss" /> Copy the feed URL, then paste it into your podcast app to listen ad-free.
        </p>
      </div>
    </div>
  </section>

  {#if privateUrl}
    <div class="rss-row card">
      <div class="rss-url">
        <span class="eyebrow">Private RSS URL (shown once)</span>
        <span class="mono rss-url-value">{privateUrl}</span>
      </div>
      <button class="btn btn-compact" type="button" onclick={copyPrivateUrl}>
        Copy private URL
      </button>
    </div>
  {/if}

  <section class="stats" aria-label="Stats">
    <div class="stat card">
      <div class="stat-label">Episodes cleaned</div>
      <div class="stat-value mono">
        {stats.readyLabel}<span class="stat-sub">{stats.readySubLabel}</span>
      </div>
      <div class="stat-foot"><Icon name="check" /> {stats.readyFootnote}</div>
    </div>
    <div class="stat card">
      <div class="stat-label">Ads removed</div>
      <div class="stat-value mono">{stats.adsRemoved}</div>
      <div class="stat-foot"><Icon name="scissors" /> {stats.adsFootnote}</div>
    </div>
    <div class="stat card">
      <div class="stat-label">Time saved</div>
      <div class="stat-value mono">{stats.timeSaved}</div>
      <div class="stat-foot"><Icon name="clock" /> {stats.timeSavedFootnote}</div>
    </div>
  </section>

  <section class="episodes card" aria-label="Episodes">
    <div class="ep-head">
      <div>
        <h2>Episodes</h2>
        <p class="muted">
          Preview clean audio here. New episodes are transcribed and cleaned automatically.
        </p>
      </div>
      <div class="segmented" role="tablist" aria-label="Filter episodes">
        <button
          class={filter === 'all' ? 'active' : ''}
          type="button"
          role="tab"
          aria-selected={filter === 'all'}
          onclick={() => (filter = 'all')}
        >
          All<span class="seg-count">{counts.all}</span>
        </button>
        <button
          class={filter === 'cleaned' ? 'active' : ''}
          type="button"
          role="tab"
          aria-selected={filter === 'cleaned'}
          onclick={() => (filter = 'cleaned')}
        >
          Ads removed<span class="seg-count">{counts.cleaned}</span>
        </button>
        <button
          class={filter === 'attention' ? 'active' : ''}
          type="button"
          role="tab"
          aria-selected={filter === 'attention'}
          onclick={() => (filter = 'attention')}
        >
          To add<span class="seg-count">{counts.attention}</span>
        </button>
      </div>
    </div>

    {#if rows.length === 0}
      <div class="ep-empty">
        <strong>{episodes.length ? 'Nothing in this view' : 'Syncing episodes…'}</strong>
        {episodes.length
          ? 'Try another filter.'
          : 'The worker will transcribe and clean new episodes automatically.'}
      </div>
    {:else}
      <div class="ep-list">
        {#each rows as row (row.episode.id)}
          <article class="episode">
            <button
              class="ep-play"
              type="button"
              aria-label={`Preview clean audio: ${row.episode.title}`}
              title={row.playable ? 'Preview clean audio' : 'Audio is not ready yet'}
              onclick={() => playEpisode(row.episode.id)}
              disabled={!row.playable}
            >
              <Icon name="play" />
            </button>
            <div class="ep-body">
              <div class="ep-title-row">
                <h3 class="ep-title">{row.episode.title}</h3>
                <div class="ep-row-actions">
                  {#if row.status.label}
                    <span class="chip" data-tone={row.status.tone}>{row.status.label}</span>
                  {/if}
                  {#if row.action.label}
                    <button
                      class="btn {row.action.primary ? 'btn-primary' : ''} btn-compact"
                      type="button"
                      aria-label={`${row.action.label} ${row.episode.title}`}
                      onclick={() => onProcess(row.episode)}
                      disabled={row.action.disabled || episodeBusy(row.episode.id)}
                    >
                      {row.action.label}
                    </button>
                  {/if}
                </div>
              </div>
              <div class="ep-meta">
                <span class="mono">{formatShortDate(row.episode.release_date)}</span>
                <span class="sep">·</span>
                <span class="mono">{formatDuration(row.episode.duration_secs)}</span>
              </div>
              {#if row.summary.text}
                <div class="ep-summary tone-{row.summary.tone}">
                  <Icon name={row.summary.icon} /> {row.summary.text}
                </div>
              {/if}
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .detail-inner {
    max-width: 960px;
    margin: 0 auto;
    padding: 16px 30px 40px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .detail-topbar {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
  }

  .crumb {
    font-size: 12.5px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .crumb strong {
    color: var(--muted);
    font-weight: 600;
  }

  .back-btn {
    display: none;
  }

  .feed-pill {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    max-width: min(48vw, 380px);
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline-strong);
    background: var(--surface-muted);
    color: var(--muted);
    cursor: pointer;
    transition:
      border-color 120ms ease,
      color 120ms ease,
      background-color 120ms ease;
  }

  .feed-pill:hover {
    border-color: var(--accent);
    color: var(--ink);
  }

  .feed-pill:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .feed-pill :global(.icon) {
    width: 13px;
    height: 13px;
  }

  .feed-pill :global(.icon:first-child) {
    color: var(--accent-bright);
  }

  .feed-pill-url {
    font-size: 11px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sync-note {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--faint);
    white-space: nowrap;
  }

  .sync-note .live-dot {
    width: 6px;
    height: 6px;
    box-shadow: none;
  }

  .hero {
    position: relative;
    overflow: hidden;
    padding: 20px;
  }

  .hero-glow {
    position: absolute;
    width: 460px;
    height: 460px;
    right: -110px;
    top: -230px;
    border-radius: 50%;
    background: radial-gradient(circle, var(--a), transparent 66%);
    opacity: 0.24;
    filter: blur(18px);
    pointer-events: none;
  }

  .hero-glow::after {
    content: '';
    position: absolute;
    inset: 0;
    left: -460px;
    top: 140px;
    border-radius: 50%;
    background: radial-gradient(circle, var(--b), transparent 66%);
    opacity: 0.5;
  }

  .hero-main {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 20px;
  }

  .hero-copy {
    min-width: 0;
    flex: 1;
  }

  .hero h1 {
    font-size: 28px;
    line-height: 34px;
    font-weight: 600;
    letter-spacing: -0.03em;
    margin-top: 4px;
  }

  .hero-author {
    margin-top: 2px;
    font-size: 13px;
    color: var(--accent-bright);
    font-weight: 500;
  }

  .hero-desc {
    margin: 8px 0 0;
    max-width: 64ch;
    color: var(--muted);
    font-size: 13px;
    line-height: 20px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .hero-desc.expanded {
    display: block;
    -webkit-line-clamp: unset;
    line-clamp: unset;
    overflow: visible;
  }

  .desc-toggle {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    margin-top: 4px;
    color: var(--accent-bright);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }

  .desc-toggle:hover {
    text-decoration: underline;
  }

  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 13px;
  }

  .delete-btn {
    color: var(--danger);
  }

  .hero-hint {
    margin-top: 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .hero-hint :global(.icon) {
    width: 13px;
    height: 13px;
    color: var(--accent-bright);
    flex: none;
  }

  .rss-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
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
    font-size: 12px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .stat {
    padding: 10px 14px;
    animation-delay: 40ms;
  }

  .stat-label {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--faint);
  }

  .stat-value {
    margin-top: 3px;
    font-size: 19px;
    line-height: 24px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .stat-sub {
    font-size: 12px;
    color: var(--faint);
    font-weight: 400;
    letter-spacing: 0;
  }

  .stat-foot {
    margin-top: 2px;
    font-size: 11px;
    color: var(--muted);
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .stat-foot :global(.icon) {
    width: 13px;
    height: 13px;
    color: var(--success-ink);
  }

  .episodes {
    padding: 4px 18px 8px;
    animation-delay: 80ms;
  }

  .ep-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
    padding: 16px 4px 12px 2px;
  }

  .ep-head h2 {
    font-size: 17px;
    line-height: 24px;
    font-weight: 600;
    letter-spacing: -0.015em;
  }

  .ep-head p {
    font-size: 12px;
    margin-top: 2px;
  }

  .segmented {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 8px;
    background: var(--surface-muted);
    border: 1px solid var(--hairline);
  }

  .segmented button {
    appearance: none;
    border: none;
    background: transparent;
    color: var(--muted);
    height: 26px;
    padding: 0 10px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color 120ms ease,
      color 120ms ease;
  }

  .segmented button:hover {
    color: var(--ink);
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.22),
      inset 0 0 0 1px var(--hairline);
  }

  .seg-count {
    font-family: var(--font-mono);
    font-size: 10px;
    color: var(--faint);
    margin-left: 3px;
  }

  .ep-empty {
    padding: 26px 8px 22px;
    text-align: center;
    color: var(--muted);
    font-size: 12.5px;
    border-top: 1px solid var(--hairline);
  }

  .ep-empty strong {
    display: block;
    color: var(--ink);
    font-size: 13.5px;
    margin-bottom: 3px;
  }

  .episode {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 15px 4px 15px 2px;
    border-top: 1px solid var(--hairline);
  }

  .ep-play {
    flex: 0 0 36px;
    width: 36px;
    height: 36px;
    margin-top: 1px;
    border-radius: 50%;
    border: 1px solid var(--hairline-strong);
    background: var(--surface-muted);
    color: var(--ink);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition:
      background-color 140ms ease,
      border-color 140ms ease,
      color 140ms ease,
      transform 140ms ease;
  }

  .ep-play :global(.icon) {
    width: 14px;
    height: 14px;
    margin-left: 1px;
  }

  .ep-play:hover:not(:disabled) {
    background: var(--accent);
    border-color: var(--accent);
    color: #fff;
    transform: scale(1.06);
  }

  .ep-play:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .ep-play:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .ep-body {
    flex: 1;
    min-width: 0;
  }

  .ep-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .ep-title {
    flex: 1;
    min-width: 0;
    font-size: 14.5px;
    line-height: 21px;
    font-weight: 600;
    letter-spacing: -0.012em;
  }

  .ep-row-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }

  .episode:hover .ep-title {
    color: var(--accent-bright);
  }

  .ep-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 3px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .ep-summary {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-top: 7px;
    font-size: 12px;
    line-height: 17px;
  }

  .ep-summary :global(.icon) {
    width: 13px;
    height: 13px;
  }

  .ep-summary.tone-success {
    color: var(--success-ink);
  }

  .ep-summary.tone-accent {
    color: var(--sky-ink);
  }

  .ep-summary.tone-danger {
    color: var(--danger);
  }

  .ep-summary.tone-neutral {
    color: var(--muted);
  }

  .ep-summary.tone-warning {
    color: var(--warning-ink);
  }

  @media (max-width: 1023px) {
    .back-btn {
      display: inline-flex;
    }

    .detail-inner {
      padding: 14px 16px 32px;
    }

    .hero {
      padding: 18px;
    }

    .hero-main {
      flex-direction: column;
      gap: 16px;
    }

    .hero h1 {
      font-size: 26px;
      line-height: 32px;
    }

    .stats {
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 8px;
    }

    .stat {
      padding: 12px;
    }

    .episodes {
      padding: 4px 12px 6px;
    }

    .episode {
      flex-wrap: wrap;
      gap: 10px;
    }

    .ep-title-row {
      flex-wrap: wrap;
      gap: 8px;
    }

    .ep-row-actions {
      width: 100%;
      justify-content: flex-start;
    }
  }

  @media (max-width: 720px) {
    .sync-note {
      display: none;
    }

    .feed-pill-url {
      display: none;
    }

    .feed-pill {
      max-width: none;
    }

    .stats {
      grid-template-columns: 1fr;
    }

    .hero-actions .btn {
      flex: 1 1 auto;
    }
  }

  @media (pointer: coarse) {
    .ep-play {
      width: 44px;
      height: 44px;
      flex-basis: 44px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ep-play:hover:not(:disabled) {
      transform: none;
    }
  }
</style>
