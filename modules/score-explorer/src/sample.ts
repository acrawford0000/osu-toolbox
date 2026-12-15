import type { Score } from './model';

// Invented records, loaded only on request. Cover ties, linked clients, missing metrics and all modes.
const maps = [
  ['星の波', 'Aoi', 'Overdrive', 'Hoshi no Nami'],
  ['Side Street', 'Kite', 'Insane', null],
  ['Low Orbit', 'Meridian', 'Hyper', null],
  ['Afterglow', 'Static Blue', 'Expert', null],
  ['Signal Path', 'Three Lines', '4K', null],
  ['Air Mail', 'Stratus', 'Rain', null],
  ['Northbound', 'Arrow', 'Oni', null],
  ['Echo Chamber', 'Evening Shift', 'Hard', null],
] as const;

export function sample(): Score[] {
  return Array.from({ length: 16 }, (_, i) => {
    const [title, artist, difficulty, titleRomanized] = maps[i % maps.length]!;
    const mode = ([0, 0, 0, 0, 3, 2, 1, 0] as const)[i % maps.length]!;
    const source = i % 2 ? 'lazer' : 'stable';
    const ss = i % 5 === 1;
    const misses = ss || i % 4 === 2 ? 0 : i % 4 === 3 ? 3 : 1;
    const fc = !misses && i !== 2;
    const n100 = ss ? 0 : i % 4;
    const nKatu = mode === 2 && !ss ? 1 : 0;
    return {
      id: 'sample-' + i,
      player: i % 3 === 2 ? 'Noa' : 'Rin',
      date: new Date(Date.UTC(2026, 5, 27 - i * 6, 17 - i, 20)).toISOString(),
      mode,
      title,
      artist,
      titleRomanized,
      artistRomanized: null,
      difficulty,
      mapper: i % 2 ? 'Halo' : 'Niko',
      mods: [8, 0, 576, 16][i % 4]!,
      modsDisplay: '',
      n300: 500 - misses - n100 - nKatu,
      n100,
      n50: 0,
      nGeki: 0,
      nKatu,
      misses,
      combo: fc ? 500 : 439 - i * 9,
      maxCombo: 500,
      rawScore: 1000000 - i * 1189 - 3200 * misses,
      accuracy:
        i === 3 ? null : 100 - (misses + nKatu + n100 * [2 / 3, 1 / 2, 0, 2 / 3][mode]!) / 5,
      fc,
      ss,
      stars: 6.22 - i * 0.15,
      pp: i % 5 === 3 ? null : 318.4 - 8.73 * i,
      fcPp: fc || i % 5 === 3 ? null : 355 - i * 8.1,
      source,
      sources: i === 0 ? ['stable', 'lazer'] : [source],
      gameplayLazer: source === 'lazer',
      calculator: 'rosu',
    };
  });
}
