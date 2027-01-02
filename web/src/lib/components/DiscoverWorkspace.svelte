<script lang="ts">
  import { catalogEpisodes, searchPodcasts } from '$lib/apiClient';
  import {
    categoryNamesWithMinShows,
    initials,
    isInLibrary,
    libraryFeedUrls,
    mergeSearchResults,
    paletteStyle,
    sortShows,
    uniqueValues,
    type DiscoverSort
  } from '$lib/discover';
  import type { CatalogEpisode, FeedSummary, PodcastSearchResult } from '$lib/types';
  import DiscoverEpisodes from './DiscoverEpisodes.svelte';
  import DiscoverGenreTile from './DiscoverGenreTile.svelte';
  import DiscoverModal from './DiscoverModal.svelte';
  import DiscoverShowCard from './DiscoverShowCard.svelte';
  import DiscoverStudioCard from './DiscoverStudioCard.svelte';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let { shows, feeds }: { shows: PodcastSearchResult[]; feeds: FeedSummary[] } = $props();

  type Route =
    | { kind: 'home' }
    | { kind: 'genre'; value: string }
    | { kind: 'studio'; value: string }
    | { kind: 'show'; value: string };

  let query = $state('');
  let sort = $state<DiscoverSort>('az');
  let route = $state<Route>({ kind: 'home' });
  let stack = $state<Route[]>([]);
  let addItem = $state<PodcastSearchResult | null>(null);
  let addOpen = $state(false);
  let remoteResults = $state<PodcastSearchResult[]>([]);
  let remoteLoading = $state(false);
  let remoteError = $state<string | null>(null);
  let searchSeq = 0;
  let showEpisodes = $state<CatalogEpisode[]>([]);
  let episodesLoading = $state(false);
  let episodesError = $state<string | null>(null);
  let episodesSeq = 0;
  const now = Date.now();

  let library = $derived(libraryFeedUrls(feeds));
  let categories = $derived(uniqueValues(shows, (item) => item.category));
  let browsableGenres = $derived(categoryNamesWithMinShows(shows, 2));
  let allStudios = $derived(uniqueValues(shows, (item) => item.author));
  let browsableStudios = $derived(
    allStudios.filter((studio) => shows.filter((item) => item.author === studio).length >= 2)
  );
  let sortedShows = $derived(sortShows(shows, sort, now));
  let trimmedQuery = $derived(query.trim());
  let searchShows = $derived(mergeSearchResults(shows, remoteResults, trimmedQuery));
  let searchStudios = $derived.by(() =>
    trimmedQuery ? uniqueValues(searchShows, (item) => item.author) : []
  );
  let searchGenres = $derived.by(() =>
    trimmedQuery ? uniqueValues(searchShows, (item) => item.category) : []
  );

  let genreShows = $derived.by(() => {
    const current = route;
    return current.kind === 'genre' ? shows.filter((item) => item.category === current.value) : [];
  });
  let studioShows = $derived.by(() => {
    const current = route;
    return current.kind === 'studio' ? shows.filter((item) => item.author === current.value) : [];
  });
  let selectedShow = $derived.by(() => {
    const current = route;
    return current.kind === 'show' ? (shows.find((item) => item.id === current.value) ?? null) : null;
  });

  $effect(() => {
    const needle = trimmedQuery;
    const seq = ++searchSeq;
    if (!needle) {
      remoteResults = [];
      remoteLoading = false;
      remoteError = null;
      return;
    }
    remoteLoading = true;
    remoteError = null;
    const timer = setTimeout(async () => {
      try {
        const results = await searchPodcasts(needle);
        if (seq !== searchSeq) return;
        remoteResults = results;
      } catch {
        if (seq !== searchSeq) return;
        remoteResults = [];
        remoteError = 'Could not search the catalog.';
      } finally {
        if (seq === searchSeq) remoteLoading = false;
      }
    }, 250);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const current = route;
    const id = current.kind === 'show' ? current.value : null;
    const seq = ++episodesSeq;
    if (!id) {
      showEpisodes = [];
      episodesLoading = false;
      episodesError = null;
      return;
    }
    showEpisodes = [];
    episodesError = null;
    episodesLoading = true;
    catalogEpisodes(id)
      .then((list) => {
        if (seq !== episodesSeq) return;
        showEpisodes = list;
      })
      .catch((cause) => {
        if (seq !== episodesSeq) return;
        episodesError = cause instanceof Error ? cause.message : 'Could not load episodes.';
      })
      .finally(() => {
        if (seq === episodesSeq) episodesLoading = false;
      });
  });

  function go(next: Route) {
    stack = [...stack, route];
    route = next;
    query = '';
  }

  function back() {
    const prev = stack.at(-1);
    stack = stack.slice(0, -1);
    route = prev ?? { kind: 'home' };
  }

  function goHome() {
    stack = [];
    route = { kind: 'home' };
    query = '';
  }

  function libraryFeedId(item: PodcastSearchResult) {
    const url = item.feed_url.trim().toLowerCase();
    return feeds.find((feed) => feed.rss_url.trim().toLowerCase() === url)?.id ?? null;
  }

  function openAdd(item: PodcastSearchResult) {
    addItem = item;
    addOpen = true;
  }

  function closeAdd() {
    addOpen = false;
    addItem = null;
  }

  function genreShowCount(genre: string) {
    return shows.filter((item) => item.category === genre).length;
  }

  function studioShowsFor(studio: string) {
    return shows.filter((item) => item.author === studio);
  }

  function studioGenres(studio: string) {
    return uniqueValues(
      studioShowsFor(studio),
      (item) => item.category
    )
      .slice(0, 2)
      .join(', ');
  }
