import { sessionId } from './link';
import { mount } from 'svelte';
import '@osu-toolbox/ui/styles.css';
import type { Board } from './match';

export type Frame = { board: Board | null; theme: string; scheme: string };
export function mountScoreboard() {
  const session = location.hash.match(/^#preview-scoreboard-([a-f0-9-]{36})$/)?.[1];
  if (!session || !sessionId.test(session)) return false;
  document.title = 'Tournament Client · Scoreboard';
  void import('./Spectator.svelte').then(({ default: Spectator }) =>
    mount(Spectator, { target: document.getElementById('app')!, props: { session } }),
  );
  return true;
}
