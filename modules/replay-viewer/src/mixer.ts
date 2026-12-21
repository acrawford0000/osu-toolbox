import type { Linked } from './linked.svelte';
export type MixerAction =
  | { type: 'main' | 'all' | 'open' }
  | { type: 'destination' | 'target'; value: string }
  | { type: 'master'; gain: number }
  | { type: 'change' | 'attempt'; id: string; value: string }
  | { type: 'volume'; id: string; gain: number }
  | { type: 'close' | 'solo'; id: string };
export function mixer(l: Linked, busy = false) {
  return {
    busy,
    ready: !!l.p.map,
    full: l.full,
    attempts: l.attempts,
    choices: l.choices,
    main: l.main,
    windowsOnly: l.windowsOnly,
    comparing: l.comparing,
    target: l.target,
    destination: l.destination,
    slots: l.slots
      .filter((x) => !x.grid)
      .map(({ id, gain, attempt, source, pair }) => ({
        id,
        gain,
        attempt,
        source,
        track: pair?.first.id,
      })),
  };
}
export type MixerState = ReturnType<typeof mixer>;
export async function mix(l: Linked, a: MixerAction) {
  if ('id' in a && !l.slots.some((s) => s.id === a.id)) return;
  if ('gain' in a && (!Number.isFinite(a.gain) || a.gain < 0 || a.gain > 1)) return;
  switch (a.type) {
    case 'destination':
      if (l.choices.some((c) => c.value === a.value)) l.destination = a.value;
      break;
    case 'target':
      if (l.attempts.some((c) => c.value === a.value)) l.target = a.value;
      break;
    case 'change':
      if (l.choices.some((c) => c.value === a.value)) await l.change(a.id, a.value);
      break;
    case 'attempt':
      l.selectAttempt(a.id, a.value);
      break;
    case 'volume':
      l.volume(a.id, a.gain);
      break;
    case 'master':
      l.windowsOnly = false;
      l.main = a.gain;
      break;
    case 'open':
      if (l.p.map) await l.open(l.destination);
      break;
    case 'close':
      l.close(a.id);
      break;
    case 'solo':
      l.session.grids.setAll(0);
      l.windowsOnly = true;
      for (const s of l.slots) l.volume(s.id, s.id === a.id ? 1 : 0);
      break;
    case 'all':
    case 'main':
      l.windowsOnly = false;
      l.session.grids.setAll(a.type === 'all' ? 1 : 0);
      l.main = 1;
      if (a.type === 'all') l.other = 1;
      l.listenTo = a.type === 'all' && l.comparing ? 'both' : 'current';
      for (const s of l.slots) l.volume(s.id, a.type === 'all' ? 1 : 0);
  }
}
