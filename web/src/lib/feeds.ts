import { formatCompactDuration } from './format';
import type { EpisodeView, FeedSummary } from './types';

export interface FeedStatsView {
  cleaned: number;
  total: number;
  readyLabel: string;
  readySubLabel: string;
  readyFootnote: string;
  adsRemoved: number;
  adsFootnote: string;
  timeSaved: string;
  timeSavedFootnote: string;
}

export function feedStats(feed: FeedSummary, episodes: EpisodeView[]): FeedStatsView {
  const cleaned = feed.ready_count;
  const total = feed.episode_count;
  const adsRemoved = episodes.reduce((sum, episode) => sum + episode.ad_count, 0);
  const savedSeconds = episodes.reduce((sum, episode) => sum + episode.ad_seconds, 0);
  const readyPct = total ? Math.round((cleaned / total) * 100) : 0;
  const adsPerEpisode = cleaned ? (adsRemoved / cleaned).toFixed(1) : '0.0';
  const savedPerEpisode = cleaned ? Math.round(savedSeconds / cleaned / 60) : 0;
  return {
    cleaned,
    total,
    readyLabel: String(cleaned),
    readySubLabel: ` / ${total}`,
    readyFootnote: total ? `${readyPct}% of the library ready` : 'Waiting for the first sync',
    adsRemoved,
    adsFootnote: cleaned ? `${adsPerEpisode} per episode on average` : 'None removed yet',
    timeSaved: formatCompactDuration(savedSeconds),
    timeSavedFootnote: cleaned ? `about ${savedPerEpisode} min per episode` : 'None saved yet'
  };
}

export function filterFeeds(feeds: FeedSummary[], query: string): FeedSummary[] {
  const q = query.trim().toLowerCase();
  if (!q) return feeds;
  return feeds.filter((feed) =>
    `${feed.title} ${feed.author ?? ''}`.toLowerCase().includes(q)
  );
}

export function totalReadyCount(feeds: FeedSummary[]): number {
  return feeds.reduce((sum, feed) => sum + feed.ready_count, 0);
}

export function shortFeedUrl(url: string): string {
  return url.replace(/^https?:\/\//, '');
}

export function isFeedInLibrary(feeds: FeedSummary[], feedUrl: string): boolean {
  const target = feedUrl.trim();
  return feeds.some((feed) => feed.rss_url.trim() === target);
}
