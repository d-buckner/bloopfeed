<script lang="ts">
  let { name, size = 16 }: { name: string; size?: number } = $props();
</script>

<svg class="icon" width={size} height={size} aria-hidden="true" viewBox="0 0 24 24">
  {#if name === 'search'}
    <circle cx="11" cy="11" r="7" /><path d="m16.5 16.5 4.5 4.5" />
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" />
  {:else if name === 'copy'}
    <rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" />
  {:else if name === 'refresh'}
    <path d="M20 12a8 8 0 1 1-2.34-5.66" /><path d="M20 4v5h-5" />
  {:else if name === 'settings'}
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" /><circle cx="15" cy="7" r="2" /><circle
      cx="9"
      cy="17"
      r="2"
    />
  {:else if name === 'rss'}
    <path d="M5 11a8 8 0 0 1 8 8" /><path d="M5 5a14 14 0 0 1 14 14" /><circle
      cx="5.5"
      cy="18.5"
      r="1.2"
      fill="currentColor"
      stroke="none"
    />
  {:else if name === 'check'}
    <path d="m5 12.5 4.5 4.5L19 7" />
  {:else if name === 'alert'}
    <circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.5M12 16.4v.2" />
  {:else if name === 'info'}
    <circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 7.6v.2" />
  {:else if name === 'play'}
    <path
      d="M8 5.2v13.6c0 .8.9 1.3 1.6.9l10.6-6.8a1 1 0 0 0 0-1.7L9.6 4.3A1 1 0 0 0 8 5.2Z"
      fill="currentColor"
      stroke="none"
    />
  {:else if name === 'pause'}
    <rect x="6.5" y="5" width="3.6" height="14" rx="1.1" fill="currentColor" stroke="none" /><rect
      x="13.9"
      y="5"
      width="3.6"
      height="14"
      rx="1.1"
      fill="currentColor"
      stroke="none"
    />
  {:else if name === 'skip-back'}
    <path d="M6 5v14" stroke-width="2.2" /><path
      d="M19 5.8v12.4c0 .8-.9 1.3-1.6.9L8.4 12.9a1 1 0 0 1 0-1.8l9-6.2c.7-.4 1.6.1 1.6.9Z"
      fill="currentColor"
      stroke="none"
    />
  {:else if name === 'skip-forward'}
    <path d="M18 5v14" stroke-width="2.2" /><path
      d="M5 5.8v12.4c0 .8.9 1.3 1.6.9l9-6.2a1 1 0 0 0 0-1.8l-9-6.2C5.9 4.5 5 5 5 5.8Z"
      fill="currentColor"
      stroke="none"
    />
  {:else if name === 'volume'}
    <path d="M4 9.5h4l5-4v13l-5-4H4z" /><path d="M16.5 8.5a5 5 0 0 1 0 7" /><path
      d="M19 6a8.5 8.5 0 0 1 0 12"
    />
  {:else if name === 'volume-x'}
    <path d="M4 9.5h4l5-4v13l-5-4H4z" /><path d="m16.5 9.5 5 5M21.5 9.5l-5 5" />
  {:else if name === 'shield'}
    <path d="M12 3.2 19 6v5.2c0 4.4-2.9 7.9-7 9.6-4.1-1.7-7-5.2-7-9.6V6l7-2.8Z" /><path
      d="m9 12 2.1 2.1L15 10"
    />
  {:else if name === 'chevron'}
    <path d="m9 6 6 6-6 6" />
  {:else if name === 'x'}
    <path d="m6 6 12 12M18 6 6 18" />
  {:else if name === 'back'}
    <path d="m15 6-6 6 6 6" />
  {:else if name === 'sun'}
    <circle cx="12" cy="12" r="4" /><path
      d="M12 2.5v2.2M12 19.3v2.2M2.5 12h2.2M19.3 12h2.2M5.3 5.3l1.6 1.6M17.1 17.1l1.6 1.6M18.7 5.3l-1.6 1.6M6.9 17.1l-1.6 1.6"
    />
  {:else if name === 'moon'}
    <path d="M20 14.2A8.5 8.5 0 0 1 9.8 4a7 7 0 1 0 10.2 10.2Z" />
  {:else if name === 'clock'}
    <circle cx="12" cy="12" r="8.5" /><path d="M12 7.5V12l3 1.8" />
  {:else if name === 'wave'}
    <path d="M5 10v4M9 7v10M13 4v16M17 8v8M21 10v4" stroke-width="2.4" />
  {:else if name === 'server'}
    <rect x="4" y="4" width="16" height="7" rx="2" /><rect
      x="4"
      y="13"
      width="16"
      height="7"
      rx="2"
    /><path d="M8 7.5h.01M8 16.5h.01" />
  {:else if name === 'mic'}
    <rect x="9" y="3" width="6" height="11" rx="3" /><path
      d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M9 21h6"
    />
  {:else if name === 'spark'}
    <path
      d="M12 3.5 13.8 9l5.5 1.8-5.5 1.8L12 18.1l-1.8-5.5L4.7 10.8 10.2 9 12 3.5Z"
    /><path d="M19 16.5 19.7 18.3 21.5 19 19.7 19.7 19 21.5 18.3 19.7 16.5 19 18.3 18.3 19 16.5Z" />
  {:else if name === 'scissors'}
    <circle cx="6" cy="6" r="2.5" /><circle cx="6" cy="18" r="2.5" /><path
      d="M8 7.5 20 18M8 16.5 20 6"
    />
  {/if}
</svg>
