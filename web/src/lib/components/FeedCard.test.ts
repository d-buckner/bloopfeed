import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import FeedCard from './FeedCard.svelte';
import type { FeedSummary } from '$lib/types';

const feed: FeedSummary = {
  id: 7,
  uuid: 'feed-uuid',
  title: 'Example Podcast',
  description: null,
  author: 'Example Author',
  image_url: null,
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'http://localhost/feeds/feed-uuid/rss.xml',
  episode_count: 4,
  ready_count: 2,
  last_changed_at: '2026-04-10T10:00:00Z'
};

describe('FeedCard SSR', () => {
  it('renders useful feed HTML without client JavaScript', () => {
    const now = Date.parse('2026-04-10T12:00:00Z');
    const { body } = render(FeedCard, { props: { feed, selected: true, now } });

    expect(body).toContain('Example Podcast');
    expect(body).toContain('Example Author');
    expect(body).toContain('2 to clean');
    expect(body).toContain('2h ago');
    expect(body).toContain('href="/?feed=7"');
    expect(body).toContain('aria-current="page"');
  });
});
