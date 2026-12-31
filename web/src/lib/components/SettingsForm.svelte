<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { listEndpointModels, saveConfig } from '$lib/apiClient';
  import {
    GROUPS,
    buildPatch,
    createEndpoint,
    endpointLocked,
    initialEndpoints,
    initialValues,
    inputStep,
    inputType,
    modelOptions,
    type EndpointForm,
    type FieldDef,
    type FormValues,
    type TargetKind
  } from '$lib/settings';
  import Icon from './Icon.svelte';

  let { config, locked }: { config: Record<string, unknown>; locked: string[] } = $props();

  type SaveState =
    | { kind: 'idle' }
    | { kind: 'saving' }
    | { kind: 'saved' }
    | { kind: 'error'; message: string };

  type ModelsState =
    | { kind: 'idle' }
    | { kind: 'loading' }
    | { kind: 'ready'; models: string[] }
    | { kind: 'error'; message: string };

  interface SettingsState {
    values: FormValues;
    endpoints: EndpointForm[];
    locked: string[];
    models: Record<TargetKind, ModelsState>;
    save: SaveState;
  }

  function createState(
    nextConfig: Record<string, unknown>,
    nextLocked: string[]
  ): SettingsState {
    return {
      values: initialValues(nextConfig),
      endpoints: initialEndpoints(nextConfig),
      locked: nextLocked,
      models: { llm: { kind: 'idle' }, transcribe: { kind: 'idle' } },
      save: { kind: 'idle' }
    };
  }

  let form = $state<SettingsState>(untrack(() => createState(config, locked)));
  let lockedSet = $derived(new Set(form.locked));

  onMount(() => {
    for (const target of ['llm', 'transcribe'] as const) {
      if (shouldLoadModels(target)) void loadModels(target);
    }
  });

  function shouldLoadModels(target: TargetKind): boolean {
    const selected = String(form.values[`${target}.endpoint_id`] ?? '');
    return selected !== '' || endpointLocked(target, lockedSet);
  }

  function markDirty() {
    if (form.save.kind === 'saved' || form.save.kind === 'error') {
      form.save = { kind: 'idle' };
    }
  }

  function setValue(path: string, value: string | boolean) {
    form.values[path] = value;
    markDirty();
  }

  function fieldLocked(field: FieldDef): boolean {
    if (field.kind === 'endpoint' && field.target) {
      return endpointLocked(field.target, lockedSet);
    }
    return lockedSet.has(field.path);
  }

  function addEndpoint() {
    const id =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID()
        : `endpoint-${Date.now()}`;
    form.endpoints = [...form.endpoints, createEndpoint(id)];
    markDirty();
  }

  function updateEndpoint(id: string, key: 'name' | 'base_url' | 'api_key', value: string) {
    const endpoint = form.endpoints.find((item) => item.id === id);
    if (!endpoint) return;
    endpoint[key] = value;
    markDirty();
  }

  function removeEndpoint(id: string) {
    form.endpoints = form.endpoints.filter((item) => item.id !== id);
    for (const target of ['llm', 'transcribe'] as const) {
      if (form.values[`${target}.endpoint_id`] === id) {
        form.values[`${target}.endpoint_id`] = '';
        form.models[target] = { kind: 'idle' };
      }
    }
    markDirty();
  }

  async function loadModels(target: TargetKind) {
    const selectedId = String(form.values[`${target}.endpoint_id`] ?? '');
    const endpoint = form.endpoints.find((item) => item.id === selectedId);
    const payload: {
      target: TargetKind;
      endpoint_id?: string;
      base_url?: string;
      api_key?: string;
    } = { target };
    if (endpoint && !endpointLocked(target, lockedSet)) {
      payload.endpoint_id = endpoint.id;
      if (endpoint.base_url.trim()) payload.base_url = endpoint.base_url.trim();
      if (endpoint.api_key.trim()) payload.api_key = endpoint.api_key.trim();
    }
    form.models[target] = { kind: 'loading' };
    try {
      const models = await listEndpointModels(payload);
      form.models[target] = { kind: 'ready', models };
    } catch (cause) {
      form.models[target] = {
        kind: 'error',
        message: cause instanceof Error ? cause.message : 'Could not load models from the endpoint.'
      };
    }
  }

  function onEndpointChange(target: TargetKind, value: string) {
    setValue(`${target}.endpoint_id`, value);
    if (value === '' && !endpointLocked(target, lockedSet)) {
      form.models[target] = { kind: 'idle' };
      return;
    }
    void loadModels(target);
  }

  function modelInfo(field: FieldDef): {
    options: string[];
    hint: string;
    error: boolean;
    loading: boolean;
  } {
    const current = String(form.values[field.path] ?? '');
    if (!field.target) {
      return { options: current ? [current] : [], hint: '', error: false, loading: false };
    }
    const state = form.models[field.target];
    if (state.kind === 'loading') {
      return { options: current ? [current] : [], hint: 'Loading models…', error: false, loading: true };
    }
    if (state.kind === 'error') {
      return { options: current ? [current] : [], hint: state.message, error: true, loading: false };
    }
    if (state.kind === 'ready') {
      return {
        options: modelOptions(state.models, current),
        hint:
          state.models.length > 0
            ? `${state.models.length} models available`
            : 'No models found on this endpoint',
        error: false,
        loading: false
      };
    }
    return {
      options: current ? [current] : [],
      hint: current ? 'Select this endpoint to load its models' : 'Select an endpoint',
      error: false,
      loading: false
    };
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (form.save.kind === 'saving') return;
    const result = buildPatch(form.values, lockedSet, form.endpoints);
    if (!result.ok) {
      form.save = { kind: 'error', message: result.error };
      return;
    }
    form.save = { kind: 'saving' };
    try {
      const data = await saveConfig(result.patch);
      const nextConfig: Record<string, unknown> = data.config ?? config;
      form = createState(nextConfig, Array.isArray(data.locked) ? data.locked : form.locked);
      form.save = { kind: 'saved' };
      for (const target of ['llm', 'transcribe'] as const) {
        if (shouldLoadModels(target)) void loadModels(target);
      }
    } catch (cause) {
      form.save = {
        kind: 'error',
        message: cause instanceof Error ? cause.message : 'Could not save settings.'
      };
    }
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <div class="eyebrow">Configuration</div>
        <h1>Settings</h1>
        <p>
          Defaults load first, then the JSON patch in SQLite, then environment variables. Locked
          fields come from the environment.
        </p>
      </div>
      <button class="btn btn-primary" type="submit" form="settings-form" disabled={form.save.kind === 'saving'}>
        <Icon name="check" /> {form.save.kind === 'saving' ? 'Saving…' : 'Save changes'}
      </button>
    </div>

    {#if form.save.kind === 'error'}
      <p class="alert alert-error" role="alert">{form.save.message}</p>
    {/if}
    {#if form.save.kind === 'saved'}
      <p class="alert alert-success" role="status">Settings saved.</p>
    {/if}

    <form id="settings-form" class="settings-grid" onsubmit={submit}>
      <section class="card settings-card endpoints-card">
        <div class="settings-head">
          <span class="settings-icon"><Icon name="server" /></span>
          <div>
            <h2>Named endpoints</h2>
            <p>OpenAI-compatible servers shared by ad detection and transcription</p>
          </div>
        </div>

        {#if form.endpoints.length > 0}
          <div class="endpoint-list">
            {#each form.endpoints as endpoint (endpoint.id)}
              <div class="endpoint-row">
                <div class="endpoint-fields">
                  <div class="field">
                    <label class="field-label" for={`endpoint-name-${endpoint.id}`}>Name</label>
                    <input
                      id={`endpoint-name-${endpoint.id}`}
                      class="input"
                      type="text"
                      value={endpoint.name}
                      oninput={(event) =>
                        updateEndpoint(endpoint.id, 'name', event.currentTarget.value)}
                      placeholder="Local server"
                      autocomplete="off"
                    />
                  </div>
                  <div class="field">
                    <label class="field-label" for={`endpoint-url-${endpoint.id}`}>Base URL</label>
                    <input
                      id={`endpoint-url-${endpoint.id}`}
                      class="input mono"
                      type="url"
                      value={endpoint.base_url}
                      oninput={(event) =>
                        updateEndpoint(endpoint.id, 'base_url', event.currentTarget.value)}
                      placeholder="http://127.0.0.1:8080/v1"
                      autocomplete="off"
                    />
                  </div>
                  <div class="field">
                    <label class="field-label" for={`endpoint-key-${endpoint.id}`}>API key</label>
                    <input
                      id={`endpoint-key-${endpoint.id}`}
                      class="input"
                      type="password"
                      value={endpoint.api_key}
                      oninput={(event) =>
                        updateEndpoint(endpoint.id, 'api_key', event.currentTarget.value)}
                      placeholder={endpoint.api_key_set
                        ? 'Configured — enter a new value to replace'
                        : 'Not required'}
                      autocomplete="new-password"
                    />
                  </div>
                </div>
                <button
                  class="icon-btn remove-endpoint"
                  type="button"
                  aria-label={`Remove ${endpoint.name || 'endpoint'}`}
                  onclick={() => removeEndpoint(endpoint.id)}
                >
                  <Icon name="x" />
                </button>
              </div>
            {/each}
          </div>
        {:else}
          <p class="field-hint">
            Add a named OpenAI-compatible server, then pick it and a model for ad detection and
            transcription.
          </p>
        {/if}
        <button class="btn btn-compact add-endpoint" type="button" onclick={addEndpoint}>
          <Icon name="plus" /> Add endpoint
        </button>
      </section>

      {#each GROUPS as group (group.title)}
        <section class="card settings-card">
          <div class="settings-head">
            <span class="settings-icon"><Icon name={group.icon} /></span>
            <div>
              <h2>{group.title}</h2>
              <p>{group.description}</p>
            </div>
          </div>

          <div class="fields">
            {#each group.fields as field (field.path)}
              {#if field.kind === 'bool'}
                <label class="switch-row">
                  <span>
                    <span class="field-label">{field.label}</span>
                    {#if fieldLocked(field)}
                      <span class="env-tag">{field.env}</span>
                    {/if}
                  </span>
                  <input
                    type="checkbox"
                    checked={Boolean(form.values[field.path])}
                    disabled={fieldLocked(field)}
                    onchange={(event) => setValue(field.path, event.currentTarget.checked)}
                  />
                  <span class="switch" aria-hidden="true"></span>
                </label>
              {:else if field.kind === 'endpoint'}
                <div class="field {field.wide ? 'wide' : ''}">
                  <div class="field-top">
                    <label class="field-label" for={`setting-${field.path}`}>{field.label}</label>
                    {#if fieldLocked(field)}
                      <span class="env-tag">{field.env}</span>
                    {/if}
                  </div>
                  <select
                    id={`setting-${field.path}`}
                    class="input"
                    value={String(form.values[field.path] ?? '')}
                    disabled={fieldLocked(field)}
                    onchange={(event) =>
                      onEndpointChange(field.target!, event.currentTarget.value)}
                  >
                    <option value="">Default endpoint</option>
                    {#each form.endpoints as endpoint (endpoint.id)}
                      <option value={endpoint.id}>{endpoint.name || 'Unnamed endpoint'}</option>
                    {/each}
                  </select>
                </div>
              {:else if field.kind === 'model'}
                <div class="field {field.wide ? 'wide' : ''}">
                  <div class="field-top">
                    <label class="field-label" for={`setting-${field.path}`}>{field.label}</label>
                    <span class="field-top-actions">
                      {#if fieldLocked(field)}
                        <span class="env-tag">{field.env}</span>
                      {/if}
                      <button
                        class="icon-btn reload-btn"
                        type="button"
                        aria-label="Reload models"
                        title="Reload models"
                        onclick={() => loadModels(field.target!)}
                      >
                        <Icon name="refresh" />
                      </button>
                    </span>
                  </div>
                  <select
                    id={`setting-${field.path}`}
                    class="input mono"
                    value={String(form.values[field.path] ?? '')}
                    disabled={modelInfo(field).loading || fieldLocked(field)}
                    onchange={(event) => setValue(field.path, event.currentTarget.value)}
                  >
                    {#if modelInfo(field).options.length === 0}
                      <option value="">No models available</option>
                    {:else}
                      {#each modelInfo(field).options as model (model)}
                        <option value={model}>{model}</option>
                      {/each}
                    {/if}
                  </select>
                  <span class="model-hint {modelInfo(field).error ? 'error' : ''}">
                    {modelInfo(field).hint}
                  </span>
                </div>
              {:else}
                <div class="field {field.wide ? 'wide' : ''}">
                  <div class="field-top">
                    <label class="field-label" for={`setting-${field.path}`}>{field.label}</label>
                    {#if fieldLocked(field)}
                      <span class="env-tag">{field.env}</span>
                    {/if}
                  </div>
                  <input
                    id={`setting-${field.path}`}
                    class="input {field.kind === 'secret' ? '' : 'mono'}"
                    type={inputType(field)}
                    step={inputStep(field)}
                    min={field.kind === 'number' || field.kind === 'float' || field.kind === 'optnum'
                      ? '0'
                      : undefined}
                    autocomplete={field.kind === 'secret' ? 'new-password' : undefined}
                    placeholder={field.kind === 'secret'
                      ? 'Configured — enter a new value to replace'
                      : field.kind === 'optnum'
                        ? 'None'
                        : ''}
                    value={String(form.values[field.path] ?? '')}
                    disabled={fieldLocked(field)}
                    oninput={(event) => setValue(field.path, event.currentTarget.value)}
                  />
                </div>
              {/if}
            {/each}
          </div>
        </section>
      {/each}
    </form>
  </div>
</div>

<style>
  .page {
    height: 100%;
    overflow-y: auto;
  }

  .page-inner {
    max-width: 1040px;
    margin: 0 auto;
    padding: 28px 30px 48px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .page-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .page-head h1 {
    font-size: 26px;
    line-height: 32px;
    font-weight: 600;
    letter-spacing: -0.025em;
    margin-top: 3px;
  }

  .page-head p {
    margin-top: 4px;
    font-size: 13px;
    color: var(--muted);
    max-width: 62ch;
  }

  .settings-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
    align-items: start;
  }

  .settings-card {
    padding: 18px 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .settings-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .settings-icon {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: var(--accent-soft);
    color: var(--accent-bright);
    border: 1px solid rgba(37, 99, 235, 0.22);
    flex: none;
  }

  .settings-head h2 {
    font-size: 14px;
    font-weight: 600;
    line-height: 20px;
  }

  .settings-head p {
    font-size: 11.5px;
    color: var(--faint);
    margin-top: 1px;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .field.wide {
    grid-column: 1 / -1;
  }

  .field-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .field-label {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
  }

  .env-tag {
    font-family: var(--font-mono);
    font-size: 9.5px;
    color: var(--faint);
    background: var(--surface-muted);
    border: 1px solid var(--hairline);
    border-radius: 4px;
    padding: 1px 5px;
    white-space: nowrap;
  }

  .switch-row {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    cursor: pointer;
  }

  .switch-row input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .switch {
    flex: none;
    width: 36px;
    height: 20px;
    border-radius: 999px;
    background: var(--hairline-strong);
    position: relative;
    transition: background-color 140ms ease;
  }

  .switch::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.35);
    transition: transform 140ms ease;
  }

  .switch-row input:checked + .switch {
    background: var(--accent);
  }

  .switch-row input:checked + .switch::after {
    transform: translateX(16px);
  }

  .switch-row input:focus-visible + .switch {
    box-shadow: var(--shadow-ring);
  }

  .switch-row input:disabled + .switch {
    opacity: 0.5;
  }

  .switch-row .env-tag {
    display: inline-block;
    margin-top: 2px;
  }

  .settings-card.endpoints-card {
    grid-column: 1 / -1;
  }

  .endpoint-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .endpoint-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-control);
    background: var(--surface-muted);
  }

  .endpoint-fields {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr);
    gap: 10px;
  }

  .remove-endpoint {
    width: 32px;
    height: 32px;
    margin-top: 18px;
    flex: none;
  }

  .add-endpoint {
    align-self: flex-start;
  }

  .reload-btn {
    width: 26px;
    height: 26px;
    flex: none;
  }

  .reload-btn :global(.icon) {
    width: 13px;
    height: 13px;
  }

  .field-top-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .model-hint {
    font-size: 11px;
    line-height: 15px;
    color: var(--faint);
  }

  .model-hint.error {
    color: var(--danger);
  }

  select.input {
    appearance: auto;
  }

  @media (max-width: 720px) {
    .endpoint-fields {
      grid-template-columns: 1fr;
    }

    .remove-endpoint {
      margin-top: 0;
    }
  }

  @media (max-width: 1023px) {
    .settings-grid {
      grid-template-columns: 1fr;
    }

    .page-inner {
      padding: 20px 16px 40px;
    }
  }

  @media (max-width: 720px) {
    .fields {
      grid-template-columns: 1fr;
    }
  }
</style>
