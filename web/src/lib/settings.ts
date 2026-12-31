export type FieldKind = 'text' | 'secret' | 'number' | 'float' | 'bool' | 'optnum';

export interface FieldDef {
  path: string;
  label: string;
  kind: FieldKind;
  env: string;
  nullable?: boolean;
  wide?: boolean;
}

export interface GroupDef {
  title: string;
  description: string;
  icon: string;
  fields: FieldDef[];
}

export interface ApiKeyFlags {
  llm: boolean;
  transcribe: boolean;
}

export type FormValues = Record<string, string | boolean>;

export type PatchResult =
  | { ok: true; patch: Record<string, unknown> }
  | { ok: false; error: string };

export const GROUPS: GroupDef[] = [
  {
    title: 'Ad detection',
    description: 'OpenAI-compatible chat completions endpoint',
    icon: 'spark',
    fields: [
      {
        path: 'llm.base_url',
        label: 'Base URL',
        kind: 'text',
        env: 'BLOOPFEED_LLM_BASE_URL',
        wide: true
      },
      { path: 'llm.api_key', label: 'API key', kind: 'secret', env: 'BLOOPFEED_LLM_API_KEY' },
      { path: 'llm.model', label: 'Model', kind: 'text', env: 'BLOOPFEED_LLM_MODEL' },
      {
        path: 'llm.max_tokens',
        label: 'Max tokens',
        kind: 'number',
        env: 'BLOOPFEED_LLM_MAX_TOKENS'
      },
      {
        path: 'llm.timeout_secs',
        label: 'Timeout (seconds)',
        kind: 'number',
        env: 'BLOOPFEED_LLM_TIMEOUT_SECS'
      },
      {
        path: 'llm.max_retries',
        label: 'Max retries',
        kind: 'number',
        env: 'BLOOPFEED_LLM_MAX_RETRIES'
      }
    ]
  },
  {
    title: 'Transcription',
    description: 'OpenAI-compatible speech to text endpoint',
    icon: 'mic',
    fields: [
      {
        path: 'transcribe.base_url',
        label: 'Base URL',
        kind: 'text',
        env: 'BLOOPFEED_TRANSCRIBE_BASE_URL',
        wide: true
      },
      {
        path: 'transcribe.api_key',
        label: 'API key',
        kind: 'secret',
        env: 'BLOOPFEED_TRANSCRIBE_API_KEY'
      },
      {
        path: 'transcribe.model',
        label: 'Model',
        kind: 'text',
        env: 'BLOOPFEED_TRANSCRIBE_MODEL'
      },
      {
        path: 'transcribe.language',
        label: 'Language',
        kind: 'text',
        env: 'BLOOPFEED_TRANSCRIBE_LANGUAGE',
        nullable: true
      },
      {
        path: 'transcribe.timeout_secs',
        label: 'Timeout (seconds)',
        kind: 'number',
        env: 'BLOOPFEED_TRANSCRIBE_TIMEOUT_SECS'
      },
      {
        path: 'transcribe.chunk_mb',
        label: 'Chunk size (MB)',
        kind: 'number',
        env: 'BLOOPFEED_TRANSCRIBE_CHUNK_MB'
      }
    ]
  },
  {
    title: 'Processing',
    description: 'Ad merge rules and FFmpeg cut behaviour',
    icon: 'scissors',
    fields: [
      {
        path: 'processing.chunk_segments',
        label: 'Chunk segments',
        kind: 'number',
        env: 'BLOOPFEED_CHUNK_SEGMENTS'
      },
      {
        path: 'processing.overlap_segments',
        label: 'Overlap segments',
        kind: 'number',
        env: 'BLOOPFEED_OVERLAP_SEGMENTS'
      },
      {
        path: 'processing.min_confidence',
        label: 'Minimum confidence',
        kind: 'float',
        env: 'BLOOPFEED_MIN_CONFIDENCE'
      },
      {
        path: 'processing.min_ad_length_secs',
        label: 'Minimum ad length (seconds)',
        kind: 'float',
        env: 'BLOOPFEED_MIN_AD_LENGTH_SECS'
      },
      {
        path: 'processing.merge_gap_secs',
        label: 'Merge gap (seconds)',
        kind: 'float',
        env: 'BLOOPFEED_MERGE_GAP_SECS'
      },
      {
        path: 'processing.fade_ms',
        label: 'Fade (ms)',
        kind: 'number',
        env: 'BLOOPFEED_FADE_MS'
      },
      {
        path: 'processing.include_unprocessed',
        label: 'Include unprocessed episodes in RSS',
        kind: 'bool',
        env: 'BLOOPFEED_INCLUDE_UNPROCESSED'
      },
      {
        path: 'processing.auto_whitelist_new_episodes',
        label: 'Auto-whitelist new episodes',
        kind: 'bool',
        env: 'BLOOPFEED_AUTO_WHITELIST_NEW_EPISODES'
      },
      {
        path: 'processing.archive_episodes_to_whitelist',
        label: 'Archive episodes to whitelist',
        kind: 'number',
        env: 'BLOOPFEED_ARCHIVE_EPISODES'
      },
      {
        path: 'processing.feed_refresh_minutes',
        label: 'Feed refresh (minutes)',
        kind: 'number',
        env: 'BLOOPFEED_FEED_REFRESH_MINUTES'
      },
      {
        path: 'processing.cleanup_retention_days',
        label: 'Cleanup retention (days)',
        kind: 'optnum',
        env: 'BLOOPFEED_CLEANUP_RETENTION_DAYS',
        nullable: true
      }
    ]
  },
  {
    title: 'Server',
    description: 'Public URLs, storage, and access control',
    icon: 'server',
    fields: [
      { path: 'base_url', label: 'Base URL', kind: 'text', env: 'BLOOPFEED_BASE_URL' },
      { path: 'data_dir', label: 'Data directory', kind: 'text', env: 'BLOOPFEED_DATA_DIR' },
      {
        path: 'auth.required',
        label: 'Require login',
        kind: 'bool',
        env: 'BLOOPFEED_REQUIRE_AUTH'
      },
      {
        path: 'auth.admin_username',
        label: 'Admin username',
        kind: 'text',
        env: 'BLOOPFEED_ADMIN_USERNAME'
      }
    ]
  }
];

