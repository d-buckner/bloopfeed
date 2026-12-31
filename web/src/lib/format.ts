import type { EpisodeView, FeedSummary } from './types';

const DASH = '—';

const STATUS_LABELS: Record<string, string> = {
  idle: 'Idle',
  queued: 'Queued',
  processing: 'Processing',
  ready: 'Ready',
  running: 'Running',
  succeeded: 'Succeeded',
  failed: 'Failed',
  cancelled: 'Cancelled'
};

export type StatusTone = 'neutral' | 'accent' | 'success' | 'warning' | 'danger';

const STATUS_TONES: Record<string, StatusTone> = {
  idle: 'neutral',
  queued: 'accent',
  processing: 'accent',
  running: 'accent',
  ready: 'success',
  succeeded: 'success',
  failed: 'danger',
  cancelled: 'warning'
};

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return DASH;
  }
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const paddedSecs = String(secs).padStart(2, '0');
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${paddedSecs}`;
  }
  return `${minutes}:${paddedSecs}`;
}

export function formatCompactDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return '0m';
  }
  const totalMinutes = Math.floor(seconds / 60);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours > 0) {
    return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  }
  return `${totalMinutes}m`;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return DASH;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return DASH;
  return new Intl.DateTimeFormat('en-US', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC'
  }).format(date);
}

export function formatShortDate(iso: string | null | undefined): string {
  if (!iso) return DASH;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return DASH;
  return new Intl.DateTimeFormat('en-US', {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC'
  }).format(date);
}

export function relativeDate(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return DASH;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return DASH;
  const diffSeconds = Math.floor((now.getTime() - date.getTime()) / 1000);
  if (diffSeconds < 60) return 'just now';
  if (diffSeconds < 3600) return `${Math.floor(diffSeconds / 60)}m ago`;
  if (diffSeconds < 86400) return `${Math.floor(diffSeconds / 3600)}h ago`;
  if (diffSeconds < 86400 * 30) return `${Math.floor(diffSeconds / 86400)}d ago`;
  return formatDate(iso);
}

export function statusLabel(status: string): string {
  return STATUS_LABELS[status] ?? status;
}

export function statusTone(status: string): StatusTone {
  return STATUS_TONES[status] ?? 'neutral';
}

export function episodeDisplayStatus(episode: EpisodeView): {
  label: string;
  tone: StatusTone;
} {
  if (episode.whitelisted) return { label: 'Ads kept', tone: 'neutral' };
  if (episode.status === 'ready') return { label: 'Ads removed', tone: 'success' };
  if (episode.status === 'failed') return { label: 'Failed', tone: 'danger' };
  if (episode.status === 'queued') return { label: 'Queued', tone: 'warning' };
  if (episode.status === 'processing') return { label: 'Processing', tone: 'accent' };
  return { label: 'Not cleaned', tone: 'neutral' };
}

export function feedStatusLabel(feed: FeedSummary): { text: string; tone: StatusTone } {
  if (feed.episode_count === 0) return { text: 'Syncing episodes…', tone: 'accent' };
  const remaining = Math.max(0, feed.episode_count - feed.ready_count);
  if (remaining === 0) return { text: 'All caught up', tone: 'neutral' };
  return { text: `${remaining} to clean`, tone: 'accent' };
}
