import type { InputOptions } from './input-display';
import type { AnalysisCursor, Beatmap, Replay, Skin } from './model';
import { playfield } from './playfield';
import { flagCode } from './flags';
import { caption, type Track } from './session.svelte';
import { visual, type Linked, type Visual } from './linked.svelte';
import type { GridSlot } from './grid.svelte';
import type { ReplayAcceleration } from './gpu';

export interface GridCell {
  id: string;
  color: string;
  source: string;
  shift: number;
  flag: string;
  background?: string;
  // Full assets only go over the channel on first use or replacement.
  play?: { replay: Replay; map: Beatmap };
  material: string;
  skin?: Visual;
}
export type GridPrevious = {
  hudRevision: number;
  id: string;
  replay: Replay;
  map: Beatmap;
  skin: Skin;
  material: string;
};
export type GridSetup = {
  compare?: boolean;
  analysisChoices?: string[];
  analysis?: (Omit<AnalysisCursor, 'frames'> & { frames?: Replay['frames'] })[];
  cells: (GridCell | null)[];
  options: { value: string; label: string }[];
  inputs: InputOptions;
  order: string[];
};
export type GridClock = {
  time: number;
  at: number;
  rate: number;
  end: number;
  quality: number;
  dim: number;
  cursorSize: number;
  trails: boolean;
  flyingNotes?: boolean;
  showHidden: boolean;
  showFlashlight: boolean;
  unlimited?: boolean;
  frameEpoch?: number;
  acceleration: ReplayAcceleration;
};
export type GridUpdate = { type: 'grid'; clock: GridClock; setup?: GridSetup };
// A comparison owns two full views. Opting in adds only recorded cursor
// inputs for other attempts at this exact difficulty, never maps or skins.
function comparisonCursors(slot: GridSlot, tracks: Track[]) {
  const previous = slot.analysisCache;
  slot.analysisCache = undefined;
  if (!slot.grid.compare || slot.grid.count !== 2) return;
  const [a, b] = slot.grid.ids;
  const base = tracks.find((t) => t.id === a);
  if (!base || !/^[a-f0-9]{32}$/i.test(base.replay.hash)) return;
  const matching = tracks.filter(
    ({ replay: r }) =>
      !r.auto &&
      !r.live &&
      r.mode === 0 &&
      r.frames.length &&
      r.hash.toLowerCase() === base.replay.hash.toLowerCase(),
  );
  if (!matching.includes(base) || !matching.some((t) => t.id === b)) return;
  const analysisChoices = matching.map((t) => t.id);
  if (!slot.grid.analysis) return { analysisChoices };
  const origin = playfield(base.map, base.replay);
  const cache = new Map<string, Replay['frames']>();
  const analysis = matching.map((t) => {
    const field = playfield(t.map, t.replay);
    const extra = t.id !== a && t.id !== b;
    if (extra) cache.set(t.id, t.replay.frames);
    return {
      id: t.id,
      color: t.color,
      offset: t.shift - base.shift,
      flipX: field.flipX !== origin.flipX,
      flipY: field.flipY !== origin.flipY,
      frames: extra && previous?.get(t.id) !== t.replay.frames ? t.replay.frames : undefined,
    };
  });
  slot.analysisCache = cache;
  return { analysisChoices, analysis };
}

export function sendGrid(links: Linked, slot: GridSlot, now: number, force: boolean) {
  const { p, session } = links;
  const rate = p.playing ? p.speed : 0;
  const tracks = session.tracks;
  const change =
    force ||
    slot.lastTracks !== tracks ||
    slot.sentGrid !== slot.grid ||
    slot.sentSettings !== links.gridSettings;
  if (
    !change &&
    rate &&
    rate === slot.rate &&
    slot.last &&
    now - slot.last < 80 &&
    Math.abs((slot.time ?? 0) + rate * (now - slot.last) - p.time) < 20
  )
    return;
  slot.time = p.time;
  slot.rate = rate;
  slot.last = now;
  const clock: GridClock = {
    time: p.time,
    at: now,
    rate,
    end: p.end,
    quality: p.quality,
    dim: p.dim,
    cursorSize: p.cursorSize,
    trails: p.trails,
    flyingNotes: p.flyingNotes,
    showHidden: p.showHidden,
    showFlashlight: p.showFlashlight,
    acceleration: p.acceleration,
    unlimited: p.unlimited,
    frameEpoch: p.frameEpoch,
  };
  const payload: GridUpdate = { type: 'grid', clock };
  if (change) {
    const next: GridPrevious[] = [];
    const cell = (t: Track | undefined): GridCell | null => {
      if (!t) return null;
      const prior = slot.gridCache?.find((e) => e.id === t.id);
      const skin = t.skin ?? p.skin;
      const known =
        next.find((x) => x.skin === skin) ?? slot.gridCache?.find((x) => x.skin === skin);
      const material = known?.material ?? crypto.randomUUID();
      next.push({
        id: t.id,
        replay: t.replay,
        map: t.map,
        skin,
        material,
        hudRevision: p.hudVersion(t.replay),
      });
      return {
        id: t.id,
        source: t.source,
        shift: t.shift,
        color: t.color,
        flag: flagCode(t.replay),
        background: t.background ?? (t.replay.hash === p.replay?.hash ? p.background : undefined),
        play:
          prior?.replay === t.replay &&
          prior.map === t.map &&
          prior.hudRevision === p.hudVersion(t.replay)
            ? undefined
            : { replay: t.replay, map: t.map },
        material,
        skin: known ? undefined : visual(skin),
      };
    };
    payload.setup = {
      compare: slot.grid.compare,
      ...comparisonCursors(slot, tracks),
      cells: slot.grid.ids.slice(0, slot.grid.count).map((id) => cell(session.find(id))),
      options: tracks.map((t) => ({ label: caption(t), value: t.id })),
      inputs: { ...p.inputs },
      order: [...slot.grid.ids],
    };
    slot.gridCache = next;
    slot.sentGrid = slot.grid;
    slot.sentSettings = links.gridSettings;
    slot.lastTracks = tracks;
  }
  slot.channel.postMessage(payload);
}
