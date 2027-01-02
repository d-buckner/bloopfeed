<script lang="ts">
  import { initials, paletteFor } from '$lib/discover';

  let {
    name,
    count,
    genres,
    onopen
  }: {
    name: string;
    count: number;
    genres: string;
    onopen: () => void;
  } = $props();

  const palette = $derived(paletteFor(name));
</script>

<button class="studio-card" type="button" onclick={onopen}>
  <span
    class="studio-mark"
    style={`--a:${palette[0]};--b:${palette[1]}`}
    aria-hidden="true"
  >{initials(name)}</span>
  <span class="studio-info">
    <span class="studio-name">{name}</span>
    <span class="studio-sub">
      {count} show{count === 1 ? '' : 's'}{genres ? ` · ${genres}` : ''}
    </span>
  </span>
</button>

<style>
  .studio-card {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 11px 12px;
    border-radius: 10px;
    border: 1px solid var(--hairline);
    background: var(--surface);
    text-align: left;
    color: var(--ink);
    cursor: pointer;
    transition:
      border-color 140ms ease,
      background-color 140ms ease;
  }

  .studio-card:hover {
    border-color: var(--accent);
    background: var(--surface-muted);
  }

  .studio-mark {
    width: 42px;
    height: 42px;
    flex: none;
    border-radius: 11px;
    display: grid;
    place-items: center;
    font-weight: 700;
    font-size: 12px;
    color: #fff;
    background:
      radial-gradient(120% 120% at 18% 8%, var(--a), transparent 58%),
      linear-gradient(140deg, var(--b), var(--a));
    box-shadow:
      0 6px 14px -8px rgba(0, 0, 0, 0.65),
      inset 0 1px 0 rgba(255, 255, 255, 0.26);
  }

  .studio-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .studio-name {
    font-weight: 600;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .studio-sub {
    font-size: 11.5px;
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 1px;
  }
</style>
