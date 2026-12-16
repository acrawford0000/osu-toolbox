import type { Result, Issue, Report } from './desktop';
import artwork from './afterimage.svg';
const conflict: Issue = {
  check: 'CheckConcurrentLines',
  map: 3,
  level: 'Problem',
  time: 84375,
  message: 'Two inherited timing points coincide. Combine the effects that should remain.',
  evidence: [
    ['Line 42', '1.00× SV', '70%'],
    ['Line 43', '1.25× SV', '60%'],
  ],
};
const slider: Issue = {
  check: 'CheckBeforeLine',
  map: 2,
  level: 'Warning',
  time: 48749,
  message: 'Slider starts 1 ms before a velocity change.',
  evidence: [],
};
const kiai: Issue = {
  check: 'CheckKiaiUnsnap',
  map: 3,
  level: 'Warning',
  time: 126012,
  message: 'Kiai starts 12 ms off the beat grid.',
  evidence: [],
};
const demoStates: Report['states'] = [];
for (const id of ['CheckBeforeLine', 'CheckConcurrentLines', 'CheckKiaiUnsnap'])
  for (let i = 0; i < 4; i++) demoStates.push([id, i, null]);
demoStates.push(['CheckBitrate', null, 'Audio bitrate unavailable.']);
export function sample(): Result {
  const maps = ['Easy', 'Normal', 'Hard', 'Insane'].map((name, i) => ({
    name,
    stars: [1.6, 2.7, 3.9, 5.14][i],
    file: name + '.osu',
    creator: 'nori',
    mode: 0,
    cs: 4,
    ar: 6 + i,
    hp: 5,
    od: 4 + i,
    tier: i + 1,
    inferred: i + 1,
    duration: 180000,
    objects: 135 + 142 * i,
    timing: 28 + 5 * i,
    revision: 'demo-' + i,
    incomplete: false,
  }));
  return {
    run: 0,
    artwork,
    selection: { id: 'demo', title: 'Afterimage', client: 'stable', installation: 'demo' },
    report: {
      artist: 'Luma Tide',
      title: 'Afterimage',
      maps,
      states: demoStates,
      warnings: [],
      files: maps.map((m) => ({ name: m.file, size: 16000 + m.objects * 36, available: true })),
      issues: [conflict, slider, { ...slider, map: 3 }, kiai],
    },
  };
}
