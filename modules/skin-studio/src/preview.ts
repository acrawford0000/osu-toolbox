import {
  autoReplay,
  type Beatmap,
  type Player,
  type Viewer,
} from '@osu-toolbox/module-replay-viewer/studio';
export function demo(mode: number): Beatmap {
  return {
    title: 'Prism',
    artist: 'Studio',
    creator: 'Toolbox',
    version: 'Preview',
    mode,
    cs: 4,
    ar: 7,
    od: 7,
    hp: 6,
    stackLeniency: 0.7,
    offset: 0,
    timing: [{ time: 0, beatLength: 500, velocity: 1, bank: 1, volume: 70 }],
    objects: Array.from({ length: 72 }, (_, i) => {
      const time = 500 + i * 375,
        x = [74, 198, 327, 444, 327, 198][i % 6]!,
        y = 185 + Math.sin(i * 2.3) * 91;
      const held = (mode === 0 || mode === 3) && i % 7 === 3;
      return {
        time,
        end: time + (held ? 325 : 0),
        x,
        y,
        kind: held ? (mode === 3 ? 'hold' : 'slider') : 'circle',
        ticks: [],
        path: held
          ? [
              [x, y],
              [x - 70, y + 18],
              [x - 136, y - 24],
            ]
          : [],
        spans: 1,
        combo: i % 5 === 0,
        sound: i % 4 === 2 ? 2 : 0,
      };
    }),
  };
}
export type Bookmark = {
  hash: string;
  mode: number;
  time: number;
  rate: string;
  ratio: string;
  mods: number;
  title: string;
};
export function mark(p: Player, ratio: string): Bookmark {
  const replay = p.replay!;
  return {
    hash: replay.hash,
    mode: replay.mode,
    mods: replay.mods,
    time: p.time,
    rate: p.rate,
    ratio,
    title: p.map!.title,
  };
}
export async function restore(p: Player, viewer: Viewer, item: Bookmark) {
  await p.load(async () => {
    const beatmap = item.hash.startsWith('demo:')
      ? demo(item.mode)
      : await viewer.beatmap(item.hash);
    if (beatmap.mode !== item.mode)
      throw Error('This map has a different native mode. Choose another map for Auto.');
    const replay = autoReplay(beatmap, item.hash);
    replay.mods = item.mods;
    return { replay, beatmap };
  });
  if (!p.problem) {
    p.rate = item.rate;
    p.seek(item.time);
  }
}
export const defaultMark = (mode: number): Bookmark => ({
  hash: 'demo:' + mode,
  mode,
  time: 5570,
  rate: '1',
  ratio: '16:9',
  mods: 0,
  title: 'Prism',
});
