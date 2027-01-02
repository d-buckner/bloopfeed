export interface FeedSummary {
  id: number;
  uuid: string;
  title: string;
  description: string | null;
  author: string | null;
  image_url: string | null;
  rss_url: string;
  feed_url: string;
  episode_count: number;
  ready_count: number;
  last_changed_at: string;
}

export type EpisodeStatus = 'idle' | 'queued' | 'processing' | 'ready' | 'failed';

export interface EpisodeView {
  id: number;
  uuid: string;
  title: string;
  description: string | null;
  release_date: string | null;
  duration_secs: number | null;
  image_url: string | null;
  status: EpisodeStatus;
  processing_failed: boolean;
  ad_count: number;
  ad_seconds: number;
}

export type JobStatus = 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled';

export interface JobView {
  id: string;
  episode_id: number;
  episode_title: string | null;
  status: JobStatus;
  attempts: number;
  max_attempts: number;
  progress: number;
  stage_progress: number;
  step: string | null;
  error: string | null;
  created_at: string;
  updated_at: string;
}

export interface SsoInfo {
  enabled: boolean;
  login_url: string;
  button_label: string;
}

export interface MeResponse {
  authenticated: boolean;
  username: string | null;
  auth_required: boolean;
  local_login_enabled: boolean;
  sso: SsoInfo;
}

export interface FeedsResponse {
  feeds: FeedSummary[];
}

export interface EpisodesResponse {
  episodes: EpisodeView[];
}

export interface JobsResponse {
  jobs: JobView[];
}

export interface ConfigResponse {
  config: Record<string, unknown>;
  locked: string[];
}

export interface HealthResponse {
  status: string;
}

export interface PodcastSearchResult {
  id: string;
  title: string;
  author: string;
  category: string | null;
  episode_count: number | null;
  image_url: string | null;
  feed_url: string;
  release_date?: string | null;
}

export interface PodcastSearchResponse {
  query: string;
  results: PodcastSearchResult[];
}

export interface PodcastDiscoverResponse {
  results: PodcastSearchResult[];
}

export interface CatalogEpisode {
  title: string;
  release_date: string | null;
  duration_secs: number | null;
  image_url: string | null;
}

export interface CatalogEpisodesResponse {
  episodes: CatalogEpisode[];
}
