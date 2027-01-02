import { describe, expect, it } from 'vitest';
import {
  categoryNamesWithMinShows,
  dateText,
  durationText,
  episodeCountText,
  isInLibrary,
  libraryFeedUrls,
  mergeSearchResults,
  sortShows,
  uniqueValues,
  updatedDaysAgo
} from './discover';
import type { FeedSummary, PodcastSearchResult } from './types';

const NOW = Date.parse('2026-12-30T00:00:00Z');

function show(overrides: Partial<PodcastSearchResult> = {}): PodcastSearchResult {
  return {
    id: '1',
    title: 'Hard Fork',
    author: 'The New York Times',
    category: 'Technology',
    episode_count: 48,
    image_url: null,
    feed_url: 'https://example.com/hardfork.xml',
    release_date: '2026-12-20T00:00:00Z',
    ...overrides
  };
}

function feed(rssUrl: string): FeedSummary {
  return {
    id: 1,
    uuid: 'u',
    title: 'Feed',
    description: null,
    author: null,
    image_url: null,
    rss_url: rssUrl,
    feed_url: '/feeds/u/rss.xml',
    episode_count: 1,
    ready_count: 0,
    last_changed_at: '2026-12-30T00:00:00Z'
  };
}

describe('discover helpers', () => {
  it('matches library feeds by RSS URL', () => {
    const library = libraryFeedUrls([feed('https://example.com/hardfork.xml')]);
    expect(isInLibrary(show(), library)).toBe(true);
    expect(isInLibrary(show({ feed_url: 'https://example.com/other.xml' }), library)).toBe(false);
  });

  it('derives updated days', () => {
    expect(updatedDaysAgo(show({ release_date: '2026-12-20T00:00:00Z' }), NOW)).toBe(10);
    expect(updatedDaysAgo(show({ release_date: null }), NOW)).toBeNull();
  });

  it('sorts by title, recency and episode count', () => {
    const items = [
      show({ id: '1', title: 'The Daily', episode_count: 100, release_date: '2026-12-01T00:00:00Z' }),
      show({ id: '2', title: 'Acquired', episode_count: 180, release_date: '2026-12-20T00:00:00Z' }),
      show({ id: '3', title: 'Hard Fork', episode_count: 48, release_date: null })
    ];
    expect(sortShows(items, 'az', NOW).map((item) => item.title)).toEqual([
      'Acquired',
      'The Daily',
      'Hard Fork'
    ]);
    expect(sortShows(items, 'episodes', NOW).map((item) => item.id)).toEqual(['2', '1', '3']);
    expect(sortShows(items, 'newest', NOW).map((item) => item.id)).toEqual(['2', '1', '3']);
  });

  it('lists unique values in order', () => {
    const items = [
      show({ category: 'News' }),
      show({ category: 'Technology' }),
      show({ category: 'News' }),
      show({ category: null })
    ];
    expect(uniqueValues(items, (item) => item.category)).toEqual(['News', 'Technology']);
  });
});

describe('presentation helpers', () => {
  it('formats episode metadata without regex parsing in components', () => {
    expect(episodeCountText(48)).toBe('48 episodes');
    expect(episodeCountText(1)).toBe('1 episode');
    expect(episodeCountText(null)).toBe('');
    expect(durationText(2700)).toBe('45m');
    expect(durationText(3900)).toBe('1h 05m');
    expect(durationText(null)).toBeNull();
    expect(dateText('2026-12-20T00:00:00Z')).toContain('2026');
    expect(dateText('not-a-date')).toBeNull();
  });

  it('filters categories with at least the minimum show count', () => {
    const items = [
      show({ category: 'News' }),
      show({ category: 'News' }),
      show({ category: 'Comedy' })
    ];
    expect(categoryNamesWithMinShows(items)).toEqual(['News']);
    expect(categoryNamesWithMinShows(items, 1)).toEqual(['Comedy', 'News']);
  });

  it('merges remote results ahead of matching local results and dedupes by id', () => {
    const local = [
      show({ id: '1', title: 'Serial' }),
      show({ id: '2', title: 'The Daily' })
    ];
    const remote = [
      show({ id: '3', title: 'Serial' }),
      show({ id: '1', title: 'Serial' })
    ];
    expect(mergeSearchResults(local, remote, 'serial').map((item) => item.id)).toEqual(['3', '1']);
  });
});
