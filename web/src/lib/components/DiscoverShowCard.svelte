<script lang="ts">
  import { episodeCountText } from '$lib/discover';
  import type { PodcastSearchResult } from '$lib/types';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let {
    item,
    inLibrary,
    onopen,
    onadd
  }: {
    item: PodcastSearchResult;
    inLibrary: boolean;
    onopen: () => void;
    onadd: () => void;
  } = $props();
</script>

<article class="show-card">
  <button
    class="show-card-main"
    type="button"
    aria-label={`Open ${item.title}`}
    onclick={onopen}
  >
    <div class="show-art">
      <FeedArt seed={item.id} imageUrl={item.image_url} />
    </div>
    <div class="show-card-title">{item.title}</div>
    <div class="show-card-sub">{item.author}</div>
    <div class="show-card-category">{item.category ?? ''}</div>
  </button>
  <div class="show-card-foot">
    <span class="show-card-ep mono">{episodeCountText(item.episode_count)}</span>
    {#if inLibrary}
      <span class="chip" data-tone="success"><Icon name="check" /> In library</span>
    {:else}
      <button
        class="btn btn-primary btn-compact"
        type="button"
        aria-label={`Add ${item.title} to library`}
        onclick={onadd}
      >
        <Icon name="plus" /> Add
      </button>
    {/if}
  </div>
</article>

<style>
  .show-card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    color: var(--ink);
  }

  .show-card-main {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    text-align: left;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .show-card-main:focus-visible {
    outline: none;
  }

  .show-art {
    margin-bottom: 6px;
  }

  .show-art :global(.art) {
    width: 100%;
    height: auto;
    aspect-ratio: 1 / 1;
    border-radius: 10px;
    transition: transform 140ms ease;
  }

  .show-art :global(.art svg) {
    width: 44%;
    height: 44%;
  }

  .show-card-main:hover :global(.art) {
    transform: translateY(-2px);
  }

  .show-card-main:focus-visible :global(.art) {
    box-shadow: var(--shadow-ring);
  }

  .show-card-title {
    font-size: 13.5px;
    line-height: 18px;
    font-weight: 600;
    letter-spacing: -0.01em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    min-height: 36px;
  }

  .show-card-sub {
    font-size: 11.5px;
    line-height: 16px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .show-card-category {
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 1px;
  }

  .show-card-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-top: 6px;
    min-height: 28px;
  }

  .show-card-ep {
    font-size: 11px;
    color: var(--faint);
    white-space: nowrap;
  }

  .show-card :global(.chip) {
    height: 24px;
    padding: 0 7px;
    font-size: 11px;
  }

  .show-card :global(.btn.btn-compact) {
    height: 28px;
    padding: 0 8px;
    font-size: 11.5px;
    gap: 4px;
  }
</style>
