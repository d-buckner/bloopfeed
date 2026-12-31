<script lang="ts">
  import { formatDuration } from '$lib/format';
  import { player } from '$lib/player.svelte';
  import FeedArt from './FeedArt.svelte';
  import Icon from './Icon.svelte';

  let audio = $state<HTMLAudioElement | null>(null);
  let loadedUuid: string | null = null;

  const bars = Array.from({ length: 46 }, (_, i) => {
    const wave = Math.abs(Math.sin(i * 0.72) + Math.cos(i * 1.57) + Math.sin(i * 0.31) * 0.5);
    return Math.min(28, Math.round(7 + wave * 5.4));
  });

  let pct = $derived.by(() => {
    if (!player.duration) return 0;
    return Math.min(100, (player.currentTime / player.duration) * 100);
  });

  $effect(() => {
    const track = player.current;
    if (!audio) return;
    if (track && loadedUuid !== track.uuid) {
      loadedUuid = track.uuid;
      audio.src = `/audio/${track.uuid}.mp3`;
      audio.load();
    }
    audio.muted = player.muted;
    audio.playbackRate = player.speed;
    if (player.playing && track) {
      void audio.play().catch(() => {
        player.playing = false;
      });
    } else {
      audio.pause();
    }
  });

  function onTimeUpdate() {
    if (!audio) return;
    player.currentTime = audio.currentTime;
    if (Number.isFinite(audio.duration) && audio.duration > 0) {
      player.duration = audio.duration;
    }
  }
</script>

