import type { Score } from '@osu-toolbox/score-queries';
import { sample } from './sample';
import fictional from './fictional.json';

const covers = import.meta.glob<string>('./art/*.svg', {
  eager: true,
  query: '?url',
  import: 'default',
});
export function illustration(s: Score) {
  return covers['./art/' + s.mapHash.slice(4) + '.svg'];
}

// The same invented scores were used in the Tauri reference and all three mockups.
export function preview() {
  const hits: Score[] = fictional.map((d) => {
    const source = d.source === 'lazer' ? 'lazer' : 'stable';
    return {
      id: 'cover-' + d.i,
      mapHash: 'art-' + d.i,
      player: 'Nori',
      mode: 0,
      source,
      gameplayLazer: source === 'lazer',
      sources: d.source.includes('+') ? ['stable', 'lazer'] : [source],
      title: d.title,
      artist: d.artist,
      difficulty: d.diff,
      mapper: 'Oka',
      date: new Date(d.date + ' 19:36:00 UTC').toISOString(),
      mods: [8, 64, 16, 0, 8, 72, 0, 24][d.i]!,
      modsDisplay: d.mods,
      n300: d.n300,
      n100: d.n100,
      n50: d.n50,
      misses: 1,
      combo: d.combo,
      maxCombo: d.max,
      rawScore: 960000 - d.i * 751,
      accuracy: parseFloat(d.accuracy),
      fc: false,
      ss: false,
      stars: +d.stars,
      pp: +d.pp,
      fcPp: +d.fc,
      status: 'calculated',
      hasArtwork: true,
    };
  });
  const previous: Score = {
    ...hits[0]!,
    id: 'earlier',
    sources: ['stable'],
    date: '2026-10-02T11:43:52Z',
    pp: 287.2,
    fcPp: 342,
    accuracy: 97.9,
    n300: 815,
    n100: 22,
    misses: 3,
    combo: 701,
  };
  const more: Score[] = sample().map((s, i) => ({
    ...s,
    artistRomanized: s.artistRomanized ?? undefined,
    titleRomanized: s.titleRomanized ?? undefined,
    status: 'sample',
    mapHash: 'extra-' + (i % 8),
    hasArtwork: false,
  }));
  return [
    ...hits,
    previous,
    {
      ...previous,
      id: 'alternative',
      date: '2026-09-20T06:35:00Z',
      misses: 4,
      accuracy: 98.1,
      pp: 281.5,
    },
    { ...previous, id: 'other-player', player: 'Rin', pp: 290.3 },
    ...more,
  ];
}
