<script lang="ts">
  import JobsList from '$lib/components/JobsList.svelte';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();
</script>

<JobsList jobs={data.jobs} now={data.now} />
