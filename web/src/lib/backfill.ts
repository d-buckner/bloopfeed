export interface BackfillOption {
  value: string;
  title: string;
  sub: string;
}

export function backfillOptionsFor(count: number | null): BackfillOption[] {
  const options: BackfillOption[] = [
    {
      value: '0',
      title: 'New episodes only',
      sub: 'Start clean from today. Older episodes stay as they are.'
    }
  ];
  if (count === null) {
    options.push({
      value: '10',
      title: 'Latest 10 episodes',
      sub: 'Clean the 10 most recent past episodes.'
    });
    options.push({
      value: 'all',
      title: 'All episodes',
      sub: 'Clean the full back catalogue. This takes longer.'
    });
    return options;
  }
  if (count <= 0) return options;
  if (count === 1) {
    options.push({
      value: 'all',
      title: 'Latest episode',
      sub: 'Clean the most recent past episode.'
    });
  } else if (count <= 10) {
    options.push({
      value: 'all',
      title: `All ${count} episodes`,
      sub: 'Clean the full back catalogue. This takes longer.'
    });
  } else {
    options.push({
      value: '10',
      title: 'Latest 10 episodes',
      sub: 'Clean the 10 most recent past episodes.'
    });
    options.push({
      value: 'all',
      title: `All ${count} episodes`,
      sub: 'Clean the full back catalogue. This takes longer.'
    });
  }
  return options;
}

export function confirmLabelFor(choice: string, count: number | null): string {
  if (choice === '0') return 'Add podcast';
  if (choice === 'all') {
    if (count === null) return 'Add & clean all episodes';
    return count === 1
      ? 'Add & clean the latest episode'
      : `Add & clean all ${count} episodes`;
  }
  return `Add & clean ${choice} episodes`;
}

export function backfillArg(choice: string): number | 'all' | undefined {
  if (choice === '0') return undefined;
  if (choice === 'all') return 'all';
  return Number(choice);
}

export function outcomeMessage(choice: string, count: number | null): string {
  if (choice === '0') return 'added. New episodes will be cleaned automatically.';
  if (choice === 'all') {
    if (count === null) return 'added — cleaning all past episodes.';
    return count === 1
      ? 'added — cleaning the latest episode.'
      : `added — cleaning all ${count} episodes.`;
  }
  return `added — cleaning the ${choice} latest episodes.`;
}

export function outcomeToast(title: string, choice: string, count: number | null): string {
  if (choice === '0') return `${title} added — new episodes will be cleaned automatically`;
  if (choice === 'all') {
    if (count === null) return `${title} added — cleaning all past episodes`;
    return count === 1
      ? `${title} added — cleaning the latest episode`
      : `${title} added — cleaning all ${count} episodes`;
  }
  return `${title} added — cleaning the ${choice} latest episodes`;
}
