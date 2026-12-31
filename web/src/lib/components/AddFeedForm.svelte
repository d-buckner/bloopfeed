<script lang="ts">
  import { invalidateAll } from '$app/navigation';

  let rssUrl = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const url = rssUrl.trim();
    if (!url) return;
    busy = true;
    error = null;
    try {
      const response = await fetch('/api/feeds', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ rss_url: url })
      });
      if (!response.ok) {
        const data = await response.json().catch(() => ({}));
        error = data.error ?? 'Could not add feed.';
        return;
      }
      rssUrl = '';
      await invalidateAll();
    } catch {
      error = 'Could not reach the server.';
    } finally {
      busy = false;
    }
  }
</script>

<form class="add-feed" onsubmit={submit}>
  <label class="sr-only" for="feed-rss-url">Podcast RSS URL</label>
  <div class="row">
    <input
      id="feed-rss-url"
      class="input"
      type="url"
      bind:value={rssUrl}
      placeholder="https://example.com/feed.xml"
      required
      disabled={busy}
    />
    <button class="btn btn-primary" type="submit" disabled={busy}>
      {busy ? 'Adding…' : 'Add feed'}
    </button>
  </div>
  {#if error}
    <p class="error-text" role="alert">{error}</p>
  {/if}
</form>

<style>
  .add-feed {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .input {
    min-width: 0;
  }
</style>
