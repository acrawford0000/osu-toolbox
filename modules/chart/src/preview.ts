import type { Player, Metric, Mode, Projection } from './desktop';

const profiles = [
  ['Nori', 0, 182, 'JP', 'Japan'],
  ['Kiri', 1, 96, 'CA', 'Canada'],
  ['Sumi', 3, 121, 'AU', 'Australia'],
] as const;

export function examples(): Player[] {
  return profiles.map(([name, mode, snapshots, countryCode, country], i) => ({
    key: i + 1,
    name,
    mode,
    snapshots,
    visible: true,
    status: 'ready',
    message: null,
    profile: { id: i + 1, username: name, countryCode, country, avatarUrl: null, coverUrl: null },
  }));
}

// These fictional observations match the approved comparison, including
// unequal save dates. Never mix sample identities with native account IDs.
const samples: number[][][] = [
  [
    [0, 31],
    [4, 31],
    [9, 34],
    [13, 34],
    [16, 37],
    [18, 43],
    [19, 43],
    [21, 45],
    [24, 45],
    [26, 52],
    [30, 51],
    [34, 52],
    [37, 56],
    [40, 56],
    [44, 56],
    [48, 60],
    [51, 61],
    [54, 63],
    [59, 63],
    [64, 70],
    [68, 72],
    [73, 72],
    [76, 79],
    [79, 84],
    [80, 84],
    [82, 91],
    [85 + 631 / 1440, 94],
    [90, 94],
    [93, 98],
    [98, 97],
    [102, 98],
    [106, 100],
    [108, 104],
    [111, 105],
    [116, 105],
    [119, 108],
    [122, 108],
  ],
  [
    [0, 54],
    [9, 55],
    [12, 55],
    [17, 55],
    [20, 54],
    [25, 54],
    [29, 57],
    [30, 62],
    [33, 63],
    [37, 63],
    [41, 62],
    [45, 62],
    [53, 63],
    [56, 67],
    [60, 69],
    [66, 68],
    [69, 71],
    [74, 71],
    [78, 71],
    [83.5, 72],
    [87.5, 73],
    [95, 75],
    [98, 74],
    [105, 78],
    [108, 78],
    [111, 80],
    [114, 85],
    [118, 85],
    [122, 86],
  ],
  [
    [9, 7],
    [12, 8],
    [15, 9],
    [19, 12],
    [22, 16],
    [26, 16],
    [30, 18],
    [35, 18],
    [37, 19],
    [42, 26],
    [45, 28],
    [48, 28],
    [52, 28],
    [57, 26],
    [62, 29],
    [66, 33],
    [68, 37],
    [72, 38],
    [74, 42],
    [76, 42],
    [78, 43],
    [82, 43],
    [86 + 555 / 1440, 47],
    [89, 50],
    [95, 51],
    [99, 51],
    [103, 52],
    [106, 57],
    [108, 57],
    [111, 57],
    [116, 60],
    [118, 60],
    [121, 62],
  ],
];
const day = 86400000;
const start = Date.UTC(2024, 8, 1);
function points(index: number) {
  const anchors = samples[index]!.map(([date, count]) => ({
    timestamp: start + Math.round(date! * day),
    count: count!,
  }));
  const rows = [...anchors];
  const earliest = anchors[0]!.timestamp;
  const extra = profiles[index]![2] - anchors.length;
  for (let i = 0; i < extra; i++) {
    const timestamp = earliest + Math.round(((start + 76 * day - earliest) * (i + 0.5)) / extra);
    const count = anchors.reduce(
      (previous, a) => (a.timestamp <= timestamp ? a.count : previous),
      0,
    );
    rows.push({ timestamp, count });
  }
  return rows.sort((a, b) => a.timestamp - b.timestamp);
}
function value(metric: Metric, n: number) {
  switch (metric) {
    case 'pp_rank':
      return Math.round(294000 / (1 + n * 0.13));
    case 'pp_raw':
      return 2050 + n * 39.38;
    case 'accuracy':
      return 93 + n * 0.034;
    case 'level':
      return 84 + n * 0.14;
    case 'playcount':
      return 10100 + n * 212;
    case 'ranked_score':
      return String(1_000_500_000 + n * 7204804);
    case 'total_score':
      return String(17_000_000_000 + n * 47082031);
    case 'count_rank_ss':
      return n;
    case 'count_rank_s':
      return n * 5 + 32;
    case 'count_rank_a':
      return n * 3 + 228;
    case 'count300':
      return n * 47892 + 982172;
    case 'count100':
      return n * 5467 + 87380;
    case 'count50':
      return n * 1041 + 14523;
  }
}
export function preview(players: Player[], metric: Metric): Projection {
  return players.map(({ key, mode }) => {
    const original: Mode = profiles[key - 1]![1];
    const factor = mode === original ? 1 : 0.5 + 0.08 * mode;
    return {
      key,
      points: points(key - 1).map(({ timestamp, count }) => ({
        timestamp,
        value: value(metric, Math.round(count * factor)),
      })),
    };
  });
}
