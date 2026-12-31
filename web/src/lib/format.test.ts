import { describe, expect, it } from 'vitest';
import { formatDate, formatDuration, relativeDate, statusLabel, statusTone } from './format';

describe('formatDuration', () => {
  it('formats short durations as minutes and seconds', () => {
    expect(formatDuration(0)).toBe('0:00');
    expect(formatDuration(65)).toBe('1:05');
    expect(formatDuration(3599)).toBe('59:59');
  });

  it('formats long durations with hours', () => {
    expect(formatDuration(3600)).toBe('1:00:00');
    expect(formatDuration(3725)).toBe('1:02:05');
  });

  it('formats missing or invalid durations as a dash', () => {
    expect(formatDuration(null)).toBe('—');
    expect(formatDuration(undefined)).toBe('—');
    expect(formatDuration(-5)).toBe('—');
    expect(formatDuration(Number.NaN)).toBe('—');
  });
});

describe('relativeDate', () => {
  const now = new Date('2026-04-10T12:00:00Z');

  it('formats recent times as relative', () => {
    expect(relativeDate('2026-04-10T11:59:40Z', now)).toBe('just now');
    expect(relativeDate('2026-04-10T11:55:00Z', now)).toBe('5m ago');
    expect(relativeDate('2026-04-10T09:00:00Z', now)).toBe('3h ago');
    expect(relativeDate('2026-04-07T12:00:00Z', now)).toBe('3d ago');
  });

  it('formats old or missing dates as a dash or date', () => {
    expect(relativeDate(null, now)).toBe('—');
    expect(relativeDate('not-a-date', now)).toBe('—');
    expect(relativeDate('2025-01-15T00:00:00Z', now)).toBe('Jan 15, 2025');
  });

  it('treats future times as just now', () => {
    expect(relativeDate('2026-04-10T12:05:00Z', now)).toBe('just now');
  });
});

describe('formatDate', () => {
  it('formats a valid date', () => {
    expect(formatDate('2025-01-15T00:00:00Z')).toBe('Jan 15, 2025');
  });

  it('formats missing dates as a dash', () => {
    expect(formatDate(null)).toBe('—');
    expect(formatDate('')).toBe('—');
  });
});

describe('status helpers', () => {
  it('maps episode and job statuses to labels', () => {
    expect(statusLabel('idle')).toBe('Idle');
    expect(statusLabel('queued')).toBe('Queued');
    expect(statusLabel('processing')).toBe('Processing');
    expect(statusLabel('ready')).toBe('Ready');
    expect(statusLabel('running')).toBe('Running');
    expect(statusLabel('succeeded')).toBe('Succeeded');
    expect(statusLabel('failed')).toBe('Failed');
    expect(statusLabel('cancelled')).toBe('Cancelled');
  });

  it('maps statuses to tones', () => {
    expect(statusTone('ready')).toBe('success');
    expect(statusTone('failed')).toBe('danger');
    expect(statusTone('processing')).toBe('accent');
    expect(statusTone('cancelled')).toBe('warning');
    expect(statusTone('idle')).toBe('neutral');
  });
});
