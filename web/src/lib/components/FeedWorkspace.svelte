<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { filterFeeds, totalReadyCount } from '$lib/feeds';
  import type { EpisodeView, FeedSummary } from '$lib/types';
  import FeedCard from './FeedCard.svelte';
  import FeedDetail from './FeedDetail.svelte';
  import Icon from './Icon.svelte';

  let {
    feeds,
    selectedFeed,
    episodes,
    now
  }: {
    feeds: FeedSummary[];
    selectedFeed: FeedSummary | null;
    episodes: EpisodeView[];
    now: number;
  } = $props();

  let query = $state('');

  let filteredFeeds = $derived(filterFeeds(feeds, query));
  let totalReady = $derived(totalReadyCount(feeds));
  let countLabel = $derived(
    query.trim() && feeds.length > 0
      ? `${filteredFeeds.length} of ${feeds.length} shows`
      : `${feeds.length} show${feeds.length === 1 ? '' : 's'}`
  );

  onMount(() => {
    if (feeds.length === 0 || selectedFeed !== null) return;
    if (window.matchMedia('(min-width: 1024px)').matches) {
      void goto(`/?feed=${feeds[0].id}`, { replaceState: true, noScroll: true, keepFocus: true });
    }
  });
</script>

<div class="workspace {selectedFeed !== null ? 'detail-open' : ''}">
  <aside class="sidebar" aria-label="Podcast library">
    <div class="sidebar-head">
      <div class="sidebar-title-row">
        <div>
          <div class="eyebrow">Library</div>
          <h1>Podcasts</h1>
        </div>
        <span class="count-pill mono">{countLabel}</span>
      </div>
      {#if feeds.length > 0}
        <a class="btn btn-primary discover-btn" href="/discover">
          <Icon name="plus" /> Add podcast
        </a>
      {/if}
      <div class="search-wrap">
        <span class="search-icon"><Icon name="search" /></span>
        <input
          class="input search-input"
          type="search"
          bind:value={query}
          placeholder="Search your library"
          autocomplete="off"
          aria-label="Search your library"
        />
      </div>
    </div>

    <div class="feed-list">
      {#if feeds.length === 0}
        <div class="onboarding">
          <h3>Add your first podcast</h3>
          <ol>
            <li>Find a show in Discover.</li>
            <li>We transcribe it and remove the ads for you.</li>
            <li>Copy your ad-free feed into your podcast app.</li>
          </ol>
          <a class="btn btn-primary" href="/discover">
            <Icon name="plus" /> Find a podcast
          </a>
        </div>
      {:else if filteredFeeds.length === 0}
        <div class="empty">No podcasts match your search.</div>
      {:else}
        {#each filteredFeeds as feed (feed.id)}
          <FeedCard {feed} {now} selected={selectedFeed?.id === feed.id} />
        {/each}
      {/if}
    </div>

    <div class="sidebar-foot">
      <span><strong class="mono">{totalReady}</strong> episodes cleaned</span>
      <span class="sep">·</span>
      <span><strong class="mono">{feeds.length}</strong> show{feeds.length === 1 ? '' : 's'}</span>
    </div>
  </aside>

  <section class="detail" aria-label="Selected feed" aria-live="polite">
    {#if selectedFeed}
      {#key selectedFeed.id}
        <FeedDetail feed={selectedFeed} {episodes} {now} />
      {/key}
    {:else if feeds.length === 0}
      <div class="empty-detail">
        <h2>No podcasts yet</h2>
        <p class="muted">Find a show in Discover to see its episodes and RSS URL here.</p>
      </div>
    {:else}
      <div class="empty-detail">
        <h2>Select a podcast</h2>
        <p class="muted">Choose a show from the library to see its episodes and RSS URL.</p>
      </div>
    {/if}
  </section>
</div>


<style>
  .workspace {
    height: 100%;
    display: flex;
  }

  .sidebar {
    width: 374px;
    flex: 0 0 374px;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--hairline);
    background: var(--surface);
    background: color-mix(in srgb, var(--surface) 58%, transparent);
    backdrop-filter: blur(16px);
  }

  .sidebar-head {
    padding: 20px 16px 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sidebar-title-row {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    padding: 0 2px;
  }

  .sidebar-title-row h1 {
    font-size: 24px;
    line-height: 30px;
    font-weight: 600;
    letter-spacing: -0.025em;
    margin-top: 2px;
  }

  .count-pill {
    font-size: 11px;
    color: var(--muted);
    padding: 3px 8px;
    border-radius: 999px;
    border: 1px solid var(--hairline);
    background: var(--surface-muted);
    margin-bottom: 3px;
    white-space: nowrap;
  }

  .discover-btn {
    width: 100%;
    height: 38px;
  }

  .search-wrap {
    position: relative;
  }

  .search-icon {
    position: absolute;
    left: 11px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--faint);
    pointer-events: none;
    display: grid;
    place-items: center;
  }

  .search-input {
    padding-left: 34px;
  }

  .search-input::-webkit-search-cancel-button {
    filter: invert(0.6);
  }

  .feed-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .empty {
    padding: 28px 18px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }

  .onboarding {
    margin: 10px 6px;
    padding: 16px;
    border-radius: 10px;
    border: 1px solid var(--hairline);
    background: var(--surface-muted);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .onboarding h3 {
    font-size: 14px;
    font-weight: 600;
  }

  .onboarding ol {
    margin: 0;
    padding: 0 0 0 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .onboarding .btn {
    margin-top: 4px;
  }

  .sidebar-foot {
    flex: none;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 11px 18px;
    border-top: 1px solid var(--hairline);
    font-size: 11.5px;
    color: var(--muted);
    background: var(--surface);
    background: color-mix(in srgb, var(--surface) 55%, transparent);
  }

  .sidebar-foot strong {
    color: var(--ink);
    font-weight: 600;
  }

  .sep {
    opacity: 0.6;
  }

  .detail {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .empty-detail {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 4px;
    padding: 24px;
  }

  .empty-detail h2 {
    font-size: 18px;
    font-weight: 600;
  }

  .empty-detail p {
    margin: 0;
  }

  @media (max-width: 1023px) {
    .sidebar {
      width: 100%;
      flex-basis: 100%;
      border-right: none;
    }

    .workspace .detail {
      display: none;
    }

    .workspace.detail-open .sidebar {
      display: none;
    }

    .workspace.detail-open .detail {
      display: block;
      width: 100%;
    }
  }
</style>
