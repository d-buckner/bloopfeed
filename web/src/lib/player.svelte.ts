export interface PlayTrack {
  episodeId: number;
  uuid: string;
  title: string;
  show: string;
  durationSecs: number | null;
  seed: string;
  imageUrl: string | null;
}

export const SPEEDS = [1, 1.25, 1.5, 2] as const;

class PlayerState {
  playlist = $state<PlayTrack[]>([]);
  index = $state(0);
  current = $state<PlayTrack | null>(null);
  playing = $state(false);
  muted = $state(false);
  speedIndex = $state(0);
  currentTime = $state(0);
  duration = $state(0);

  get speed(): number {
    return SPEEDS[this.speedIndex] ?? 1;
  }

  play(tracks: PlayTrack[], index: number) {
    this.playlist = tracks;
    this.index = index;
    this.current = tracks[index] ?? null;
    this.currentTime = 0;
    this.duration = this.current?.durationSecs ?? 0;
    this.playing = this.current !== null;
  }

  toggle() {
    if (!this.current) return;
    this.playing = !this.playing;
  }

  stop() {
    this.playing = false;
  }

  skip(direction: -1 | 1) {
    if (this.playlist.length === 0) return;
    const nextIndex =
      (this.index + direction + this.playlist.length) % this.playlist.length;
    this.index = nextIndex;
    this.current = this.playlist[nextIndex] ?? null;
    this.currentTime = 0;
    this.duration = this.current?.durationSecs ?? 0;
  }

  cycleSpeed() {
    this.speedIndex = (this.speedIndex + 1) % SPEEDS.length;
  }

  toggleMute() {
    this.muted = !this.muted;
  }
}

export const player = new PlayerState();
