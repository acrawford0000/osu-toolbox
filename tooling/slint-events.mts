/**
 * node tooling/slint-events.mts [input.json] > events.json
 * Defaults to stdin. Supply one released viewer projection, never audio or a skin archive.
 * Times stay in map milliseconds, before playback rate, shifts and output mixer gains.
 */
import { readFileSync } from 'node:fs';
import { Soundtrack } from '../modules/replay-viewer/src/audio.ts';
import type { Beatmap, Replay, Skin } from '../modules/replay-viewer/src/model.ts';
import { analysisFor, effectiveReplay } from '../modules/replay-viewer/src/review.ts';

export type EventInput = {
  map: Beatmap;
  replay: Replay;
  /** Loaded skin-sounds stems, e.g. soft-hitnormal. Omit for all banks, [] for none. */
  samples?: string[];
  layeredSounds?: boolean;
};

type SoundEvent = {
  time: number;
  name: string | null;
  volume: number;
  /** Synthesized fallback in Hz when no clip was found. */
  frequency?: number;
};

export function extractEvents({ map, replay, samples, layeredSounds = true }: EventInput) {
  if (map.mode !== 0 || replay.mode !== 0 || replay.live) {
    throw Error('Expected a recorded standard replay and a standard map.');
  }
  if (samples !== undefined && !Array.isArray(samples)) {
    throw Error('Expected an array of loaded sample stems.');
  }
  const source = effectiveReplay(replay);
  const analysis = analysisFor(map, source);
  if (!analysis.available) throw Error('Standard replay analysis unavailable.');

  // The caller supplies the keys remaining after skin-sounds filtering and decoding.
  // Let the released scheduler perform the actual bank, layer and fallback lookups.
  const loaded = samples && new Set(samples);
  const skin = {
    legacy: { layeredSounds },
    sounds: new Proxy(
      {},
      {
        get(_, key) {
          if (typeof key === 'string' && (!loaded || loaded.has(key))) return key;
        },
      },
    ),
  } as Skin;

  const sounds: SoundEvent[] = [];
  const scheduler = new Soundtrack();
  // Replace only this instance's Web Audio sink. No AudioContext, clip data or
  // concurrent voice limit is needed to list the intended events for a benchmark.
  let time = 0;
  Object.assign(scheduler, {
    hit(_bus: string, name: string | undefined, volume: number, frequency: number) {
      if (volume <= 0) return;
      if (name) sounds.push({ time, name, volume });
      else sounds.push({ time, name: null, volume, frequency });
    },
  });
  for (const finding of analysis.sounds) {
    time = finding.time;
    // hits() consumes (from, to]. Isolate each finding, including simultaneous ones.
    scheduler.hits([finding], time - 1, time, skin, 1, source, map);
  }

  return {
    events: analysis.events,
    heads: Array.from(analysis.heads, (value) => value ?? null),
    tails: Array.from(analysis.tails, (value) => value ?? null),
    sounds,
  };
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.length > 1 || args[0] === '--help') {
    console.error('Usage: node tooling/slint-events.mts [input.json] > events.json');
    process.exitCode = args.length > 1 ? 1 : 0;
  } else {
    try {
      const input = JSON.parse(readFileSync(args[0] ?? 0, 'utf8').replace(/^\uFEFF/, ''));
      process.stdout.write(JSON.stringify(extractEvents(input)) + '\n');
    } catch {
      // Parser errors can include private input snippets and paths.
      console.error('Cannot extract events. Check the input JSON and standard replay support.');
      process.exitCode = 1;
    }
  }
}
