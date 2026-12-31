import { describe, expect, it } from 'vitest';
import { feedPalette } from './palette';

describe('feedPalette', () => {
  it('returns the same palette and glyph for the same seed', () => {
    expect(feedPalette('feed-uuid')).toEqual(feedPalette('feed-uuid'));
  });

  it('returns a three-color palette of hex values and a known glyph', () => {
    const palette = feedPalette('another-seed');
    for (const color of [palette.a, palette.b, palette.c]) {
      expect(color).toMatch(/^#[0-9a-f]{6}$/);
    }
    expect(['wave', 'orbit', 'bars', 'blocks', 'sun']).toContain(palette.glyph);
  });
});
