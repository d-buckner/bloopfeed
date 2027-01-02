<script lang="ts">
  import { dateText, durationText } from '$lib/discover';
  import type { CatalogEpisode } from '$lib/types';

  let {
    episodes,
    loading,
    error
  }: {
    episodes: CatalogEpisode[];
    loading: boolean;
    error: string | null;
  } = $props();
</script>

{#if loading}
  <div class="discover-empty">Loading episodes…</div>
{:else if error}
  <div class="discover-empty">{error}</div>
{:else if episodes.length === 0}
  <div class="discover-empty">No episodes found in this feed.</div>
{:else}
  <div class="episode-list">
    {#each episodes as episode, index (`${episode.title}-${index}`)}
      <article class="episode-row">
        <div class="episode-body">
          <h3>{episode.title}</h3>
          <div class="episode-meta mono">
            {#if dateText(episode.release_date)}{dateText(episode.release_date)}{/if}
            {#if dateText(episode.release_date) && durationText(episode.duration_secs)} · {/if}
            {#if durationText(episode.duration_secs)}{durationText(episode.duration_secs)}{/if}
          </div>
        </div>
      </article>
    {/each}
  </div>
{/if}

<style>
  .episode-list {
    border: 1px solid var(--hairline);
    border-radius: var(--radius-card);
    background: var(--surface);
    box-shadow: var(--shadow-card);
    padding: 4px 16px;
  }

  .episode-row {
    padding: 12px 2px;
    border-top: 1px solid var(--hairline);
  }

  .episode-row:first-child {
    border-top: none;
  }

  .episode-body h3 {
    font-size: 13.5px;
    line-height: 19px;
    font-weight: 600;
    margin: 0;
  }

  .episode-meta {
    font-size: 11.5px;
    color: var(--faint);
    margin-top: 2px;
  }

  .discover-empty {
    padding: 30px 16px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }
</style>
