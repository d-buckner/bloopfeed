export type Glyph = 'wave' | 'orbit' | 'bars' | 'blocks' | 'sun';

const PALETTES = [
  { a: '#fb923c', b: '#e11d48', c: '#4c1d95' },
  { a: '#38bdf8', b: '#1d4ed8', c: '#0b1b3f' },
  { a: '#34d399', b: '#0d9488', c: '#064e3b' },
  { a: '#f59e0b', b: '#b45309', c: '#451a03' },
  { a: '#c084fc', b: '#7c3aed', c: '#312e81' },
  { a: '#f472b6', b: '#db2777', c: '#4a044e' }
];

const GLYPHS: Glyph[] = ['wave', 'orbit', 'bars', 'blocks', 'sun'];

function hashSeed(seed: string): number {
  let hash = 0;
  for (let i = 0; i < seed.length; i++) {
    hash = (hash * 31 + seed.charCodeAt(i)) >>> 0;
  }
  return hash;
}

export function feedPalette(seed: string): { a: string; b: string; c: string; glyph: Glyph } {
  const hash = hashSeed(seed);
  const colors = PALETTES[hash % PALETTES.length]!;
  return { ...colors, glyph: GLYPHS[(hash >>> 3) % GLYPHS.length]! };
}
