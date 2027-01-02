<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { goto, invalidateAll } from '$app/navigation';
  import { addFeed, searchPodcasts } from '$lib/apiClient';
  import {
    backfillArg,
    backfillOptionsFor,
    confirmLabelFor,
    outcomeMessage,
    outcomeToast
  } from '$lib/backfill';
  import { isFeedInLibrary } from '$lib/feeds';
  import { toast } from '$lib/toast.svelte';
  import type { FeedSummary, PodcastSearchResult } from '$lib/types';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let {
    open,
    onclose,
    feeds,
    initialCatalogItem = null
  }: {
    open: boolean;
    onclose: () => void;
    feeds: FeedSummary[];
    initialCatalogItem?: PodcastSearchResult | null;
  } = $props();

  type SearchState =
    | { kind: 'loading' }
    | { kind: 'ready'; results: PodcastSearchResult[]; query: string }
    | { kind: 'error'; message: string };

  type PendingAdd =
    | { kind: 'catalog'; item: PodcastSearchResult }
    | { kind: 'rss'; url: string; title: string };

  interface AddedResult {
    id: string;
    title: string;
    feedId: number;
    message: string;
  }

  let query = $state('');
  let search = $state<SearchState>({ kind: 'loading' });
  let adding = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let added = $state<AddedResult | null>(null);
  let showRss = $state(false);
  let rssUrl = $state('');
  let pending = $state<PendingAdd | null>(null);
  let backfillChoice = $state('0');
  let searchInput = $state<HTMLInputElement | null>(null);
  let rssInput = $state<HTMLInputElement | null>(null);

  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let requestSeq = 0;

  let pendingTitle = $derived(
    pending?.kind === 'catalog' ? pending.item.title : pending?.title ?? ''
  );
  let pendingAuthor = $derived(
    pending?.kind === 'catalog' ? pending.item.author : pending ? 'RSS feed' : ''
  );
  let pendingCount = $derived(
    pending?.kind === 'catalog' ? pending.item.episode_count : null
  );
  let backfillOptions = $derived(backfillOptionsFor(pendingCount));
  let confirmLabel = $derived(confirmLabelFor(backfillChoice, pendingCount));

  function openBackfill(payload: PendingAdd) {
    pending = payload;
    backfillChoice = '0';
    notice = null;
  }

  function closeBackfill() {
    pending = null;
  }

  async function confirmAdd() {
    if (!pending || adding !== null) return;
    const payload = pending;
    const choice = backfillChoice;
    if (payload.kind === 'catalog') {
      const { item } = payload;
      await addSelected(item.feed_url, item.id, item.title, item.episode_count, choice);
      return;
    }
    await addSelected(payload.url, `rss-${payload.url}`, payload.title, null, choice);
  }

  async function addSelected(
    url: string,
    id: string,
    title: string,
    count: number | null,
    choice: string
  ) {
    adding = id;
    notice = null;
    try {
      const feed = await addFeed(url, backfillArg(choice));
      added = { id, title, feedId: feed.id, message: outcomeMessage(choice, count) };
      pending = null;
      toast(outcomeToast(title, choice, count));
      await invalidateAll();
    } catch (cause) {
      notice = cause instanceof Error ? cause.message : 'Could not add the feed.';
    } finally {
      adding = null;
    }
  }

  function chooseFromCatalog(item: PodcastSearchResult) {
    if (adding !== null) return;
    notice = null;
    openBackfill({ kind: 'catalog', item });
  }

  async function openAddedFeed() {
    if (!added) return;
    const feedId = added.feedId;
    onclose();
    await goto(`/?feed=${feedId}`);
  }

  async function loadSearch(term: string) {
    const seq = ++requestSeq;
    search = { kind: 'loading' };
    try {
      const results = await searchPodcasts(term);
      if (seq !== requestSeq) return;
      search = { kind: 'ready', results, query: term.trim() };
    } catch (cause) {
      if (seq !== requestSeq) return;
      search = {
        kind: 'error',
        message: cause instanceof Error ? cause.message : 'Could not search podcasts.'
      };
    }
  }

  function onQueryInput() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void loadSearch(query);
    }, 250);
  }

  $effect(() => {
    if (open) {
      query = '';
      added = null;
      showRss = false;
      rssUrl = '';
      notice = null;
      pending = null;
      backfillChoice = '0';
      adding = null;
      if (initialCatalogItem) {
        openBackfill({ kind: 'catalog', item: initialCatalogItem });
      } else {
        void loadSearch('');
        void tick().then(() => searchInput?.focus());
      }
    } else {
      if (debounceTimer) clearTimeout(debounceTimer);
      requestSeq += 1;
    }
  });

  function inLibrary(item: PodcastSearchResult): boolean {
    return isFeedInLibrary(feeds, item.feed_url) || added?.id === item.id;
  }

  function submitRss(event: SubmitEvent) {
    event.preventDefault();
    const url = rssUrl.trim();
    if (!url || adding !== null) return;
    notice = null;
    let host = 'RSS feed';
    try {
      host = new URL(url).hostname.replace(/^www\./, '');
    } catch {
      host = 'RSS feed';
    }
    rssUrl = '';
    showRss = false;
    openBackfill({ kind: 'rss', url, title: host });
  }

  let metaLabel = $derived.by(() => {
    if (search.kind === 'loading') return query.trim() ? 'Searching…' : 'Trending now';
    if (search.kind === 'error') return 'Search failed';
    if (search.query) {
      const count = search.results.length;
      return `${count} result${count === 1 ? '' : 's'}`;
    }
    return 'Trending now';
  });
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Escape' && open) onclose();
  }}
