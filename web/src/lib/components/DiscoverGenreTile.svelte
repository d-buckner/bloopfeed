<script lang="ts">
  import { paletteStyle } from '$lib/discover';

  let {
    name,
    count,
    onopen
  }: {
    name: string;
    count: number;
    onopen: () => void;
  } = $props();
</script>

<button class="genre-tile" type="button" style={paletteStyle(name)} onclick={onopen}>
  <svg class="genre-glyph" viewBox="0 0 48 48" fill="currentColor" aria-hidden="true">
    <rect x="9" y="9" width="14" height="14" rx="4" opacity=".95" />
    <rect x="25" y="25" width="14" height="14" rx="4" opacity=".7" />
    <rect x="25" y="9" width="14" height="14" rx="7" opacity=".5" />
  </svg>
  <span class="genre-name">{name}</span>
  <span class="genre-count">{count} show{count === 1 ? '' : 's'}</span>
</button>

<style>
  .genre-tile {
    position: relative;
    overflow: hidden;
    text-align: left;
    border: 1px solid var(--hairline);
    border-radius: 10px;
    padding: 13px 14px;
    min-height: 104px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 12px;
    color: #fff;
    cursor: pointer;
    background:
      radial-gradient(120% 120% at 18% 8%, var(--a), transparent 58%),
      linear-gradient(140deg, var(--b), var(--c));
    box-shadow:
      0 10px 24px -18px rgba(0, 0, 0, 0.8),
      inset 0 1px 0 rgba(255, 255, 255, 0.22);
    transition:
      transform 120ms ease,
      box-shadow 140ms ease;
  }

  .genre-tile::before {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(165deg, rgba(0, 0, 0, 0.1), rgba(0, 0, 0, 0.46));
    pointer-events: none;
  }

  .genre-tile:hover {
    transform: translateY(-2px);
  }

  .genre-glyph {
    position: absolute;
    right: 10px;
    bottom: 8px;
    width: 58px;
    height: 58px;
    opacity: 0.22;
    pointer-events: none;
  }

  .genre-name,
  .genre-count {
    position: relative;
    z-index: 1;
  }

  .genre-name {
    font-size: 15px;
    line-height: 20px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .genre-count {
    font-size: 11px;
    opacity: 0.92;
  }
</style>
