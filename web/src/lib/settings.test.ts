import { describe, expect, it } from 'vitest';
import {
  ALL_FIELDS,
  GROUPS,
  apiKeyFlags,
  buildPatch,
  getPath,
  initialValues,
  inputStep,
  inputType,
  secretPlaceholder,
  setPath
} from './settings';

const baseConfig = {
  llm: {
    base_url: 'http://llm/v1',
    model: 'qwen',
    api_key_set: true,
    max_tokens: 512,
    timeout_secs: 120,
    max_retries: 2
  },
  transcribe: {
    base_url: 'http://stt/v1',
    model: 'whisper',
    api_key_set: false,
    timeout_secs: 120,
    chunk_mb: 20
  },
  processing: {
    chunk_segments: 40,
    overlap_segments: 4,
    min_confidence: 0.7,
    min_ad_length_secs: 12,
    merge_gap_secs: 2.5,
    fade_ms: 150,
    include_unprocessed: true,
    auto_whitelist_new_episodes: false,
    archive_episodes_to_whitelist: 0,
    feed_refresh_minutes: 60,
    cleanup_retention_days: null
  },
  auth: { required: true, admin_username: 'admin' },
  base_url: 'https://podcasts.example.com',
  data_dir: './data'
};

describe('settings groups', () => {
  it('covers the mock sections and exposes every field in a group', () => {
    expect(GROUPS.map((group) => group.title)).toEqual([
      'Ad detection',
      'Transcription',
      'Processing',
      'Server'
    ]);
    expect(ALL_FIELDS.length).toBe(GROUPS.reduce((sum, group) => sum + group.fields.length, 0));
  });
});

describe('config path helpers', () => {
  it('reads nested values', () => {
    expect(getPath(baseConfig, 'llm.model')).toBe('qwen');
    expect(getPath(baseConfig, 'missing.path')).toBeUndefined();
  });

  it('writes nested values and creates missing objects', () => {
    const target: Record<string, unknown> = {};
    setPath(target, 'llm.base_url', 'http://new');
    expect(target).toEqual({ llm: { base_url: 'http://new' } });
  });
});

describe('initialValues', () => {
  it('converts config into form values and hides secrets', () => {
    const values = initialValues(baseConfig);
    expect(values['llm.base_url']).toBe('http://llm/v1');
    expect(values['llm.api_key']).toBe('');
    expect(values['processing.include_unprocessed']).toBe(true);
    expect(values['processing.cleanup_retention_days']).toBe('');
    expect(values['processing.min_confidence']).toBe('0.7');
  });
});

describe('field rendering helpers', () => {
  const secret = ALL_FIELDS.find((field) => field.path === 'llm.api_key')!;
  const number = ALL_FIELDS.find((field) => field.path === 'llm.max_tokens')!;
  const float = ALL_FIELDS.find((field) => field.path === 'processing.min_confidence')!;
  const optnum = ALL_FIELDS.find((field) => field.path === 'processing.cleanup_retention_days')!;

  it('picks input types and steps', () => {
    expect(inputType(secret)).toBe('password');
    expect(inputType(number)).toBe('number');
    expect(inputType(float)).toBe('number');
    expect(inputType(optnum)).toBe('number');
    expect(inputStep(float)).toBe('0.01');
    expect(inputStep(number)).toBe('1');
  });

  it('describes secret placeholders from api key flags', () => {
    expect(secretPlaceholder(secret, { llm: true, transcribe: false })).toBe(
      'Configured — enter a new value to replace'
    );
    expect(secretPlaceholder(secret, { llm: false, transcribe: false })).toBe('Not set');
  });

  it('reads api key flags from the config', () => {
    expect(apiKeyFlags(baseConfig)).toEqual({ llm: true, transcribe: false });
  });
});

describe('buildPatch', () => {
  it('skips locked fields, omits blank secrets, and converts numbers', () => {
    const values = initialValues(baseConfig);
    values['llm.base_url'] = 'http://changed';
    values['llm.api_key'] = '   ';
    values['processing.cleanup_retention_days'] = '';
    values['llm.max_tokens'] = '1024';
    values['processing.min_confidence'] = '0.8';
    const result = buildPatch(values, new Set(['llm.base_url']));
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(getPath(result.patch, 'llm.base_url')).toBeUndefined();
      expect(getPath(result.patch, 'llm.api_key')).toBeUndefined();
      expect(getPath(result.patch, 'llm.max_tokens')).toBe(1024);
      expect(getPath(result.patch, 'processing.min_confidence')).toBe(0.8);
      expect(getPath(result.patch, 'processing.cleanup_retention_days')).toBeNull();
      expect(getPath(result.patch, 'processing.include_unprocessed')).toBe(true);
    }
  });

  it('includes a non-empty secret', () => {
    const values = initialValues(baseConfig);
    values['llm.api_key'] = ' new-secret ';
    const result = buildPatch(values, new Set());
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(getPath(result.patch, 'llm.api_key')).toBe('new-secret');
    }
  });

  it('reports a validation error for an invalid number', () => {
    const values = initialValues(baseConfig);
    values['llm.max_tokens'] = 'many';
    const result = buildPatch(values, new Set());
    expect(result).toEqual({ ok: false, error: 'Max tokens must be a number.' });
  });
});