/>

{#if open}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(event) => {
      if (event.target === event.currentTarget) onclose();
    }}
  >
    <div
      class="modal card"
      role="dialog"
      aria-modal="true"
      aria-labelledby={pending ? 'backfillTitle' : 'discoverTitle'}
    >
      {#if pending}
        <div class="modal-head">
          <div>
            <div class="eyebrow">Almost there</div>
            <h2 id="backfillTitle">Clean past episodes too?</h2>
            <p class="muted">
              By default, new episodes are cleaned automatically. Pick how many past episodes to clean now.
            </p>
          </div>
          <button class="icon-btn" type="button" aria-label="Close" onclick={onclose}>
            <Icon name="x" />
          </button>
        </div>

        <div class="pick-podcast">
          <div class="discover-art">
            {#if pending.kind === 'catalog'}
              <FeedArt seed={pending.item.id} imageUrl={pending.item.image_url} />
            {:else}
              <FeedArt seed={pending.title} imageUrl={null} />
            {/if}
          </div>
          <div class="discover-info">
            <div class="discover-title">{pendingTitle}</div>
            <div class="discover-author">{pendingAuthor}</div>
          </div>
          {#if pendingCount !== null}
            <span class="chip" data-tone="neutral">
              <span class="mono">{pendingCount} episode{pendingCount === 1 ? '' : 's'}</span>
            </span>
          {/if}
        </div>

        {#if notice}
          <p class="alert alert-error" role="alert">{notice}</p>
        {/if}

        <div class="backfill-options" role="radiogroup" aria-label="Past episodes to clean">
          {#each backfillOptions as option (option.value)}
            <button
              class="pick-card"
              type="button"
              role="radio"
              aria-checked={backfillChoice === option.value}
              onclick={() => (backfillChoice = option.value)}
            >
              <span class="radio-dot" aria-hidden="true"></span>
              <span class="pick-copy">
                <span class="pick-title">{option.title}</span>
                <span class="pick-sub">{option.sub}</span>
              </span>
            </button>
          {/each}
        </div>

        <p class="pick-hint">
          <Icon name="info" /> You can clean any past episode later from the feed's episode list.
        </p>

        <div class="backfill-foot">
          <button class="btn" type="button" onclick={closeBackfill} disabled={adding !== null}>
            Back
          </button>
          <button
            class="btn btn-primary"
            type="button"
            onclick={confirmAdd}
            disabled={adding !== null}
          >
            {adding !== null ? 'Adding…' : confirmLabel}
          </button>
        </div>
      {:else}
        <div class="modal-head">
          <div>
            <div class="eyebrow">Discover</div>
            <h2 id="discoverTitle">Add a podcast</h2>
            <p class="muted">Search by show name, author, or topic. No RSS URL needed.</p>
          </div>
          <button class="icon-btn" type="button" aria-label="Close" onclick={onclose}>
            <Icon name="x" />
          </button>
        </div>

        <div class="search-wrap modal-search">
          <span class="search-icon"><Icon name="search" /></span>
          <input
            bind:this={searchInput}
            class="input search-input"
            type="search"
            bind:value={query}
            oninput={onQueryInput}
            placeholder="Search podcasts…"
            autocomplete="off"
            aria-label="Search podcasts to add"
          />
        </div>

        <div class="discover-meta">
          <span class="mono">{metaLabel}</span>
          <span>Apple Podcasts catalog</span>
        </div>

        {#if notice}
          <p class="alert alert-error" role="alert">{notice}</p>
        {/if}

        <div class="discover-list">
          {#if search.kind === 'loading'}
            <div class="discover-empty">Loading podcasts…</div>
          {:else if search.kind === 'error'}
            <div class="discover-empty">{search.message}</div>
          {:else if search.results.length === 0}
            <div class="discover-empty">
              No podcasts found for “{search.query}”. Try another title, author, or topic.
            </div>
          {:else}
            {#each search.results as item (item.id)}
              <div class="discover-row">
                <div class="discover-art">
                  <FeedArt seed={item.id} imageUrl={item.image_url} />
                </div>
                <div class="discover-info">
                  <div class="discover-title">{item.title}</div>
                  <div class="discover-author">{item.author}</div>
                  <div class="discover-tags">
                    {#if item.category}
                      <span>{item.category}</span>
                      {#if item.episode_count !== null}
                        <span class="sep">·</span>
                      {/if}
                    {/if}
                    {#if item.episode_count !== null}
                      <span class="mono">{item.episode_count} episodes</span>
                    {/if}
                  </div>
                </div>
                {#if inLibrary(item)}
                  <span class="chip" data-tone="success"><Icon name="check" /> In library</span>
                {:else}
                  <button
                    class="btn btn-primary btn-compact discover-add"
                    type="button"
                    onclick={() => chooseFromCatalog(item)}
                    disabled={adding !== null}
                  >
                    <Icon name="plus" />
                    {adding === item.id ? 'Adding…' : 'Add'}
                  </button>
                {/if}
              </div>
            {/each}
          {/if}
        </div>

        {#if added}
          <div class="discover-next">
            <span>
              <Icon name="check" /> <strong>{added.title}</strong> {added.message}
            </span>
            <button class="btn btn-compact" type="button" onclick={openAddedFeed}>
              Open feed <Icon name="chevron" />
            </button>
          </div>
        {/if}

        {#if showRss}
          <form class="add-form" onsubmit={submitRss}>
            <label class="sr-only" for="feed-rss-url">Podcast RSS URL</label>
            <input
              id="feed-rss-url"
              bind:this={rssInput}
              class="input"
              type="url"
              bind:value={rssUrl}
              placeholder="https://example.com/feed.xml"
              autocomplete="off"
              required
              disabled={adding !== null}
            />
            <button class="btn btn-primary" type="submit" disabled={adding !== null}>Next</button>
          </form>
        {/if}

        <div class="modal-foot muted">
          Can't find a show?
          <button
            class="link-btn"
            type="button"
            onclick={() => {
              showRss = !showRss;
              if (showRss) void tick().then(() => rssInput?.focus());
            }}
          >
            Add with an RSS URL
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    grid-template-columns: minmax(0, 620px);
    justify-content: center;
    place-items: start stretch;
    padding: 9vh 16px 24px;
    background: rgba(2, 6, 16, 0.66);
    backdrop-filter: blur(8px);
    overflow-y: auto;
    animation: fade 160ms ease both;
  }

  :global(html[data-theme='light']) .modal-backdrop {
    background: rgba(15, 23, 42, 0.38);
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  .modal {
    width: min(100%, 620px);
    max-width: 100%;
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    animation: pop 260ms cubic-bezier(0.2, 0.9, 0.25, 1.12) both;
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .modal-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }

  .modal-head h2 {
    font-size: 20px;
    line-height: 26px;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin-top: 2px;
  }

  .modal-head p {
    margin-top: 4px;
    font-size: 12.5px;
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

  .modal-search .input {
    height: 42px;
    font-size: 14px;
    padding-left: 34px;
  }

  .search-input::-webkit-search-cancel-button {
    filter: invert(0.6);
  }

  .discover-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 11.5px;
    color: var(--faint);
    padding: 0 2px;
  }

  .discover-meta .mono {
    color: var(--muted);
  }

  .discover-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: min(50vh, 430px);
    overflow-y: auto;
    margin: 0 -6px;
    padding: 0 6px;
  }

  .discover-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border-radius: 8px;
    border: 1px solid transparent;
    transition:
      background-color 140ms ease,
      border-color 140ms ease;
  }

  .discover-row:hover {
    background: var(--surface-muted);
    border-color: var(--hairline);
  }

  .discover-art {
    flex: none;
  }

  .discover-art :global(.art) {
    width: 44px;
    height: 44px;
  }

  .discover-info {
    flex: 1;
    min-width: 0;
  }

  .discover-title {
    font-weight: 600;
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .discover-author {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .discover-tags {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    color: var(--faint);
    margin-top: 1px;
  }

  .sep {
    opacity: 0.6;
  }

  .discover-add {
    flex: none;
  }

  .discover-empty {
    padding: 26px 12px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }

  .discover-next {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 10px 9px 12px;
    border-radius: 8px;
    background: var(--success-bg);
    color: var(--success-ink);
    font-size: 12px;
    line-height: 17px;
  }

  .discover-next :global(.icon) {
    width: 13px;
    height: 13px;
    vertical-align: -2px;
  }

  .discover-next .btn {
    flex: none;
  }

  .add-form {
    display: flex;
    gap: 6px;
  }

  .add-form .input {
    flex: 1;
    min-width: 0;
  }

  .add-form .btn {
    flex: none;
  }

  .modal-foot {
    border-top: 1px solid var(--hairline);
    padding-top: 12px;
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .link-btn {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    color: var(--accent-bright);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .pick-podcast {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--surface-muted);
    border: 1px solid var(--hairline);
  }

  .pick-podcast .discover-art :global(.art) {
    width: 44px;
    height: 44px;
  }

  .pick-podcast .discover-info {
    min-width: 0;
  }

  .pick-podcast .chip {
    flex: none;
  }

  .backfill-options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pick-card {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 12px 14px;
    text-align: left;
    border-radius: 8px;
    border: 1px solid var(--hairline-strong);
    background: var(--surface);
    cursor: pointer;
    transition:
      border-color 140ms ease,
      background-color 140ms ease,
      box-shadow 140ms ease;
  }

  .pick-card:hover {
    border-color: var(--accent-bright);
    background: var(--surface-muted);
  }

  .pick-card:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .pick-card[aria-checked='true'] {
    border-color: var(--accent);
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .radio-dot {
    width: 16px;
    height: 16px;
    flex: none;
    border-radius: 50%;
    border: 1.5px solid var(--hairline-strong);
    display: grid;
    place-items: center;
    transition: border-color 140ms ease;
  }

  .pick-card[aria-checked='true'] .radio-dot {
    border-color: var(--accent);
  }

  .radio-dot::after {
    content: '';
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    transform: scale(0);
    transition: transform 160ms cubic-bezier(0.2, 0.9, 0.25, 1.2);
  }

  .pick-card[aria-checked='true'] .radio-dot::after {
    transform: scale(1);
  }

  .pick-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pick-title {
    font-size: 13.5px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .pick-sub {
    font-size: 12px;
    line-height: 17px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .pick-hint {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    font-size: 11.5px;
    color: var(--faint);
    padding: 0 2px;
  }

  .pick-hint :global(.icon) {
    width: 13px;
    height: 13px;
    margin-top: 2px;
    color: var(--accent-bright);
    flex: none;
  }

  .backfill-foot {
    border-top: 1px solid var(--hairline);
    padding-top: 14px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .backfill-foot .btn-primary {
    margin-left: auto;
    min-width: 148px;
  }
</style>