<footer class="player {player.playing ? 'playing' : ''}">
  <div class="player-progress" style={`width: ${pct}%`}></div>
  <div class="player-now">
    {#if player.current}
      <FeedArt
        seed={player.current.seed}
        imageUrl={player.current.imageUrl}
        size="sm"
      />
    {/if}
    <div class="player-text">
      <div class="player-title">{player.current?.title ?? 'Nothing playing'}</div>
      {#if player.current}
        <div class="player-show">
          <span class="preview-tag">PREVIEW</span>
          {player.current.show}
          {#if player.current.durationSecs}
            · {formatDuration(player.current.durationSecs)}
          {/if}
        </div>
      {:else}
        <div class="player-show">Pick an episode and press play to preview clean audio.</div>
      {/if}
    </div>
  </div>
  <div class="player-center">
    <div class="player-controls">
      <button
        class="icon-btn"
        type="button"
        aria-label="Previous episode"
        onclick={() => player.skip(-1)}
        disabled={player.playlist.length === 0}
      >
        <Icon name="skip-back" />
      </button>
      <button
        class="play-toggle"
        type="button"
        aria-label={player.playing ? 'Pause' : 'Play'}
        onclick={() => player.toggle()}
        disabled={!player.current}
      >
        <Icon name={player.playing ? 'pause' : 'play'} />
      </button>
      <button
        class="icon-btn"
        type="button"
        aria-label="Next episode"
        onclick={() => player.skip(1)}
        disabled={player.playlist.length === 0}
      >
        <Icon name="skip-forward" />
      </button>
    </div>
    <div class="waveform" aria-hidden="true">
      {#each bars as height, i (i)}
        <span
          class="wave-bar {i / bars.length < pct / 100 ? 'accent' : ''}"
          style={`height:${height}px;--i:${i}`}
        ></span>
      {/each}
    </div>
    <div class="player-time mono">
      {formatDuration(player.currentTime)} / {formatDuration(player.duration || player.current?.durationSecs)}
    </div>
  </div>
  <div class="player-right">
    <button
      class="icon-btn"
      type="button"
      aria-label={player.muted ? 'Unmute preview' : 'Mute preview'}
      aria-pressed={player.muted}
      onclick={() => player.toggleMute()}
    >
      <Icon name={player.muted ? 'volume-x' : 'volume'} />
    </button>
    <button
      class="speed-chip mono"
      type="button"
      aria-label="Playback speed"
      onclick={() => player.cycleSpeed()}
    >
      {player.speed.toFixed(1)}×
    </button>
  </div>
  <audio
    bind:this={audio}
    ontimeupdate={onTimeUpdate}
    onloadedmetadata={onTimeUpdate}
    onended={() => player.stop()}
    preload="none"
  ></audio>
</footer>

<style>
  .player {
    position: relative;
    flex: 0 0 76px;
    height: 76px;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 0 18px;
    border-top: 1px solid var(--hairline);
    background: var(--surface);
    background: color-mix(in srgb, var(--surface) 88%, transparent);
    backdrop-filter: blur(20px);
    z-index: 5;
  }

  .player-progress {
    position: absolute;
    top: -1px;
    left: 0;
    height: 2px;
    width: 0;
    background: linear-gradient(90deg, var(--accent), var(--accent-bright));
    box-shadow: 0 0 12px rgba(96, 165, 250, 0.6);
    transition: width 300ms linear;
  }

  .player-now {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 0 1 310px;
  }

  .player-text {
    min-width: 0;
  }

  .player-title {
    font-weight: 600;
    font-size: 13.5px;
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .player-show {
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 1px;
  }

  .preview-tag {
    display: inline-block;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--accent-bright);
    background: var(--accent-soft);
    border: 1px solid rgba(37, 99, 235, 0.28);
    border-radius: 4px;
    padding: 1px 5px;
    margin-right: 6px;
    vertical-align: 1px;
  }

  .player-center {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .player-controls {
    display: flex;
    align-items: center;
    gap: 3px;
    flex: none;
  }

  .play-toggle {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    border: none;
    background: var(--accent);
    color: #fff;
    display: grid;
    place-items: center;
    cursor: pointer;
    transition:
      background-color 120ms ease,
      transform 120ms ease;
    box-shadow:
      0 8px 20px -8px rgba(37, 99, 235, 0.95),
      inset 0 1px 0 rgba(255, 255, 255, 0.2);
  }

  .play-toggle:hover:not(:disabled) {
    background: var(--accent-hover);
    transform: scale(1.05);
  }

  .play-toggle:active:not(:disabled) {
    transform: scale(0.95);
  }

  .play-toggle:focus-visible {
    outline: none;
    box-shadow: var(--shadow-ring);
  }

  .play-toggle:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .play-toggle :global(.icon) {
    width: 17px;
    height: 17px;
  }

  .waveform {
    flex: 1;
    min-width: 70px;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .wave-bar {
    flex: 1;
    min-width: 1px;
    max-width: 4px;
    border-radius: 999px;
    background: var(--hairline-strong);
    transform-origin: center;
  }

  .wave-bar.accent {
    background: var(--accent-bright);
  }

  .player.playing .wave-bar {
    animation: bounce 760ms ease-in-out infinite alternate;
    animation-delay: calc(var(--i) * -37ms);
  }

  @keyframes bounce {
    from {
      transform: scaleY(0.45);
    }
    to {
      transform: scaleY(1);
    }
  }

  .player-time {
    font-size: 11.5px;
    color: var(--muted);
    white-space: nowrap;
    flex: none;
  }

  .player-right {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }

  .speed-chip {
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline-strong);
    background: transparent;
    color: var(--muted);
    font-size: 11.5px;
    cursor: pointer;
    transition:
      color 120ms ease,
      background-color 120ms ease;
  }

  .speed-chip:hover {
    color: var(--ink);
    background: var(--surface-muted);
  }

  @media (max-width: 720px) {
    .player {
      gap: 10px;
      padding: 0 12px;
      height: 68px;
      flex-basis: 68px;
    }

    .player-now {
      flex: 0 1 auto;
      max-width: 42%;
    }

    .player-center {
      gap: 8px;
    }

    .waveform,
    .player-time,
    .player-right {
      display: none;
    }
  }
</style>
