import { describe, expect, it } from 'vitest';
import { feedStats, filterFeeds, isFeedInLibrary, shortFeedUrl, totalReadyCount } from './feeds';
import type { EpisodeView, FeedSummary } from './types';

const feed: FeedSummary = {
  id: 7,
  uuid: 'feed-uuid',
  title: 'Example Podcast',
  description: null,
  author: 'Example Author',
  image_url: null,
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'https://podcasts.example.com/feeds/feed-uuid/rss.xml',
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

describe('feedStats', () => {
  it('derives the hero stat cards from feed and episodes', () => {
    expect(feedStats(feed, episodes)).toEqual({
      cleaned: 1,
      total: 2,
      readyLabel: '1',
      readySubLabel: ' / 2',
      readyFootnote: '50% of the library ready',
      adsRemoved: 2,
      adsFootnote: '2.0 per episode on average',
      timeSaved: '3m',
      timeSavedFootnote: 'about 3 min per episode'
    });
  });

  it('handles a feed with no episodes', () => {
    const empty = feedStats({ ...feed, episode_count: 0, ready_count: 0 }, []);
    expect(empty.readyFootnote).toBe('Waiting for the first sync');
    expect(empty.adsFootnote).toBe('None removed yet');
    expect(empty.timeSavedFootnote).toBe('None saved yet');
    expect(empty.timeSaved).toBe('0m');
  });
});

describe('feed list helpers', () => {
  it('filters feeds by title or author, case-insensitively', () => {
    expect(filterFeeds([feed], '')).toEqual([feed]);
    expect(filterFeeds([feed], 'EXAMPLE')).toEqual([feed]);
    expect(filterFeeds([feed], 'author')).toEqual([feed]);
    expect(filterFeeds([feed], 'missing')).toEqual([]);
  });

  it('sums ready episodes across feeds', () => {
    expect(totalReadyCount([feed, { ...feed, id: 8, ready_count: 3 }])).toBe(4);
  });

  it('strips the protocol from the feed URL', () => {
    expect(shortFeedUrl('https://podcasts.example.com/feeds/x/rss.xml')).toBe(
      'podcasts.example.com/feeds/x/rss.xml'
    );
  });

  it('detects feeds already in the library by upstream URL', () => {
    expect(isFeedInLibrary([feed], 'https://example.com/feed.xml')).toBe(true);
    expect(isFeedInLibrary([feed], ' https://example.com/feed.xml ')).toBe(true);
    expect(isFeedInLibrary([feed], 'https://example.com/other.xml')).toBe(false);
  });
});
