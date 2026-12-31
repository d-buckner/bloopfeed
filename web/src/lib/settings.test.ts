import { describe, expect, it } from 'vitest';
import {
  ALL_FIELDS,
  GROUPS,
  buildEndpointsPatch,
  buildPatch,
  createEndpoint,
  endpointLocked,
  getPath,
  initialEndpoints,
  initialValues,
  inputStep,
  inputType,
  modelOptions,
  setPath,
  validateEndpoints
} from './settings';

const baseConfig = {
  endpoints: [
    { id: 'local', name: 'Local server', base_url: 'http://local/v1', api_key: null, api_key_set: true }
  ],
  llm: {
    endpoint_id: 'local',
    model: 'qwen',
    max_tokens: 512,
    timeout_secs: 120,
    max_retries: 2
  },
  transcribe: {
    endpoint_id: 'local',
    model: 'whisper',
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
  }
};

describe('settings groups', () => {
  it('covers the endpoint-driven sections without a Server card', () => {
    expect(GROUPS.map((group) => group.title)).toEqual([
      'Ad detection',
      'Transcription',
      'Processing'
    ]);
    expect(ALL_FIELDS.length).toBe(GROUPS.reduce((sum, group) => sum + group.fields.length, 0));
    expect(ALL_FIELDS.some((field) => field.path.startsWith('auth.'))).toBe(false);
    expect(ALL_FIELDS.some((field) => field.path === 'base_url')).toBe(false);
  });

  it('uses endpoint and model fields for LLM and transcription', () => {
    const ad = GROUPS[0]!;
    const stt = GROUPS[1]!;
    expect(ad.fields.find((field) => field.path === 'llm.endpoint_id')?.kind).toBe('endpoint');
    expect(ad.fields.find((field) => field.path === 'llm.model')?.kind).toBe('model');
    expect(stt.fields.find((field) => field.path === 'transcribe.endpoint_id')?.kind).toBe('endpoint');
    expect(stt.fields.find((field) => field.path === 'transcribe.model')?.kind).toBe('model');
  });
});

describe('config path helpers', () => {
  it('reads nested values', () => {
    expect(getPath(baseConfig, 'llm.model')).toBe('qwen');
    expect(getPath(baseConfig, 'missing.path')).toBeUndefined();
  });

  it('writes nested values and creates missing objects', () => {
    const target: Record<string, unknown> = {};
    setPath(target, 'llm.model', 'qwen');
    expect(target).toEqual({ llm: { model: 'qwen' } });
  });
});

describe('initialValues', () => {
  it('converts config into form values', () => {
    const values = initialValues(baseConfig);
    expect(values['llm.endpoint_id']).toBe('local');
    expect(values['llm.model']).toBe('qwen');
    expect(values['processing.include_unprocessed']).toBe(true);
    expect(values['processing.cleanup_retention_days']).toBe('');
    expect(values['processing.min_confidence']).toBe('0.7');
  });
});

describe('initialEndpoints', () => {
  it('reads endpoint rows and hides secrets', () => {
    expect(initialEndpoints(baseConfig)).toEqual([
      {
        id: 'local',
        name: 'Local server',
        base_url: 'http://local/v1',
        api_key: '',
        api_key_set: true
      }
    ]);
  });

  it('returns an empty list when no endpoints are stored', () => {
    expect(initialEndpoints({})).toEqual([]);
    expect(initialEndpoints({ endpoints: 'bad' })).toEqual([]);
  });
});

