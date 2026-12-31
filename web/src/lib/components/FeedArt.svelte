<script lang="ts">
  import { feedPalette } from '$lib/palette';

  let {
    seed,
    imageUrl = null,
    size = 'md'
  }: { seed: string; imageUrl?: string | null; size?: 'sm' | 'md' | 'xl' } = $props();

  let palette = $derived(feedPalette(seed));
</script>

{#if imageUrl}
  <img
    class="art art-{size}"
    src={imageUrl}
    alt=""
    loading="lazy"
    style={`--a:${palette.a};--b:${palette.b};--c:${palette.c}`}
  />
{:else}
  <div
    class="art art-{size}"
    style={`--a:${palette.a};--b:${palette.b};--c:${palette.c}`}
    aria-hidden="true"
  >
    <svg viewBox="0 0 48 48" fill="currentColor">
      {#if palette.glyph === 'orbit'}
        <circle cx="24" cy="24" r="14" fill="none" stroke="currentColor" stroke-width="2.5" opacity=".5" />
        <circle cx="24" cy="24" r="7.5" fill="none" stroke="currentColor" stroke-width="2.5" opacity=".9" />
        <circle cx="24" cy="24" r="2.8" />
      {:else if palette.glyph === 'bars'}
        <rect x="9" y="22" width="4" height="14" rx="2" /><rect x="16" y="12" width="4" height="24" rx="2" />
        <rect x="23" y="18" width="4" height="12" rx="2" /><rect x="30" y="8" width="4" height="32" rx="2" />
        <rect x="37" y="20" width="4" height="8" rx="2" />
      {:else if palette.glyph === 'blocks'}
        <rect x="9" y="9" width="14" height="14" rx="4" opacity=".95" /><rect
          x="25"
          y="25"
          width="14"
          height="14"
          rx="4"
          opacity=".7"
        /><rect x="25" y="9" width="14" height="14" rx="7" opacity=".5" />
      {:else if palette.glyph === 'sun'}
        <circle cx="24" cy="24" r="7.5" /><path
          d="M24 6v5M24 37v5M6 24h5M37 24h5M11.3 11.3l3.5 3.5M33.2 33.2l3.5 3.5M36.7 11.3l-3.5 3.5M14.8 33.2l-3.5 3.5"
          stroke="currentColor"
          stroke-width="3.2"
          stroke-linecap="round"
          fill="none"
        />
      {:else}
        <rect x="9" y="20" width="3.5" height="8" rx="1.75" /><rect x="15" y="15" width="3.5" height="18" rx="1.75" />
        <rect x="21" y="11" width="3.5" height="26" rx="1.75" /><rect x="27" y="17" width="3.5" height="14" rx="1.75" />
        <rect x="33" y="14" width="3.5" height="20" rx="1.75" />
      {/if}
    </svg>
  </div>
{/if}

<style>
  .art {
    width: 48px;
    height: 48px;
    flex: none;
    border-radius: 8px;
    display: grid;
    place-items: center;
    overflow: hidden;
    position: relative;
    color: rgba(255, 255, 255, 0.92);
    object-fit: cover;
    background:
      radial-gradient(120% 120% at 18% 8%, var(--a), transparent 56%),
      radial-gradient(120% 120% at 86% 94%, var(--b), transparent 62%),
      linear-gradient(140deg, var(--b), var(--c));
    box-shadow:
      0 6px 14px -8px rgba(0, 0, 0, 0.65),
      inset 0 1px 0 rgba(255, 255, 255, 0.28);
  }

  .art::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(150deg, rgba(255, 255, 255, 0.24), transparent 44%, rgba(0, 0, 0, 0.22));
    pointer-events: none;
  }

  img.art::after {
    display: none;
  }

  .art svg {
    width: 55%;
    height: 55%;
    position: relative;
    z-index: 1;
    filter: drop-shadow(0 2px 4px rgba(0, 0, 0, 0.25));
  }

  .art-sm {
    width: 46px;
    height: 46px;
    border-radius: 8px;
  }

  .art-xl {
    width: 112px;
    height: 112px;
    border-radius: 12px;
    box-shadow:
      0 24px 46px -22px rgba(0, 0, 0, 0.85),
      inset 0 1px 0 rgba(255, 255, 255, 0.3);
  }

  .art-xl svg {
    width: 56px;
    height: 56px;
  }
</style>
