import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SettingsForm from './SettingsForm.svelte';

const config = {
  endpoints: [
    { id: 'local', name: 'Local server', base_url: 'http://127.0.0.1:8080/v1', api_key: null, api_key_set: true }
  ],
  llm: {
    endpoint_id: 'local',
    model: 'qwen4-35b-a3b',
    max_tokens: 4096,
    timeout_secs: 300,
    max_retries: 3
  },
  transcribe: {
    endpoint_id: 'local',
    model: 'whisper-large-v3-turbo',
    language: null,
    timeout_secs: 600,
    chunk_mb: 24
  },
  processing: {
    chunk_segments: 60,
    overlap_segments: 30,
    min_confidence: 0.8,
    min_ad_length_secs: 14,
    merge_gap_secs: 60,
    fade_ms: 3000,
    include_unprocessed: false,
    auto_whitelist_new_episodes: true,
    archive_episodes_to_whitelist: 1,
    feed_refresh_minutes: 30,
    cleanup_retention_days: null
  }
};

describe('SettingsForm SSR', () => {
  it('renders named endpoints and model pickers without the Server card', () => {
    const { body } = render(SettingsForm, { props: { config, locked: [] } });

    expect(body).toContain('Named endpoints');
    expect(body).toContain('Local server');
    expect(body).toContain('Add endpoint');
    expect(body).toContain('Configured — enter a new value to replace');
    expect(body).toContain('Ad detection');
    expect(body).toContain('Transcription');
    expect(body).toContain('Processing');
    expect(body).toContain('value="local"');
    expect(body).toContain('qwen4-35b-a3b');
    expect(body).toContain('whisper-large-v3-turbo');
    expect(body).not.toContain('Public URLs, storage, and access control');
    expect(body).not.toContain('Require login');
    expect(body).not.toContain('Data directory');
  });
});
