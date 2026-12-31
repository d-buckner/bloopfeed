<script lang="ts">
  import { toastState } from '$lib/toast.svelte';
</script>

<div class="toast {toastState.visible ? 'show' : ''}" role="status" aria-live="polite">
  {toastState.message}
</div>
