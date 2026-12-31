import { describe, expect, it } from 'vitest';
import {
  episodeDisplayStatus,
  feedStatusLabel,
  formatCompactDuration,
  formatDate,
  formatDuration,
  formatShortDate,
  relativeDate,
  statusLabel,
  statusTone
} from './format';
import type { EpisodeView, FeedSummary } from './types';

describe('formatDuration', () => {
  it('formats short durations as minutes and seconds', () => {
    expect(formatDuration(0)).toBe('0:00');
    expect(formatDuration(65)).toBe('1:05');
    expect(formatDuration(3599)).toBe('59:59');
  });

  it('formats long durations with hours', () => {
    expect(formatDuration(3600)).toBe('1:00:00');
    expect(formatDuration(3725)).toBe('1:02:05');
  });

  it('formats missing or invalid durations as a dash', () => {
    expect(formatDuration(null)).toBe('—');
    expect(formatDuration(undefined)).toBe('—');
    expect(formatDuration(-5)).toBe('—');
    expect(formatDuration(Number.NaN)).toBe('—');
  });
});

describe('formatCompactDuration', () => {
  it('formats whole minutes and hours like the mock', () => {
    expect(formatCompactDuration(0)).toBe('0m');
    expect(formatCompactDuration(38 * 60)).toBe('38m');
    expect(formatCompactDuration(3 * 3600 + 12 * 60)).toBe('3h 12m');
    expect(formatCompactDuration(1 * 3600 + 4 * 60 + 30)).toBe('1h 04m');
    expect(formatCompactDuration(45)).toBe('0m');
  });
});

describe('relativeDate', () => {
  const now = new Date('2026-04-10T12:00:00Z');

  it('formats recent times as relative', () => {
    expect(relativeDate('2026-04-10T11:59:40Z', now)).toBe('just now');
    expect(relativeDate('2026-04-10T11:55:00Z', now)).toBe('5m ago');
    expect(relativeDate('2026-04-10T09:00:00Z', now)).toBe('3h ago');
    expect(relativeDate('2026-04-07T12:00:00Z', now)).toBe('3d ago');
  });

  it('formats old or missing dates as a dash or date', () => {
    expect(relativeDate(null, now)).toBe('—');
    expect(relativeDate('not-a-date', now)).toBe('—');
    expect(relativeDate('2025-01-15T00:00:00Z', now)).toBe('Jan 15, 2025');
  });

  it('treats future times as just now', () => {
    expect(relativeDate('2026-04-10T12:05:00Z', now)).toBe('just now');
  });
});

describe('formatDate', () => {
  it('formats a valid date', () => {
    expect(formatDate('2025-01-15T00:00:00Z')).toBe('Jan 15, 2025');
  });

  it('formats missing dates as a dash', () => {
    expect(formatDate(null)).toBe('—');
    expect(formatDate('')).toBe('—');
  });
});

describe('formatShortDate', () => {
  it('formats a valid date without the year', () => {
    expect(formatShortDate('2026-12-29T00:00:00Z')).toBe('Dec 29');
  });

  it('formats missing dates as a dash', () => {
    expect(formatShortDate(null)).toBe('—');
  });
});

describe('status helpers', () => {
  it('maps episode and job statuses to labels', () => {
    expect(statusLabel('idle')).toBe('Idle');
    expect(statusLabel('queued')).toBe('Queued');
    expect(statusLabel('processing')).toBe('Processing');
    expect(statusLabel('ready')).toBe('Ready');
    expect(statusLabel('running')).toBe('Running');
    expect(statusLabel('succeeded')).toBe('Succeeded');
    expect(statusLabel('failed')).toBe('Failed');
    expect(statusLabel('cancelled')).toBe('Cancelled');
  });

  it('maps statuses to tones', () => {
    expect(statusTone('ready')).toBe('success');
    expect(statusTone('failed')).toBe('danger');
    expect(statusTone('processing')).toBe('accent');
    expect(statusTone('cancelled')).toBe('warning');
    expect(statusTone('idle')).toBe('neutral');
  });
});

const baseEpisode: EpisodeView = {
  id: 1,
  uuid: 'ep-uuid',
  title: 'Episode',
  description: null,
  release_date: '2026-12-29T00:00:00Z',
  duration_secs: 3600,
  image_url: null,
  whitelisted: false,
  status: 'ready',
  processing_failed: false,
  ad_count: 2,
  ad_seconds: 120
};

describe('episodeDisplayStatus', () => {
  it('shows cleaned episodes as ads removed', () => {
    expect(episodeDisplayStatus(baseEpisode)).toEqual({ label: 'Ads removed', tone: 'success' });
  });

  it('shows whitelisted episodes as ads kept', () => {
    expect(episodeDisplayStatus({ ...baseEpisode, status: 'idle', whitelisted: true })).toEqual({
      label: 'Ads kept',
      tone: 'neutral'
    });
  });

  it('maps the other episode states', () => {
    expect(episodeDisplayStatus({ ...baseEpisode, status: 'failed' })).toEqual({
      label: 'Failed',
      tone: 'danger'
    });
    expect(episodeDisplayStatus({ ...baseEpisode, status: 'queued' })).toEqual({
      label: 'Queued',
      tone: 'warning'
    });
    expect(episodeDisplayStatus({ ...baseEpisode, status: 'processing' })).toEqual({
      label: 'Processing',
      tone: 'accent'
    });
    expect(episodeDisplayStatus({ ...baseEpisode, status: 'idle' })).toEqual({
      label: 'Not cleaned',
      tone: 'neutral'
    });
  });
});

const baseFeed: FeedSummary = {
  id: 1,
  uuid: 'feed-uuid',
  title: 'Feed',
  description: null,
  author: null,
  image_url: null,
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'http://localhost/feeds/feed-uuid/rss.xml',
  episode_count: 4,
  ready_count: 2,
  last_changed_at: '2026-04-10T10:00:00Z'
};

describe('feedStatusLabel', () => {
  it('reports syncing when there are no episodes', () => {
    expect(feedStatusLabel({ ...baseFeed, episode_count: 0, ready_count: 0 })).toEqual({
      text: 'Syncing episodes…',
      tone: 'accent'
    });
  });

  it('reports remaining work', () => {
    expect(feedStatusLabel(baseFeed)).toEqual({ text: '2 to clean', tone: 'accent' });
  });

  it('reports all caught up when everything is ready', () => {
    expect(feedStatusLabel({ ...baseFeed, ready_count: 4 })).toEqual({
      text: 'All caught up',
      tone: 'neutral'
    });
  });
});