describe('endpoint helpers', () => {
  it('creates a blank endpoint with a generated id', () => {
    expect(createEndpoint('abc')).toEqual({
      id: 'abc',
      name: '',
      base_url: '',
      api_key: '',
      api_key_set: false
    });
  });

  it('builds the patch and omits blank api keys so stored keys remain', () => {
    const endpoints = [
      { id: 'local', name: ' Local ', base_url: ' http://local/v1 ', api_key: '', api_key_set: true },
      { id: 'new', name: 'New', base_url: 'http://new/v1', api_key: ' new-key ', api_key_set: false }
    ];
    expect(buildEndpointsPatch(endpoints)).toEqual([
      { id: 'local', name: 'Local', base_url: 'http://local/v1' },
      { id: 'new', name: 'New', base_url: 'http://new/v1', api_key: 'new-key' }
    ]);
  });

  it('validates required fields, URL format, and unique names', () => {
    expect(validateEndpoints([])).toBeNull();
    expect(validateEndpoints([createEndpoint('a')])).toBe('Endpoint 1 needs a name.');
    expect(
      validateEndpoints([
        { id: 'a', name: 'Local', base_url: 'ftp://bad', api_key: '', api_key_set: false }
      ])
    ).toBe('Local needs an http or https base URL.');
    expect(
      validateEndpoints([
        { id: 'a', name: 'Local', base_url: 'http://a/v1', api_key: '', api_key_set: false },
        { id: 'b', name: 'local', base_url: 'http://b/v1', api_key: '', api_key_set: false }
      ])
    ).toBe('Endpoint names must be unique.');
  });

  it('detects env-locked endpoints per role', () => {
    expect(endpointLocked('llm', new Set(['llm.base_url']))).toBe(true);
    expect(endpointLocked('llm', new Set(['llm.api_key']))).toBe(true);
    expect(endpointLocked('llm', new Set(['transcribe.base_url']))).toBe(false);
  });

  it('keeps the current model option when the endpoint does not list it', () => {
    expect(modelOptions(['a', 'b'], 'old')).toEqual(['old', 'a', 'b']);
    expect(modelOptions(['a', 'b'], 'a')).toEqual(['a', 'b']);
    expect(modelOptions(['a'], '')).toEqual(['a']);
  });
});

describe('field rendering helpers', () => {
  const number = ALL_FIELDS.find((field) => field.path === 'llm.max_tokens')!;
  const float = ALL_FIELDS.find((field) => field.path === 'processing.min_confidence')!;
  const optnum = ALL_FIELDS.find((field) => field.path === 'processing.cleanup_retention_days')!;

  it('picks input types and steps', () => {
    expect(inputType(number)).toBe('number');
    expect(inputType(float)).toBe('number');
    expect(inputType(optnum)).toBe('number');
    expect(inputStep(float)).toBe('0.01');
    expect(inputStep(number)).toBe('1');
  });
});

describe('buildPatch', () => {
  it('skips locked fields, converts numbers, and includes endpoints', () => {
    const values = initialValues(baseConfig);
    values['llm.endpoint_id'] = 'local';
    values['processing.cleanup_retention_days'] = '';
    values['llm.max_tokens'] = '1024';
    values['processing.min_confidence'] = '0.8';
    const endpoints = initialEndpoints(baseConfig);
    const result = buildPatch(values, new Set(['llm.max_tokens']), endpoints);
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(getPath(result.patch, 'llm.endpoint_id')).toBe('local');
      expect(getPath(result.patch, 'llm.max_tokens')).toBeUndefined();
      expect(getPath(result.patch, 'processing.min_confidence')).toBe(0.8);
      expect(getPath(result.patch, 'processing.cleanup_retention_days')).toBeNull();
      expect(getPath(result.patch, 'processing.include_unprocessed')).toBe(true);
      expect(getPath(result.patch, 'endpoints.0.id')).toBe('local');
      expect(getPath(result.patch, 'endpoints.0.api_key')).toBeUndefined();
    }
  });

  it('clears an empty endpoint selection to null', () => {
    const values = initialValues(baseConfig);
    values['llm.endpoint_id'] = '';
    const result = buildPatch(values, new Set());
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(getPath(result.patch, 'llm.endpoint_id')).toBeNull();
    }
  });

  it('reports a validation error for an invalid number', () => {
    const values = initialValues(baseConfig);
    values['llm.max_tokens'] = 'many';
    const result = buildPatch(values, new Set());
    expect(result).toEqual({ ok: false, error: 'Max tokens must be a number.' });
  });

  it('reports endpoint validation errors before saving', () => {
    const values = initialValues(baseConfig);
    const endpoints = [createEndpoint('a')];
    const result = buildPatch(values, new Set(), endpoints);
    expect(result).toEqual({ ok: false, error: 'Endpoint 1 needs a name.' });
  });
});
