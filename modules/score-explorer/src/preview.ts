import type { Score } from '@osu-toolbox/score-queries';
import { sample } from './sample';
import fictional from './fictional.json';

const covers = import.meta.glob<string>('./art/*.svg', {
  eager: true,
  query: '?url',
  import: 'default',
});
// The demo music library assigns the first eight map revisions to the cover
// scores and reserves revision 9 for a song without any plays.
function sampleHash(number: number) {
  return number.toString(16).padStart(32, '0');
}
export function illustration(s: Score) {
  const revision = Number.parseInt(s.mapHash, 16);
  const cover = revision >= 10 ? (revision - 10 + 3) % fictional.length : revision - 1;
  return revision < 75 ? covers['./art/' + cover + '.svg'] : undefined;
}

// The same invented scores were used in the Tauri reference and all three mockups.
export function preview() {
  const hits: Score[] = fictional.map((d) => {
    const source = d.source === 'lazer' ? 'lazer' : 'stable';
    return {
      id: 'cover-' + d.i,
      mapHash: sampleHash(1 + d.i),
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
      mapStats: { ar: 10 - (d.i % 3), od: 9 - (d.i % 3), cs: 4, hp: 5 + (d.i % 3) },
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
    mapHash: sampleHash(75 + (i % 8)),
    hasArtwork: false,
  }));
  // Two full 36-play pages plus a partial page exercise browsing without a game install.
  const places = [
    'Harbor',
    'Orbit',
    'River',
    'Atlas',
    'Forest',
    'Comet',
    'Pavilion',
    'Mountain',
    'Garden',
    'Waltz',
    'Horizon',
    'Signal',
    'Sky',
  ];
  const history: Score[] = Array.from({ length: 65 }, (_, i) => {
    const artwork = (i + 3) % hits.length;
    const score = hits[artwork]!;
    const pp = +(275 - i * 2.4).toFixed(1);
    return {
      ...score,
      id: 'archive-' + i,
      mapHash: sampleHash(10 + i),
      title:
        ['Glass', 'Azure', 'Quiet', 'Hidden', 'Silver'][Math.floor(i / places.length)] +
        ' ' +
        places[i % places.length],
      date: new Date(Date.UTC(2026, 5, 1 - i, 16, 25)).toISOString(),
      pp,
      fcPp: +(pp + 12 + (i % 19)).toFixed(1),
      stars: +(5.88 - i * 0.032).toFixed(2),
    };
  });
  // Let the sample exercise paired paging, both winners and neutral results.
  // Keep the same revision, mode and settings as the corresponding Nori score.
  const opponents = [...hits.slice(1), ...history.slice(0, 24)].map((s, i): Score => {
    const points = [317.6, 285.7, 298.5, 280.9, 310.2, 272.8, 266.6];
    const pp = points[i] ?? (i === 8 ? null : Number((s.pp! + ((i % 5) - 2) * 4.2).toFixed(1)));
    const ahead = pp !== null && pp > s.pp!;
    const misses = ahead ? i % 2 : 2;
    const total = s.n300 + s.n100 + s.n50 + s.misses;
    const n100 = Math.max(1, s.n100 + (ahead ? -3 : 4));
    return {
      ...s,
      id: 'rin-' + s.id,
      player: 'Rin',
      date: new Date(Date.parse(s.date) - 3_600_000).toISOString(),
      n100,
      n300: total - n100 - s.n50 - misses,
      misses,
      accuracy: 100 * (1 - (misses + (2 * n100) / 3 + (5 * s.n50) / 6) / total),
      combo: ahead ? Math.min(s.maxCombo!, s.combo + 78) : s.combo - 34,
      pp,
      fcPp: pp === null ? null : s.fcPp,
    };
  });
  return [
    ...hits,
    ...history,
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
    ...opponents,
    ...more,
  ];
}
