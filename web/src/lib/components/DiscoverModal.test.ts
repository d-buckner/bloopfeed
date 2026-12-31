import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import DiscoverModal from './DiscoverModal.svelte';

describe('DiscoverModal SSR', () => {
  it('renders the podcast search shell without requiring an RSS URL', () => {
    const { body } = render(DiscoverModal, {
      props: { open: true, onclose: () => {}, feeds: [] }
    });
    expect(body).toContain('Add a podcast');
    expect(body).toContain('Search podcasts…');
    expect(body).toContain('Trending now');
    expect(body).toContain('Apple Podcasts catalog');
    expect(body).toContain('Loading podcasts…');
    expect(body).toContain('Add with an RSS URL');
    expect(body).not.toContain('id="feed-rss-url"');
  });

  it('renders nothing while closed', () => {
    const { body } = render(DiscoverModal, {
      props: { open: false, onclose: () => {}, feeds: [] }
    });
    expect(body).not.toContain('Add a podcast');
  });
});