export const ALL_FIELDS: FieldDef[] = GROUPS.flatMap((group) => group.fields);

export function getPath(source: unknown, path: string): unknown {
  let current: unknown = source;
  for (const part of path.split('.')) {
    if (current && typeof current === 'object' && part in current) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return undefined;
    }
  }
  return current;
}

export function setPath(target: Record<string, unknown>, path: string, value: unknown): void {
  const parts = path.split('.');
  const last = parts.pop();
  if (!last) return;
  let current = target;
  for (const part of parts) {
    const next = current[part];
    if (!next || typeof next !== 'object') {
      current[part] = {};
    }
    current = current[part] as Record<string, unknown>;
  }
  current[last] = value;
}

export function initialValues(config: Record<string, unknown>): FormValues {
  const values: FormValues = {};
  for (const field of ALL_FIELDS) {
    if (field.kind === 'secret') {
      values[field.path] = '';
      continue;
    }
    const value = getPath(config, field.path);
    values[field.path] =
      field.kind === 'bool'
        ? Boolean(value)
        : value === null || value === undefined
          ? ''
          : String(value);
  }
  return values;
}

export function apiKeyFlags(config: Record<string, unknown>): ApiKeyFlags {
  return {
    llm: Boolean(getPath(config, 'llm.api_key_set')),
    transcribe: Boolean(getPath(config, 'transcribe.api_key_set'))
  };
}

export function secretPlaceholder(field: FieldDef, flags: ApiKeyFlags): string {
  const provider = field.path.startsWith('llm.')
    ? flags.llm
    : field.path.startsWith('transcribe.')
      ? flags.transcribe
      : false;
  return provider ? 'Configured — enter a new value to replace' : 'Not set';
}

export function inputType(field: FieldDef): string {
  if (field.kind === 'secret') return 'password';
  if (field.kind === 'number' || field.kind === 'float' || field.kind === 'optnum') {
    return 'number';
  }
  return 'text';
}

export function inputStep(field: FieldDef): string | undefined {
  if (field.kind === 'float') return '0.01';
  if (field.kind === 'number' || field.kind === 'optnum') return '1';
  return undefined;
}

export function buildPatch(values: FormValues, locked: Set<string>): PatchResult {
  const patch: Record<string, unknown> = {};
  for (const field of ALL_FIELDS) {
    if (locked.has(field.path)) continue;
    const raw = values[field.path];
    if (field.kind === 'secret') {
      const secret = typeof raw === 'string' ? raw.trim() : '';
      if (secret) setPath(patch, field.path, secret);
      continue;
    }
    if (field.kind === 'bool') {
      setPath(patch, field.path, Boolean(raw));
      continue;
    }
    const text = typeof raw === 'string' ? raw.trim() : String(raw ?? '');
    if (field.kind === 'number' || field.kind === 'float' || field.kind === 'optnum') {
      if (text === '') {
        if (field.kind === 'optnum') {
          setPath(patch, field.path, null);
          continue;
        }
        return { ok: false, error: `${field.label} must be a number.` };
      }
      const number = Number(text);
      if (!Number.isFinite(number)) {
        return { ok: false, error: `${field.label} must be a number.` };
      }
      setPath(patch, field.path, number);
      continue;
    }
    setPath(patch, field.path, field.nullable && text === '' ? null : text);
  }
  return { ok: true, patch };
}
