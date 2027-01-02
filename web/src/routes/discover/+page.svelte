<script lang="ts">
  import DiscoverWorkspace from '$lib/components/DiscoverWorkspace.svelte';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();
</script>

<DiscoverWorkspace shows={data.shows} feeds={data.feeds} />
