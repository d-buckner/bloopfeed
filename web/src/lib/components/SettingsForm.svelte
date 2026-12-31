<script lang="ts">
  import { untrack } from 'svelte';
  import { saveConfig } from '$lib/apiClient';
  import {
    GROUPS,
    apiKeyFlags,
    buildPatch,
    initialValues,
    inputStep,
    inputType,
    secretPlaceholder,
    type ApiKeyFlags,
    type FormValues
  } from '$lib/settings';
  import Icon from './Icon.svelte';

  let { config, locked }: { config: Record<string, unknown>; locked: string[] } = $props();

  type SaveState =
    | { kind: 'idle' }
    | { kind: 'saving' }
    | { kind: 'saved' }
    | { kind: 'error'; message: string };

  interface SettingsState {
    values: FormValues;
    locked: string[];
    flags: ApiKeyFlags;
    save: SaveState;
  }

  function createState(
    nextConfig: Record<string, unknown>,
    nextLocked: string[]
  ): SettingsState {
    return {
      values: initialValues(nextConfig),
      locked: nextLocked,
      flags: apiKeyFlags(nextConfig),
      save: { kind: 'idle' }
    };
  }

  let form = $state<SettingsState>(untrack(() => createState(config, locked)));
  let lockedSet = $derived(new Set(form.locked));

  function setValue(path: string, value: string | boolean) {
    form.values[path] = value;
    if (form.save.kind === 'saved' || form.save.kind === 'error') {
      form.save = { kind: 'idle' };
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (form.save.kind === 'saving') return;
    const result = buildPatch(form.values, lockedSet);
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
                    {#if lockedSet.has(field.path)}
                      <span class="env-tag">{field.env}</span>
                    {/if}
                  </span>
                  <input
                    type="checkbox"
                    checked={Boolean(form.values[field.path])}
                    disabled={lockedSet.has(field.path)}
                    onchange={(event) => setValue(field.path, event.currentTarget.checked)}
                  />
                  <span class="switch" aria-hidden="true"></span>
                </label>
              {:else}
                <div class="field {field.wide ? 'wide' : ''}">
                  <div class="field-top">
                    <label class="field-label" for={`setting-${field.path}`}>{field.label}</label>
                    {#if lockedSet.has(field.path)}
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
                      ? secretPlaceholder(field, form.flags)
                      : field.kind === 'optnum'
                        ? 'None'
                        : ''}
                    value={String(form.values[field.path] ?? '')}
                    disabled={lockedSet.has(field.path)}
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
