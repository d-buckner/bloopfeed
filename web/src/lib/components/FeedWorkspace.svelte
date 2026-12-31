<script lang="ts">
  import type { EpisodeView, FeedSummary } from '$lib/types';
  import AddFeedForm from './AddFeedForm.svelte';
  import FeedCard from './FeedCard.svelte';
  import FeedDetail from './FeedDetail.svelte';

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
</script>

<div class="workspace {selectedFeed !== null ? 'has-selection' : ''}">
  <aside class="feed-pane" aria-label="Feeds">
    <div class="pane-heading">
      <h1>Feeds</h1>
    </div>
    <AddFeedForm />
    <div class="feed-list">
      {#if feeds.length === 0}
        <p class="empty-note muted">No feeds yet. Add a podcast RSS URL to start.</p>
      {:else}
        {#each feeds as feed (feed.id)}
          <FeedCard {feed} {now} selected={selectedFeed?.id === feed.id} />
        {/each}
      {/if}
    </div>
  </aside>

  <section class="detail-pane" aria-label="Selected feed">
    {#if selectedFeed}
      <a class="back-link btn btn-compact btn-ghost" href="/">← Back to feeds</a>
      <FeedDetail feed={selectedFeed} {episodes} {now} />
    {:else}
      <div class="empty-detail">
        <h2>Select a feed</h2>
        <p class="muted">Choose a feed from the list to see its episodes and RSS URL.</p>
      </div>
    {/if}
  </section>
</div>

<style>
  .workspace {
    height: 100%;
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
  }

  .feed-pane {
    min-height: 0;
    overflow-y: auto;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-right: 1px solid var(--hairline);
    background: var(--canvas);
  }

  .pane-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .feed-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .empty-note {
    margin: 4px 0 0;
  }

  .detail-pane {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: 20px 24px;
  }

  .back-link {
    display: none;
  }

  .empty-detail {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 4px;
  }

  .empty-detail p {
    margin: 0;
  }

  @media (max-width: 1023px) {
    .workspace {
      display: block;
    }

    .feed-pane {
      border-right: none;
      min-height: 100%;
    }

    .workspace.has-selection .feed-pane,
    .workspace:not(.has-selection) .detail-pane {
      display: none;
    }

    .detail-pane {
      height: 100%;
      padding: 16px;
    }

    .back-link {
      display: inline-flex;
      margin-bottom: 12px;
    }
  }
</style>
