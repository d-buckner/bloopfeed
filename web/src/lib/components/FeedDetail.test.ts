import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import FeedDetail from './FeedDetail.svelte';
import type { EpisodeView, FeedSummary } from '$lib/types';

const feed: FeedSummary = {
  id: 7,
  uuid: 'feed-uuid',
  title: 'Example Podcast',
  description: 'A show about examples.',
  author: 'Example Author',
  image_url: null,
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'http://localhost/feeds/feed-uuid/rss.xml',
  episode_count: 2,
  ready_count: 1,
  last_changed_at: '2026-04-10T10:00:00Z'
};

const episodes: EpisodeView[] = [
  {
    id: 10,
    uuid: 'ep-ready',
    title: 'Cleaned Episode',
    description: null,
    release_date: '2026-12-29T00:00:00Z',
    duration_secs: 3600,
    image_url: null,
    whitelisted: false,
    status: 'ready',
    processing_failed: false,
    ad_count: 2,
    ad_seconds: 180
  },
  {
    id: 11,
    uuid: 'ep-failed',
    title: 'Failed Episode',
    description: null,
    release_date: '2026-12-22T00:00:00Z',
    duration_secs: 1800,
    image_url: null,
    whitelisted: false,
    status: 'failed',
    processing_failed: true,
    ad_count: 0,
    ad_seconds: 0
  }
];

describe('FeedDetail SSR', () => {
  it('renders the hero, stats, filters, and episode actions from the mock', () => {
    const now = Date.parse('2026-04-10T12:00:00Z');
    const { body } = render(FeedDetail, { props: { feed, episodes, now } });

    expect(body).toContain('Example Podcast');
    expect(body).toContain('Example Author');
    expect(body).toContain('A show about examples.');
    expect(body).toContain('Copy RSS feed');
    expect(body).toContain('Refresh');
    expect(body).toContain('Episodes cleaned');
    expect(body).toContain('Ads removed');
    expect(body).toContain('Time saved');
    expect(body).toContain('Cleaned');
    expect(body).toContain('Needs attention');
    expect(body).toContain('Cleaned Episode');
    expect(body).toContain('Ads removed');
    expect(body).toContain('Keep ads');
    expect(body).toContain('Re-clean');
    expect(body).toContain('Retry');
    expect(body).toContain('Removed 2 ads');
  });
});
