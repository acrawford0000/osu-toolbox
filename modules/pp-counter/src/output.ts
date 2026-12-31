import { mount } from 'svelte';
import type { Host } from './host';
import { counters } from './counters';
import Output from './Output.svelte';

// A dedicated entry avoids mounting the main launcher, score watchers or account bridge.
export function mountCounter(host: Host) {
  const counter = counters.find((c) => location.hash === '#pp-output-' + c.id);
  if (!counter) return false;
  document.title = 'PP Counter · ' + counter.name;
  mount(Output, { target: document.getElementById('app')!, props: { host, counter } });
  return true;
}
