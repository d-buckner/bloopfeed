<script lang="ts">
  import { untrack } from 'svelte';

  type FieldKind = 'text' | 'secret' | 'number' | 'float' | 'bool' | 'optnum';

  interface FieldDef {
    path: string;
    label: string;
    kind: FieldKind;
    env: string;
    nullable?: boolean;
  }

  interface GroupDef {
    title: string;
    fields: FieldDef[];
  }

  const GROUPS: GroupDef[] = [
    {
      title: 'LLM',
      fields: [
        { path: 'llm.base_url', label: 'Base URL', kind: 'text', env: 'BLOOPFEED_LLM_BASE_URL' },
        { path: 'llm.api_key', label: 'API key', kind: 'secret', env: 'BLOOPFEED_LLM_API_KEY' },
        { path: 'llm.model', label: 'Model', kind: 'text', env: 'BLOOPFEED_LLM_MODEL' },
        { path: 'llm.max_tokens', label: 'Max tokens', kind: 'number', env: 'BLOOPFEED_LLM_MAX_TOKENS' },
        {
          path: 'llm.timeout_secs',
          label: 'Timeout (seconds)',
          kind: 'number',
          env: 'BLOOPFEED_LLM_TIMEOUT_SECS'
        },
        { path: 'llm.max_retries', label: 'Max retries', kind: 'number', env: 'BLOOPFEED_LLM_MAX_RETRIES' }
      ]
    },
    {
      title: 'Transcription',
      fields: [
        {
          path: 'transcribe.base_url',
          label: 'Base URL',
          kind: 'text',
          env: 'BLOOPFEED_TRANSCRIBE_BASE_URL'
        },
        {
          path: 'transcribe.api_key',
          label: 'API key',
          kind: 'secret',
          env: 'BLOOPFEED_TRANSCRIBE_API_KEY'
        },
        { path: 'transcribe.model', label: 'Model', kind: 'text', env: 'BLOOPFEED_TRANSCRIBE_MODEL' },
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
        { path: 'processing.fade_ms', label: 'Fade (ms)', kind: 'number', env: 'BLOOPFEED_FADE_MS' },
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

  const ALL_FIELDS = GROUPS.flatMap((group) => group.fields);

  function getPath(source: unknown, path: string): unknown {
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

  function setPath(target: Record<string, unknown>, path: string, value: unknown) {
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

  function initialValues(config: Record<string, unknown>): Record<string, string | boolean> {
    const values: Record<string, string | boolean> = {};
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

  let { config, locked }: { config: Record<string, unknown>; locked: string[] } = $props();

  let values = $state<Record<string, string | boolean>>(
    untrack(() => initialValues(config))
  );
  let lockedPaths = $state<string[]>(untrack(() => locked));
  let apiKeySet = $state(
    untrack(() => ({
      llm: Boolean(getPath(config, 'llm.api_key_set')),
      transcribe: Boolean(getPath(config, 'transcribe.api_key_set'))
    }))
  );
  let busy = $state(false);
  let error = $state<string | null>(null);
  let saved = $state(false);

  let lockedSet = $derived(new Set(lockedPaths));

  function setValue(path: string, value: string | boolean) {
    values[path] = value;
    saved = false;
  }

  function secretPlaceholder(field: FieldDef): string {
    const provider = field.path.startsWith('llm.')
      ? apiKeySet.llm
      : field.path.startsWith('transcribe.')
        ? apiKeySet.transcribe
        : false;
    return provider ? 'Configured — enter a new value to replace' : 'Not set';
  }

  function inputType(field: FieldDef): string {
    if (field.kind === 'secret') return 'password';
    if (field.kind === 'number' || field.kind === 'float' || field.kind === 'optnum') {
      return 'number';
    }
    return 'text';
  }

  function inputStep(field: FieldDef): string | undefined {
    if (field.kind === 'float') return '0.01';
    if (field.kind === 'number' || field.kind === 'optnum') return '1';
    return undefined;
  }

  function buildPatch(): Record<string, unknown> | null {
    const patch: Record<string, unknown> = {};
    for (const field of ALL_FIELDS) {
      if (lockedSet.has(field.path)) continue;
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
          error = `${field.label} must be a number.`;
          return null;
        }
        const number = Number(text);
        if (!Number.isFinite(number)) {
          error = `${field.label} must be a number.`;
          return null;
        }
        setPath(patch, field.path, number);
        continue;
      }
      setPath(patch, field.path, field.nullable && text === '' ? null : text);
    }
    return patch;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    saved = false;
    const patch = buildPatch();
    if (!patch) return;
    busy = true;
    try {
      const response = await fetch('/api/config', {
        method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(patch)
      });
      const data = await response.json().catch(() => ({}));
      if (!response.ok) {
        error = data.error ?? 'Could not save settings.';
        return;
      }
      const nextConfig: Record<string, unknown> = data.config ?? config;
      if (Array.isArray(data.locked)) lockedPaths = data.locked;
      values = initialValues(nextConfig);
      apiKeySet = {
        llm: Boolean(getPath(nextConfig, 'llm.api_key_set')),
        transcribe: Boolean(getPath(nextConfig, 'transcribe.api_key_set'))
      };
      saved = true;
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busy = false;
    }
  }
</script>

<form class="settings" onsubmit={submit}>
  {#each GROUPS as group (group.title)}
    <section class="card settings-group">
      <h2>{group.title}</h2>
      <div class="fields">
        {#each group.fields as field (field.path)}
          {#if field.kind === 'bool'}
            <div class="field">
              <label class="checkbox-field">
                <input
                  type="checkbox"
                  checked={Boolean(values[field.path])}
                  disabled={lockedSet.has(field.path)}
                  onchange={(event) => setValue(field.path, event.currentTarget.checked)}
                />
                <span>{field.label}</span>
              </label>
              {#if lockedSet.has(field.path)}
                <span class="field-hint">Locked by {field.env}</span>
              {/if}
            </div>
          {:else}
            <div class="field">
              <label class="label" for={`setting-${field.path}`}>
                {field.label}
                {#if lockedSet.has(field.path)}
                  <span class="field-hint">· Locked by {field.env}</span>
                {/if}
              </label>
              <input
                id={`setting-${field.path}`}
                class="input"
                type={inputType(field)}
                step={inputStep(field)}
                min={field.kind === 'number' || field.kind === 'float' || field.kind === 'optnum'
                  ? '0'
                  : undefined}
                autocomplete={field.kind === 'secret' ? 'new-password' : undefined}
                placeholder={field.kind === 'secret'
                  ? secretPlaceholder(field)
                  : field.kind === 'optnum'
                    ? 'None'
                    : ''}
                value={String(values[field.path] ?? '')}
                disabled={lockedSet.has(field.path)}
                oninput={(event) => setValue(field.path, event.currentTarget.value)}
              />
            </div>
          {/if}
        {/each}
      </div>
    </section>
  {/each}

  <div class="settings-actions">
    <button class="btn btn-primary" type="submit" disabled={busy}>
      {busy ? 'Saving…' : 'Save settings'}
    </button>
    {#if error}
      <p class="error-text" role="alert">{error}</p>
    {/if}
    {#if saved}
      <p class="alert alert-success" role="status">Settings saved.</p>
    {/if}
  </div>
</form>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .settings-group {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 12px;
  }

  .checkbox-field {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    cursor: pointer;
  }

  .checkbox-field input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
  }

  .settings-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
  }

  .settings-actions p {
    margin: 0;
  }
</style>
