import type { Candidate, Player } from './model';
import songs from '../../score-explorer/src/fictional.json';
const covers = import.meta.glob<string>('../../score-explorer/src/art/*.svg', {
  eager: true,
  query: '?url',
  import: 'default',
});
// Illustrative fixtures shared with the design boards. Never sent to native operations.
export function sampleMaps(): Candidate[] {
  const tags = [
    ['Jumps'],
    ['Streams'],
    ['Jumps', 'Aim control'],
    ['Tech', 'Reading'],
    [],
    ['Jumps'],
    ['Bursts'],
    ['Streams'],
  ];
  const clients: Candidate['clients'][] = [
    ['lazer'],
    ['stable'],
    ['stable', 'lazer'],
    ['lazer'],
    ['stable'],
    ['stable', 'lazer'],
    [],
    [],
  ];
  const values = [
    [312, 328, 352, 334, 251],
    [307, 317, 332, 329, 240],
    [326, 344, 360, 349, 262],
    [302, 314, 333, 321, 233],
    [295, 301, 318, 309, 231],
    [318, 331, 351, 345, 252],
    [289, 305, 320, 311, 226],
    [283, 299, 312, 301, 219],
  ];
  return [1, 3, 0, 5, 4, 6, 2, 7].map((j, i) => {
    const s = songs[j]!;
    return {
      id: 91001 + i,
      set: 71001 + i,
      mode: 0,
      revision: (j + 1).toString(16).padStart(32, '0'),
      title: s.title,
      artist: s.artist,
      difficulty: s.diff,
      cover: covers['../../score-explorer/src/art/' + j + '.svg'],
      tags: tags[i]!,
      origin: i === 0 || i === 6 ? 'estimated' : 'community',
      clients: clients[i]!,
      maxCombo: s.max,
      stars: [6.17, 6.08, 6.42, 6.21, 5.97, 6.12, 6.35, 5.99][i]!,
      estimates: values[i]!.map((pp, index) => ({ pp, accuracy: [98, 99, 100, 98, 98][index]! })),
    };
  });
}
export function samplePlayer(name = 'Nori'): Player {
  const other = name === 'Rei';
  return {
    name,
    plays: Array.from({ length: 100 }, (_, i) => ({
      id: 12000 + i,
      stars: (other ? 5.76 : 6.04) + (i % 7) * 0.04,
      pp: (other ? 299 : 317) - i,
      mods: i % 10 < 7 ? [] : ['HD'],
    })),
  };
}
