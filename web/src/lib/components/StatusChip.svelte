<script lang="ts">
  import { statusLabel, statusTone } from '$lib/format';

  let { status, label }: { status: string; label?: string } = $props();
</script>

<span class="chip" data-tone={statusTone(status)}>{label ?? statusLabel(status)}</span>
