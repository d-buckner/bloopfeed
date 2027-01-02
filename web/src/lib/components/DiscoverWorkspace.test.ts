import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import DiscoverWorkspace from './DiscoverWorkspace.svelte';
import type { PodcastSearchResult } from '$lib/types';

const shows: PodcastSearchResult[] = [
  {
    id: '1',
    title: 'Hard Fork',
    author: 'The New York Times',
    category: 'Technology',
    episode_count: 48,
    image_url: null,
    feed_url: 'https://example.com/hardfork.xml',
    release_date: '2026-12-20T00:00:00Z'
  },
  {
    id: '2',
    title: 'El Hilo',
    author: 'The New York Times',
    category: 'News',
    episode_count: 240,
    image_url: null,
    feed_url: 'https://example.com/elhilo.xml',
    release_date: '2026-12-28T00:00:00Z'
  }
];

describe('DiscoverWorkspace SSR', () => {
  it('renders the discovery directory, filters and show cards', () => {
    const { body } = render(DiscoverWorkspace, { props: { shows, feeds: [] } });
    expect(body).toContain('All shows');
    expect(body).toContain('Hard Fork');
    expect(body).toContain('El Hilo');
    expect(body).toContain('2 shows');
    expect(body).toContain('Browse by genre');
    expect(body).toContain('Browse by studio');
    expect(body).toContain('Add Hard Fork to library');
    expect(body).not.toContain('Star rating');
    expect(body).not.toContain('Rating count');
  });

  it('renders the empty state when no shows exist', () => {
    const { body } = render(DiscoverWorkspace, { props: { shows: [], feeds: [] } });
    expect(body).toContain('The catalog is syncing');
    expect(body).toContain('All shows');
  });
});