</script>

<div class="discover-scroll">
  <div class="discover-page">
    <header class="discover-head">
      <div>
        <div class="eyebrow">Browse</div>
        <h1>Discover</h1>
        <p class="muted">Shows, studios, and genres picked for clean listening.</p>
      </div>
      <div class="search-wrap discover-search-wrap">
        <span class="search-icon"><Icon name="search" /></span>
        <input
          class="input search-input"
          type="search"
          bind:value={query}
          placeholder="Search shows, studios, topics"
          autocomplete="off"
          aria-label="Search podcasts to add"
        />
      </div>
    </header>

    <div id="discoverBody">
      {#if trimmedQuery}
        <div class="d-search-head">
          <h2>Results for “{trimmedQuery}”</h2>
          <span>
            {searchShows.length} show{searchShows.length === 1 ? '' : 's'} · {searchStudios.length}
            studio{searchStudios.length === 1 ? '' : 's'} · {searchGenres.length} genre{searchGenres.length === 1 ? '' : 's'}{remoteLoading ? ' · searching…' : ''}
          </span>
        </div>
        {#if remoteLoading && searchShows.length === 0 && searchStudios.length === 0 && searchGenres.length === 0}
          <div class="discover-empty">Searching the catalog…</div>
        {:else if searchShows.length === 0 && searchStudios.length === 0 && searchGenres.length === 0}
          <div class="discover-empty search-empty">
            <strong>No results for “{trimmedQuery}”</strong>
            <p>{remoteError ?? 'Try a show title, studio, or topic.'}</p>
          </div>
        {:else}
          {#if searchShows.length > 0}
            <section class="d-section">
              <div class="d-sec-head"><h2>Shows</h2></div>
              <div class="show-grid">
                {#each searchShows as item (item.id)}
                  <DiscoverShowCard
                    {item}
                    inLibrary={isInLibrary(item, library)}
                    onopen={() => go({ kind: 'show', value: item.id })}
                    onadd={() => openAdd(item)}
                  />
                {/each}
              </div>
            </section>
          {/if}
          {#if searchStudios.length > 0}
            <section class="d-section">
              <div class="d-sec-head"><h2>Studios</h2></div>
              <div class="studio-grid">
                {#each searchStudios as studio (studio)}
                  <DiscoverStudioCard
                    name={studio}
                    count={studioShowsFor(studio).length}
                    genres={studioGenres(studio)}
                    onopen={() => go({ kind: 'studio', value: studio })}
                  />
                {/each}
              </div>
            </section>
          {/if}
          {#if searchGenres.length > 0}
            <section class="d-section">
              <div class="d-sec-head"><h2>Genres</h2></div>
              <div class="genre-grid">
                {#each searchGenres as genre (genre)}
                  <DiscoverGenreTile
                    name={genre}
                    count={genreShowCount(genre)}
                    onopen={() => go({ kind: 'genre', value: genre })}
                  />
                {/each}
              </div>
            </section>
          {/if}
        {/if}
      {:else if route.kind === 'show'}
        {#if selectedShow}
          <div class="d-topline">
            <button class="btn btn-ghost btn-compact" type="button" onclick={back}>
              <Icon name="back" /> Back
            </button>
            <span class="d-crumb">
              <button type="button" onclick={goHome}>Discover</button> / <strong>{selectedShow.title}</strong>
            </span>
          </div>
          <section class="hero card">
            <div class="hero-main">
              <FeedArt seed={selectedShow.id} imageUrl={selectedShow.image_url} size="xl" />
              <div class="hero-copy">
                <div class="eyebrow">
                  {selectedShow.category ?? 'Podcast'} · {selectedShow.episode_count ?? 0} episodes
                </div>
                <h1>{selectedShow.title}</h1>
                <button
                  class="link-inline"
                  type="button"
                  onclick={() => go({ kind: 'studio', value: selectedShow.author })}
                >
                  {selectedShow.author}
                </button>
                <div class="hero-tags">
                  {#if selectedShow.category}
                    <button
                      class="chip chip-btn"
                      data-tone="neutral"
                      type="button"
                      onclick={() => go({ kind: 'genre', value: selectedShow.category ?? '' })}
                    >
                      {selectedShow.category}
                    </button>
                  {/if}
                </div>
                <div class="hero-actions">
                  {#if isInLibrary(selectedShow, library)}
                    <a
                      class="btn btn-primary"
                      href={libraryFeedId(selectedShow) ? `/?feed=${libraryFeedId(selectedShow)}` : '/'}
                    ><Icon name="check" /> In library · Open library</a>
                  {:else}
                    <button class="btn btn-primary" type="button" onclick={() => openAdd(selectedShow)}>
                      <Icon name="plus" /> Add to library
                    </button>
                  {/if}
                </div>
                <p class="hero-hint">
                  <Icon name="shield" /> Ads are removed automatically after you add the show.
                </p>
              </div>
            </div>
          </section>
          <section class="d-section">
            <div class="d-sec-head">
              <div>
                <h2>Latest episodes</h2>
                <p class="muted">From the RSS feed. Ads are removed after you add the show.</p>
              </div>
            </div>
            <DiscoverEpisodes
              episodes={showEpisodes}
              loading={episodesLoading}
              error={episodesError}
            />
          </section>
        {:else}
          <div class="discover-empty">
            Show not found. <button class="d-link" type="button" onclick={goHome}>Back to Discover</button>
          </div>
        {/if}
      {:else if route.kind === 'genre'}
        <div class="d-topline">
          <button class="btn btn-ghost btn-compact" type="button" onclick={back}>
            <Icon name="back" /> Back
          </button>
          <span class="d-crumb">
            <button type="button" onclick={goHome}>Discover</button> / <strong>{route.value}</strong>
          </span>
        </div>
        <section class="hero card" style={paletteStyle(route.value)}>
          <div class="hero-glow" aria-hidden="true"></div>
          <div class="hero-main">
            <FeedArt seed={route.value} imageUrl={null} size="xl" />
            <div class="hero-copy">
              <div class="eyebrow">Genre · {genreShows.length} shows</div>
              <h1>{route.value}</h1>
              <p class="hero-desc">Every show in this genre from the catalog.</p>
            </div>
          </div>
        </section>
        <section class="d-section">
          <div class="d-sec-head"><h2>Shows in {route.value}</h2></div>
          <div class="show-grid">
            {#each genreShows as item (item.id)}
              <DiscoverShowCard
                {item}
                inLibrary={isInLibrary(item, library)}
                onopen={() => go({ kind: 'show', value: item.id })}
                onadd={() => openAdd(item)}
              />
            {/each}
          </div>
        </section>
      {:else if route.kind === 'studio'}
        <div class="d-topline">
          <button class="btn btn-ghost btn-compact" type="button" onclick={back}>
            <Icon name="back" /> Back
          </button>
          <span class="d-crumb">
            <button type="button" onclick={goHome}>Discover</button> / <strong>{route.value}</strong>
          </span>
        </div>
        <section class="hero card" style={paletteStyle(route.value)}>
          <div class="hero-glow" aria-hidden="true"></div>
          <div class="hero-main">
            <span class="studio-mark studio-mark-xl" aria-hidden="true">{initials(route.value)}</span>
            <div class="hero-copy">
              <div class="eyebrow">Studio · {studioShows.length} show{studioShows.length === 1 ? '' : 's'}</div>
              <h1>{route.value}</h1>
              <p class="hero-desc">Shows from this studio in the catalog.</p>
              <div class="hero-tags">
                {#each uniqueValues(studioShows, (item) => item.category) as category (category)}
                  <button
                    class="chip chip-btn"
                    data-tone="neutral"
                    type="button"
                    onclick={() => go({ kind: 'genre', value: category })}
                  >
                    {category}
                  </button>
                {/each}
              </div>
            </div>
          </div>
        </section>
        <section class="d-section">
          <div class="d-sec-head"><h2>Shows from {route.value}</h2></div>
          <div class="show-grid">
            {#each studioShows as item (item.id)}
              <DiscoverShowCard
                {item}
                inLibrary={isInLibrary(item, library)}
                onopen={() => go({ kind: 'show', value: item.id })}
                onadd={() => openAdd(item)}
              />
            {/each}
          </div>
        </section>
      {:else}
        <section class="d-section">
          <div class="d-sec-head">
            <div>
              <h2>All shows</h2>
              <p class="muted">Every show in the catalog. Sort to narrow it down.</p>
            </div>
          </div>
          <div class="browse-controls" role="group" aria-label="Sort shows">
            <div class="browse-sort">
              <label>
                Sort
                <select
                  value={sort}
                  onchange={(event) => (sort = event.currentTarget.value as DiscoverSort)}
                >
                  <option value="az">A to Z</option>
                  <option value="newest">Last updated</option>
                  <option value="episodes">Most episodes</option>
                </select>
              </label>
              <span class="browse-count" role="status" aria-live="polite">
                {sortedShows.length} show{sortedShows.length === 1 ? '' : 's'}
              </span>
            </div>
          </div>
          {#if sortedShows.length === 0}
            <div class="discover-empty search-empty">
              <strong>The catalog is syncing</strong>
              <p>Refresh in a moment to see shows.</p>
            </div>
          {:else}
            <div class="show-grid">
              {#each sortedShows as item (item.id)}
                <DiscoverShowCard
                  {item}
                  inLibrary={isInLibrary(item, library)}
                  onopen={() => go({ kind: 'show', value: item.id })}
                  onadd={() => openAdd(item)}
                />
              {/each}
            </div>
          {/if}
        </section>

        <section class="d-section">
          <div class="d-sec-head">
            <div>
              <h2>Browse by genre</h2>
              <p class="muted">Genres with more than one show in the catalog.</p>
            </div>
          </div>
          <div class="genre-grid">
            {#each browsableGenres as genre (genre)}
              <DiscoverGenreTile
                name={genre}
                count={genreShowCount(genre)}
                onopen={() => go({ kind: 'genre', value: genre })}
              />
            {/each}
          </div>
        </section>

        {#if browsableStudios.length > 0}
          <section class="d-section">
            <div class="d-sec-head">
              <div>
                <h2>Browse by studio</h2>
                <p class="muted">Studios with more than one show in the catalog.</p>
              </div>
            </div>
            <div class="studio-grid">
              {#each browsableStudios as studio (studio)}
                <DiscoverStudioCard
                  name={studio}
                  count={studioShowsFor(studio).length}
                  genres={studioGenres(studio)}
                  onopen={() => go({ kind: 'studio', value: studio })}
                />
              {/each}
            </div>
          </section>
        {/if}

        <div class="d-rss">
          <div class="d-rss-head">
            <span>Can't find a show?</span>
            <a class="link-btn" href="/">Add it with an RSS URL from your library</a>
          </div>
        </div>
        {#if categories.length === 0}
          <div class="discover-empty">No shows in the catalog yet.</div>
        {/if}
      {/if}
    </div>
  </div>
</div>

<DiscoverModal
  open={addOpen}
  initialCatalogItem={addItem}
  feeds={feeds}
  onclose={closeAdd}
/>

<style>
  .discover-scroll {
    height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .discover-page {
    max-width: 1120px;
    margin: 0 auto;
    padding: 26px 32px 56px;
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .discover-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }

  .eyebrow {
    font-size: 11px;
    line-height: 16px;
    font-weight: 600;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--faint);
  }

  .discover-head h1 {
    font-size: 28px;
    line-height: 34px;
    font-weight: 600;
    letter-spacing: -0.03em;
    margin: 2px 0 0;
  }

  .muted {
    color: var(--muted);
  }

  .discover-head p {
    margin: 4px 0 0;
    font-size: 13px;
  }

  .discover-search-wrap {
    width: min(100%, 380px);
    position: relative;
  }

  .search-icon {
    position: absolute;
    left: 12px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--faint);
    pointer-events: none;
    display: grid;
  }

  .discover-search-wrap .input {
    height: 42px;
    font-size: 14px;
    padding-left: 38px;
  }

  #discoverBody {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .d-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .d-sec-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .d-sec-head h2 {
    font-size: 17px;
    line-height: 24px;
    font-weight: 600;
    letter-spacing: -0.015em;
    margin: 0;
  }

  .d-sec-head p {
    font-size: 12px;
    margin: 2px 0 0;
  }

  .d-topline {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
    flex-wrap: wrap;
  }

  .d-crumb {
    font-size: 12.5px;
    color: var(--faint);
  }

  .d-crumb strong {
    color: var(--muted);
    font-weight: 600;
  }

  .d-crumb button {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    color: var(--accent-bright);
    font: inherit;
    cursor: pointer;
  }

  .d-link,
  .link-btn {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    color: var(--accent-bright);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }

  .d-link:hover,
  .link-btn:hover {
    text-decoration: underline;
  }

  .link-inline {
    appearance: none;
    border: none;
    background: none;
    padding: 0;
    color: var(--accent-bright);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    align-self: flex-start;
  }

  .link-inline:hover {
    text-decoration: underline;
  }

  .hero {
    position: relative;
    overflow: hidden;
    padding: 20px;
    border-radius: var(--radius-card);
    border: 1px solid var(--hairline);
    background: var(--surface);
    box-shadow: var(--shadow-card);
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
    margin: 4px 0 2px;
  }

  .hero-desc {
    margin: 8px 0 0;
    max-width: 64ch;
    color: var(--muted);
    font-size: 13px;
    line-height: 20px;
  }

  .hero-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
  }

  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 13px;
  }

  .hero-hint {
    margin: 10px 0 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .chip-btn {
    appearance: none;
    cursor: pointer;
  }

  .studio-mark {
    width: 42px;
    height: 42px;
    flex: none;
    border-radius: 11px;
    display: grid;
    place-items: center;
    font-weight: 700;
    font-size: 12px;
    color: #fff;
    background:
      radial-gradient(120% 120% at 18% 8%, var(--a), transparent 58%),
      linear-gradient(140deg, var(--b), var(--a));
    box-shadow:
      0 6px 14px -8px rgba(0, 0, 0, 0.65),
      inset 0 1px 0 rgba(255, 255, 255, 0.26);
  }

  .studio-mark-xl {
    width: 84px;
    height: 84px;
    border-radius: 20px;
    font-size: 21px;
  }

  .browse-controls {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px 12px;
    flex-wrap: wrap;
  }

  .browse-controls label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--faint);
  }

  .browse-controls select {
    height: 34px;
    max-width: 168px;
    padding: 0 8px;
    border-radius: var(--radius-control);
    border: 1px solid var(--hairline-strong);
    background: var(--surface);
    color: var(--ink);
    font-size: 12.5px;
    cursor: pointer;
  }

  .browse-sort {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .browse-count {
    font-size: 11.5px;
    color: var(--faint);
    white-space: nowrap;
  }

  .show-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(162px, 1fr));
    gap: 18px 14px;
  }

  .genre-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }

  .studio-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 10px;
  }

  .discover-empty {
    padding: 30px 16px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }

  .search-empty {
    border: 1px dashed var(--hairline-strong);
    border-radius: 10px;
  }

  .search-empty strong {
    display: block;
    color: var(--ink);
    font-size: 15px;
    margin-bottom: 4px;
  }

  .search-empty p {
    margin: 0 0 10px;
    font-size: 12.5px;
  }

  .d-search-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
  }

  .d-search-head h2 {
    font-size: 20px;
    line-height: 26px;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin: 0;
  }

  .d-search-head span {
    font-size: 12px;
    color: var(--faint);
  }

  .d-rss {
    border-top: 1px solid var(--hairline);
    padding-top: 16px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .d-rss-head {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  @media (max-width: 720px) {
    .discover-page {
      padding: 20px 16px 44px;
    }

    .discover-search-wrap {
      width: 100%;
    }

    .hero-main {
      flex-direction: column;
      gap: 16px;
    }

    .hero h1 {
      font-size: 26px;
      line-height: 32px;
    }

    .browse-controls {
      justify-content: flex-start;
    }

    .genre-grid,
    .show-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
