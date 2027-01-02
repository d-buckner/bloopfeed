<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { page } from '$app/state';
  import Player from '$lib/components/Player.svelte';
  import Toast from '$lib/components/Toast.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import '../app.css';

  let { data, children }: { data: { username: string | null; workerOnline: boolean; activeJobs: number }; children: Snippet } =
    $props();

  let pathname = $derived(page.url.pathname);
  let isLogin = $derived(pathname === '/login');
  let theme = $state<'dark' | 'light'>('dark');

  onMount(() => {
    theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
  });

  function toggleTheme() {
    theme = theme === 'dark' ? 'light' : 'dark';
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem('bf-theme', theme);
    } catch {
      // ignore storage failures
    }
  }
</script>

<svelte:head>
  <title>bloopfeed — ad-free podcasts</title>
</svelte:head>

<div class="app-frame">
  {#if !isLogin}
    <header class="app-header">
      <a class="brand" href="/" aria-label="bloopfeed">
        <span class="brand-mark">
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.4"
            stroke-linecap="round"
            aria-hidden="true"
          ><path d="M5 10v4M9 7v10M13 4v16M17 8v8M21 10v4" /></svg>
        </span>
        <span>bloopfeed</span>
        <span class="brand-tag">AD-FREE</span>
      </a>

      <nav class="app-nav" aria-label="Primary">
        <a
          href="/"
          aria-current={pathname === '/' || pathname.startsWith('/feeds/') ? 'page' : undefined}
        >
          Podcasts
        </a>
        <a href="/discover" aria-current={pathname === '/discover' ? 'page' : undefined}>
          Discover
        </a>
        <a href="/jobs" aria-current={pathname === '/jobs' ? 'page' : undefined}>
          Activity
          {#if data.activeJobs > 0}
            <span class="nav-badge" title={`${data.activeJobs} active jobs`}>{data.activeJobs}</span>
          {/if}
        </a>
        <a href="/settings" aria-current={pathname === '/settings' ? 'page' : undefined}>
          Settings
        </a>
      </nav>

      <div class="header-spacer"></div>

      {#if data.workerOnline}
        <span class="worker-status"><span class="live-dot"></span> Worker online</span>
      {/if}
      <button class="icon-btn" type="button" aria-label="Switch theme" onclick={toggleTheme}>
        <Icon name={theme === 'dark' ? 'sun' : 'moon'} />
      </button>
      {#if data.username}
        <div class="avatar" title={data.username}>{data.username.slice(0, 1).toUpperCase()}</div>
      {/if}
    </header>
  {/if}
  <main class="app-main {isLogin ? 'login-main' : ''}">
    {@render children()}
  </main>
  {#if !isLogin}
    <Player />
  {/if}
</div>

<Toast />
