import {
  episodeDisplayStatus,
  formatDuration,
  type StatusTone
} from './format';
import type { PlayTrack } from './player.svelte';
import type { EpisodeView, FeedSummary } from './types';

export type EpisodeFilter = 'all' | 'cleaned' | 'attention';

export interface EpisodeSummaryView {
  text: string;
  tone: StatusTone;
  icon: string;
}

export interface EpisodeActionView {
  label: string;
  primary: boolean;
  disabled: boolean;
}

export interface EpisodeRow {
  episode: EpisodeView;
  status: { label: string; tone: StatusTone };
  summary: EpisodeSummaryView;
  playable: boolean;
  action: EpisodeActionView;
}

export function isPlayable(episode: EpisodeView): boolean {
  return !episode.whitelisted && episode.status === 'ready';
}

export function episodeSummary(episode: EpisodeView): EpisodeSummaryView {
  if (episode.whitelisted) {
    return { text: 'Keeping ads · excluded from cleaning', tone: 'neutral', icon: 'shield' };
  }
  switch (episode.status) {
    case 'ready':
      return {
        text: `Removed ${episode.ad_count} ad${episode.ad_count === 1 ? '' : 's'} · ${formatDuration(episode.ad_seconds)} saved`,
        tone: 'success',
        icon: 'check'
      };
    case 'failed':
      return { text: 'Processing failed · retry to try again', tone: 'danger', icon: 'alert' };
    case 'queued':
      return { text: 'Queued · waiting for worker', tone: 'warning', icon: 'clock' };
    case 'processing':
      return { text: 'Processing audio…', tone: 'accent', icon: 'refresh' };
    default:
      return { text: 'Not cleaned yet', tone: 'neutral', icon: 'clock' };
  }
}

export function episodeProcessAction(episode: EpisodeView): EpisodeActionView {
  switch (episode.status) {
    case 'ready':
      return { label: 'Re-clean', primary: false, disabled: false };
    case 'failed':
      return { label: 'Retry', primary: true, disabled: false };
    case 'queued':
      return { label: 'Queued', primary: false, disabled: true };
    case 'processing':
      return { label: 'Cleaning…', primary: false, disabled: true };
    default:
      return { label: 'Clean now', primary: false, disabled: false };
  }
}

export function episodeFilterCounts(episodes: EpisodeView[]): Record<EpisodeFilter, number> {
  return {
    all: episodes.length,
    cleaned: episodes.filter((episode) => !episode.whitelisted && episode.status === 'ready').length,
    attention: episodes.filter((episode) => !episode.whitelisted && episode.status !== 'ready').length
  };
}

export function filterEpisodes(episodes: EpisodeView[], filter: EpisodeFilter): EpisodeView[] {
  if (filter === 'cleaned') {
    return episodes.filter((episode) => !episode.whitelisted && episode.status === 'ready');
  }
  if (filter === 'attention') {
    return episodes.filter((episode) => !episode.whitelisted && episode.status !== 'ready');
  }
  return episodes;
}

export function episodeRows(episodes: EpisodeView[]): EpisodeRow[] {
  return episodes.map((episode) => ({
    episode,
    status: episodeDisplayStatus(episode),
    summary: episodeSummary(episode),
    playable: isPlayable(episode),
    action: episodeProcessAction(episode)
  }));
}

export function playlistFor(feed: FeedSummary, episodes: EpisodeView[]): PlayTrack[] {
  return episodes.filter(isPlayable).map((episode) => ({
    episodeId: episode.id,
    uuid: episode.uuid,
    title: episode.title,
    show: feed.title,
    durationSecs: episode.duration_secs,
    seed: feed.uuid,
    imageUrl: episode.image_url ?? feed.image_url
  }));
}
