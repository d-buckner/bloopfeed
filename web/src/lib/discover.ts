import type { FeedSummary, PodcastSearchResult } from './types';

export type DiscoverSort = 'az' | 'newest' | 'episodes';

export function libraryFeedUrls(feeds: FeedSummary[]): Set<string> {
  return new Set(feeds.map((feed) => feed.rss_url.trim().toLowerCase()));
}

export function isInLibrary(item: PodcastSearchResult, library: Set<string>): boolean {
  return library.has(item.feed_url.trim().toLowerCase());
}

export function updatedDaysAgo(item: PodcastSearchResult, now: number): number | null {
  if (!item.release_date) return null;
  const ts = Date.parse(item.release_date);
  if (Number.isNaN(ts)) return null;
  return Math.max(0, Math.floor((now - ts) / 86_400_000));
}

const alphaKey = (item: PodcastSearchResult) =>
  item.title.replace(/^(The|A)\s+/i, '').toLowerCase();

export function sortShows(
  items: PodcastSearchResult[],
  sort: DiscoverSort,
  now: number
): PodcastSearchResult[] {
  const list = [...items];
  if (sort === 'newest') {
    return list.sort((a, b) => {
      const da = updatedDaysAgo(a, now);
      const db = updatedDaysAgo(b, now);
      return (
        (da === null ? Number.MAX_SAFE_INTEGER : da) -
          (db === null ? Number.MAX_SAFE_INTEGER : db) || alphaKey(a).localeCompare(alphaKey(b))
      );
    });
  }
  if (sort === 'episodes') {
    return list.sort(
      (a, b) =>
        (b.episode_count ?? 0) - (a.episode_count ?? 0) || alphaKey(a).localeCompare(alphaKey(b))
    );
  }
  return list.sort((a, b) => alphaKey(a).localeCompare(alphaKey(b)));
}

export function uniqueValues(
  items: PodcastSearchResult[],
  pick: (item: PodcastSearchResult) => string | null | undefined
): string[] {
  return [...new Set(items.map(pick).filter((value): value is string => Boolean(value)))].sort(
    (a, b) => a.localeCompare(b)
  );
}

export function categoryNamesWithMinShows(items: PodcastSearchResult[], minShows = 2): string[] {
  return uniqueValues(items, (item) => item.category).filter(
    (category) => items.filter((item) => item.category === category).length >= minShows
  );
}

export function mergeSearchResults(
  local: PodcastSearchResult[],
  remote: PodcastSearchResult[],
  needle: string
): PodcastSearchResult[] {
  const term = needle.trim().toLowerCase();
  if (!term) return [];
  const matchedLocal = local.filter((item) =>
    [item.title, item.author, item.category ?? ''].join(' ').toLowerCase().includes(term)
  );
  const merged = new Map<string, PodcastSearchResult>();
  for (const item of [...remote, ...matchedLocal]) {
    if (!merged.has(item.id)) merged.set(item.id, item);
  }
  return [...merged.values()];
}

export function episodeCountText(count: number | null): string {
  if (count === null) return '';
  return `${count} episode${count === 1 ? '' : 's'}`;
}

export function durationText(secs: number | null): string | null {
  if (secs === null || secs <= 0) return null;
  const total = Math.round(secs);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  return `${minutes}m`;
}

export function dateText(value: string | null): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
}

export function initials(name: string): string {
  const letters = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0]?.toUpperCase() ?? '')
    .join('');
  return letters || '?';
}

const PALETTES: [string, string, string][] = [
  ['#38bdf8', '#2563eb', '#1e3a8a'],
  ['#f87171', '#dc2626', '#7f1d1d'],
  ['#f472b6', '#db2777', '#4a044e'],
  ['#22d3ee', '#0284c7', '#082f49'],
  ['#f97316', '#b45309', '#451a03'],
  ['#a3e635', '#4d7c0f', '#1a2e05'],
  ['#facc15', '#ca8a04', '#422006'],
  ['#f59e0b', '#b45309', '#451a03']
];

export function paletteFor(name: string): [string, string, string] {
  let sum = 0;
  for (const char of name) sum += char.charCodeAt(0);
  return PALETTES[sum % PALETTES.length];
}

export function paletteStyle(name: string): string {
  const palette = paletteFor(name);
  return `--a:${palette[0]};--b:${palette[1]};--c:${palette[2]}`;
}
