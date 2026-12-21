import type { Beatmap, Frame, HitObject, Replay } from '../modules/replay-viewer/src/model.ts';

// Reproduce the selected mockup's paused section with synthetic objects and inputs.
// Three omitted presses yield three estimated misses independent of the score header.
export function recording() {
  const objects: HitObject[] = [];
  const frames: Frame[] = [[0, 256, 192, 0]];
  const misses = [38250, 84750, 136125];
  function add(time: number, x: number, y: number, combo = false) {
    const object: HitObject = {
      time,
      end: time,
      kind: 'circle',
      x,
      y,
      combo,
      sound: 0,
      path: [],
      ticks: [],
      spans: 1,
    };
    objects.push(object);
    frames.push([time, x, y, misses.includes(time) ? 0 : 5], [time + 110, x, y, 0]);
    return object;
  }
  for (let i = 4; i <= 476; i++) {
    const t = i * 375;
    if (t === 83625) {
      add(83775, 140, 115, true);
      add(84000, 35, 127);
      add(84300, 121, 242);
      frames.push([84375, 181, 206, 5]);
      const slider = add(84480, 222, 128);
      slider.kind = 'slider';
      slider.end = 84720;
      slider.spans = 2;
      slider.path = Array.from({ length: 30 }, (_, j) => [
        222 + j * 4.8,
        128 - (22 * j) / 29 - 32 * Math.sin((j * Math.PI) / 29),
      ]);
      add(84750, 436, 222);
      add(84975, 318, 300, true);
    }
    if (t < 83625 || t >= 85500)
      add(t, 65 + ((i * 73) % 380), 65 + ((i * 57) % 245), (i - 4) % 5 === 0);
  }
  frames.push([180000, 256, 192, 0]);
  frames.sort((a, b) => a[0] - b[0]);
  const beatmap: Beatmap = {
    mode: 0,
    title: 'Afterglow',
    artist: 'Kinu',
    version: 'Beyond',
    creator: 'Synth',
    offset: 0,
    ar: 7.25,
    cs: 5,
    od: 7,
    stackLeniency: 0.7,
    objects,
  };
  const replay: Replay = {
    player: 'Nori',
    hash: 'a'.repeat(32),
    version: 20250101,
    rate: 1,
    mode: 0,
    mods: 8,
    accuracy: 98.42,
    misses: 3,
    date: '2025-01-01',
    score: 123456,
    combo: 512,
    frames,
  };
  return { beatmap, replay };
}
