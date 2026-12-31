<script lang="ts">
  import { goto } from '$app/navigation';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  let username = $state('');
  let password = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      const response = await fetch('/api/login', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ username, password })
      });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Login failed.';
        return;
      }
      await goto('/');
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head>
  <title>Login · bloopfeed</title>
</svelte:head>

<div class="login-wrap">
  <div class="card login-card">
    <div>
      <h1>Sign in</h1>
      {#if data.me.local_login_enabled}
        <p class="muted">Enter your bloopfeed account.</p>
      {:else}
        <p class="muted">Use your single sign-on account.</p>
      {/if}
    </div>
    {#if data.ssoError}
      <p class="alert alert-error" role="alert">Single sign-on failed. Try again.</p>
    {/if}
    {#if data.me.sso.enabled}
      <a class="btn btn-primary" href={data.me.sso.login_url} data-sveltekit-reload>{data.me.sso.button_label}</a>
    {/if}
    {#if data.me.local_login_enabled}
      <form method="post" action="/api/login" onsubmit={submit}>
        <div class="form-stack">
          <div class="field">
            <label class="label" for="username">Username</label>
            <input
              id="username"
              name="username"
              class="input"
              type="text"
              autocomplete="username"
              bind:value={username}
              required
              disabled={busy}
            />
          </div>
          <div class="field">
            <label class="label" for="password">Password</label>
            <input
              id="password"
              name="password"
              class="input"
              type="password"
              autocomplete="current-password"
              bind:value={password}
              required
              disabled={busy}
            />
          </div>
        </div>
        {#if error}
          <p class="alert alert-error" role="alert">{error}</p>
        {/if}
        <button class="btn btn-primary" type="submit" disabled={busy}>
          {busy ? 'Signing in…' : 'Sign in'}
        </button>
      </form>
    {/if}
  </div>
</div>

<style>
  .login-wrap {
    width: 100%;
    display: grid;
    place-items: center;
    padding: 24px;
  }

  .login-card :global(form) {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  a.btn {
    text-decoration: none;
  }
</style>
