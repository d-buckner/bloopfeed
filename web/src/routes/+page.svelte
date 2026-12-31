<script lang="ts">
  import FeedWorkspace from '$lib/components/FeedWorkspace.svelte';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();
</script>

<FeedWorkspace
  feeds={data.feeds}
  selectedFeed={data.selectedFeed}
  episodes={data.episodes}
  now={data.now}
/>
