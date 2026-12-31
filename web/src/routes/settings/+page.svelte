<script lang="ts">
  import SettingsForm from '$lib/components/SettingsForm.svelte';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();
</script>

<SettingsForm config={data.config} locked={data.locked} />
