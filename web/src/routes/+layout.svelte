<script lang="ts">
  import type { Snippet } from 'svelte';
  import { page } from '$app/state';
  import '../app.css';

  let { children }: { children: Snippet } = $props();

  let pathname = $derived(page.url.pathname);
  let isLogin = $derived(pathname === '/login');
</script>

<svelte:head>
  <title>bloopfeed</title>
</svelte:head>

<div class="app-frame">
  {#if !isLogin}
    <header class="app-header">
      <a class="app-brand" href="/">bloopfeed</a>
      <nav class="app-nav" aria-label="Main">
        <a
          href="/"
          aria-current={pathname === '/' || pathname.startsWith('/feeds/') ? 'page' : undefined}
        >
          Feeds
        </a>
        <a href="/jobs" aria-current={pathname === '/jobs' ? 'page' : undefined}>Jobs</a>
        <a href="/settings" aria-current={pathname === '/settings' ? 'page' : undefined}>
          Settings
        </a>
      </nav>
    </header>
  {/if}
  <main class="app-main {isLogin ? 'login-main' : ''}">
    {@render children()}
  </main>
</div>
