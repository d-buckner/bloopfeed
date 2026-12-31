<script lang="ts">
  import SettingsForm from '$lib/components/SettingsForm.svelte';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();
</script>

<div class="settings-page">
  <h1>Settings</h1>
  <SettingsForm config={data.config} locked={data.locked} />
</div>

<style>
  .settings-page {
    height: 100%;
    overflow-y: auto;
    max-width: 900px;
    margin: 0 auto;
    padding: 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>
