import { describe, expect, it } from 'vitest';
import {
  backfillArg,
  backfillOptionsFor,
  confirmLabelFor,
  outcomeMessage,
  outcomeToast
} from './backfill';

describe('backfillOptionsFor', () => {
  it('offers new episodes, latest 10, and all for large feeds', () => {
    expect(backfillOptionsFor(620).map((option) => option.title)).toEqual([
      'New episodes only',
      'Latest 10 episodes',
      'All 620 episodes'
    ]);
  });

  it('collapses the latest option when the feed has ten or fewer episodes', () => {
    expect(backfillOptionsFor(5).map((option) => option.title)).toEqual([
      'New episodes only',
      'All 5 episodes'
    ]);
    expect(backfillOptionsFor(1).map((option) => option.title)).toEqual([
      'New episodes only',
      'Latest episode'
    ]);
    expect(backfillOptionsFor(0).map((option) => option.title)).toEqual(['New episodes only']);
  });

  it('omits counts when the episode count is unknown', () => {
    expect(backfillOptionsFor(null).map((option) => option.title)).toEqual([
      'New episodes only',
      'Latest 10 episodes',
      'All episodes'
    ]);
  });
});

describe('backfill copy and values', () => {
  it('labels the primary action for each choice', () => {
    expect(confirmLabelFor('0', 620)).toBe('Add podcast');
    expect(confirmLabelFor('10', 620)).toBe('Add & clean 10 episodes');
    expect(confirmLabelFor('all', 620)).toBe('Add & clean all 620 episodes');
    expect(confirmLabelFor('all', 1)).toBe('Add & clean the latest episode');
    expect(confirmLabelFor('all', null)).toBe('Add & clean all episodes');
  });

  it('maps choices to the add_feed backfill argument', () => {
    expect(backfillArg('0')).toBeUndefined();
    expect(backfillArg('10')).toBe(10);
    expect(backfillArg('all')).toBe('all');
  });

  it('describes the result in the banner and toast', () => {
    expect(outcomeMessage('0', 620)).toBe('added. New episodes will be cleaned automatically.');
    expect(outcomeMessage('10', 620)).toBe('added — cleaning the 10 latest episodes.');
    expect(outcomeMessage('all', 620)).toBe('added — cleaning all 620 episodes.');
    expect(outcomeToast('Show', '10', 620)).toBe('Show added — cleaning the 10 latest episodes');
    expect(outcomeToast('Show', '0', 620)).toBe(
      'Show added — new episodes will be cleaned automatically'
    );
  });
});
