import { describe, expect, it } from 'vitest';
import {
  episodeFilterCounts,
  episodeProcessAction,
  episodeRows,
  episodeSummary,
  filterEpisodes,
  isPlayable,
  playlistFor
} from './episodes';
import type { EpisodeView, FeedSummary } from './types';

const base: EpisodeView = {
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

const feed: FeedSummary = {
  id: 7,
  uuid: 'feed-uuid',
  title: 'Example Podcast',
  description: null,
  author: null,
  image_url: 'https://example.com/feed.jpg',
  rss_url: 'https://example.com/feed.xml',
  feed_url: 'http://localhost/feeds/feed-uuid/rss.xml',
  episode_count: 2,
  ready_count: 1,
  last_changed_at: '2026-04-10T10:00:00Z'
};

describe('episodeSummary', () => {
  it('describes removed ads for cleaned episodes', () => {
    expect(episodeSummary(base)).toEqual({
      text: 'Removed 2 ads · 2:00 saved',
      tone: 'success',
      icon: 'check'
    });
    expect(episodeSummary({ ...base, ad_count: 1 }).text).toBe('Removed 1 ad · 2:00 saved');
  });

  it('describes the other episode states', () => {
    expect(episodeSummary({ ...base, whitelisted: true })).toEqual({
      text: 'Keeping ads · excluded from cleaning',
      tone: 'neutral',
      icon: 'shield'
    });
    expect(episodeSummary({ ...base, status: 'failed' }).tone).toBe('danger');
    expect(episodeSummary({ ...base, status: 'queued' }).tone).toBe('warning');
    expect(episodeSummary({ ...base, status: 'processing' }).tone).toBe('accent');
    expect(episodeSummary({ ...base, status: 'idle' })).toEqual({
      text: 'Not cleaned yet',
      tone: 'neutral',
      icon: 'clock'
    });
  });
});

describe('episodeProcessAction', () => {
  it('chooses the label, tone, and disabled state per status', () => {
    expect(episodeProcessAction(base)).toEqual({ label: 'Re-clean', primary: false, disabled: false });
    expect(episodeProcessAction({ ...base, status: 'failed' })).toEqual({
      label: 'Retry',
      primary: true,
      disabled: false
    });
    expect(episodeProcessAction({ ...base, status: 'queued' })).toEqual({
      label: 'Queued',
      primary: false,
      disabled: true
    });
    expect(episodeProcessAction({ ...base, status: 'processing' })).toEqual({
      label: 'Cleaning…',
      primary: false,
      disabled: true
    });
    expect(episodeProcessAction({ ...base, status: 'idle' })).toEqual({
      label: 'Clean now',
      primary: false,
      disabled: false
    });
  });
});

describe('filters', () => {
  const episodes: EpisodeView[] = [
    base,
    { ...base, id: 2, status: 'failed' },
    { ...base, id: 3, status: 'idle', whitelisted: true },
    { ...base, id: 4, status: 'queued' }
  ];

  it('counts cleaned and attention episodes', () => {
    expect(episodeFilterCounts(episodes)).toEqual({ all: 4, cleaned: 1, attention: 2 });
  });

  it('filters episodes for each tab', () => {
    expect(filterEpisodes(episodes, 'all').map((ep) => ep.id)).toEqual([1, 2, 3, 4]);
    expect(filterEpisodes(episodes, 'cleaned').map((ep) => ep.id)).toEqual([1]);
    expect(filterEpisodes(episodes, 'attention').map((ep) => ep.id)).toEqual([2, 4]);
  });
});

describe('playback', () => {
  it('offers clean, non-whitelisted ready episodes', () => {
    expect(isPlayable(base)).toBe(true);
    expect(isPlayable({ ...base, whitelisted: true })).toBe(false);
    expect(isPlayable({ ...base, status: 'processing' })).toBe(false);
  });

  it('builds player tracks with feed and episode fallbacks', () => {
    const tracks = playlistFor(feed, [
      { ...base, image_url: 'https://example.com/ep.jpg' },
      { ...base, id: 2, uuid: 'ep-2', status: 'failed' }
    ]);
    expect(tracks).toEqual([
      {
        episodeId: 1,
        uuid: 'ep-uuid',
        title: 'Episode',
        show: 'Example Podcast',
        durationSecs: 3600,
        seed: 'feed-uuid',
        imageUrl: 'https://example.com/ep.jpg'
      }
    ]);
  });
});

describe('episodeRows', () => {
  it('combines display state, summary, playback, and actions for the view', () => {
    const [row] = episodeRows([base]);
    expect(row!.episode).toBe(base);
    expect(row!.status).toEqual({ label: 'Ads removed', tone: 'success' });
    expect(row!.summary.text).toBe('Removed 2 ads · 2:00 saved');
    expect(row!.playable).toBe(true);
    expect(row!.action.label).toBe('Re-clean');
  });
});
