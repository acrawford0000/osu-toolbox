// Skin text is laid out in drawable coordinates. Keep chart facts separate
// from clock values, and draw labels in their original z order.
import { playedDifficulty } from '@osu-toolbox/score-queries';
import { light, type Scene } from './brush.ts';
import { rateAt } from './clock.ts';
import { timingAt } from './drum.ts';
import type { Beatmap, Replay, PaintView } from './model.ts';
import { modText } from './review.ts';
import { playbackLabel } from './performance.ts';
import { beatmapText, cssColor, finite, skinFont, string, type Drawable } from './skin-layout.ts';

export function clock(ms: number) {
  const whole = Math.max(0, Math.floor(ms / 1000));
  return Math.floor(whole / 60) + ':' + String(whole % 60).padStart(2, '0');
}

export function bpmAt(s: Pick<Scene, 'map' | 'replay' | 'time'>) {
  return Math.round(
    (60_000 * rateAt(s.map, s.replay, s.time)) / (timingAt(s.map, s.time)?.beatLength ?? 1000),
  );
}

type Label = { template: string; attribute: number; bpm?: number; text: string };
function facts(map: Beatmap, replay: Replay, end: number) {
  const stats = playedDifficulty(map, replay);
  return {
    map,
    end,
    rate: replay.rate,
    mods: replay.mods,
    settings: replay.lazer?.mods,
    stars: replay.stars,
    status: replay.rankedStatus,
    fields: [
      stats?.cs.toFixed(1) ?? '—',
      stats?.hp?.toFixed(1) ?? '—',
      Number.isFinite(stats?.od) ? stats!.od.toFixed(1) : '—',
      stats?.ar.toFixed(1) ?? '—',
      Number.isFinite(replay.stars) ? replay.stars!.toFixed(2) : '—',
      map.title?.trim() || '—',
      map.artist,
      map.version?.trim() || '—',
      map.creator,
      end > 0 && replay.rate > 0 && Number.isFinite(end / replay.rate)
        ? clock(end / replay.rate)
        : '—',
      replay.rankedStatus ?? 'Unknown',
      '', // BPM is sampled separately, including during a speed ramp.
      map.source ?? '—',
      '—',
    ],
    labels: new WeakMap<Drawable, Label>(),
  };
}

// Decoded maps and mod lists are immutable. Ranked status and star estimates
// can arrive after first paint, including while paused.
const recordings = new WeakMap<Replay, ReturnType<typeof facts>>();
export function beatmapLabel(s: Pick<Scene, 'map' | 'replay' | 'time'>, d: Drawable, end: number) {
  const { map, replay } = s;
  let data = recordings.get(replay);
  if (
    !data ||
    data.map !== map ||
    data.end !== end ||
    data.rate !== replay.rate ||
    data.mods !== replay.mods ||
    data.settings !== replay.lazer?.mods ||
    data.stars !== replay.stars ||
    data.status !== replay.rankedStatus
  ) {
    recordings.set(replay, (data = facts(map, replay, end)));
  }
  const attribute = finite(d.settings.attribute, 4);
  const template = string(d.settings.template) || '{Label}: {Value}';
  // A title or source drawable can also interpolate {BPM}.
  const bpm =
    template.includes('{BPM}') || (attribute === 11 && template.includes('{Value}'))
      ? bpmAt(s)
      : undefined;
  const old = data.labels.get(d);
  if (old && old.attribute === attribute && old.template === template && old.bpm === bpm)
    return old.text;
  data.fields[11] = bpm === undefined ? '' : String(bpm);
  const text = beatmapText(attribute, template, data.fields);
  data.labels.set(d, { attribute, template, bpm, text });
  return text;
}

// Retain only the current width per line, drawable and recording. The Toolbox
// playback info has two lines with different fonts. Drawing with the live
// context preserves clipping, text shaping and subpixel placement. Caching a
// separate canvas per label cost more than redrawing the existing glyphs.
type Measurement = {
  text: string;
  font: string;
  direction: CanvasDirection;
  width: number;
};
let measurements = new WeakMap<Drawable, WeakMap<Replay, [Measurement?, Measurement?]>>();
const fonts = (typeof document === 'undefined' ? globalThis : document) as { fonts?: FontFaceSet };
let fontGeneration = 0;
function invalidateFonts() {
  measurements = new WeakMap();
  fontGeneration++;
}
fonts.fonts?.addEventListener('loadingdone', invalidateFonts);
fonts.fonts?.addEventListener('loadingerror', invalidateFonts);

function labelWidth(s: Scene, d: Drawable, font: string, text: string, line: 0 | 1) {
  const { ctx, replay } = s;
  let byReplay = measurements.get(d);
  let lines = byReplay?.get(replay);
  const last = lines?.[line];
  if (last && text === last.text && font === last.font && ctx.direction === last.direction)
    return last.width;
  if (!byReplay) measurements.set(d, (byReplay = new WeakMap()));
  const width = ctx.measureText(text).width;
  if (!lines) byReplay.set(replay, (lines = []));
  lines[line] = { text, font, direction: ctx.direction, width };
  return width;
}

export function paintText(
  s: Scene,
  d: Drawable,
  input: string,
  size: number,
  width?: number,
  line: 0 | 1 = 0,
) {
  const { ctx } = s;
  const text = input.slice(0, 256);
  const weight = Math.max(300, finite(d.settings.text_weight, 400, 900));
  const font = skinFont(finite(d.settings.font, 1), weight, size);
  ctx.font = font;
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  ctx.fillStyle = cssColor(d.settings.text_colour) ?? light;
  const measured =
    d.name === 'PlayerName' ||
    d.name === 'TextElement' ||
    d.name === 'BeatmapAttributeText' ||
    d.name.startsWith('Toolbox')
      ? labelWidth(s, d, font, text, line)
      : ctx.measureText(text).width;
  const w = width === undefined ? measured : Math.min(measured, width);
  if (d.name.startsWith('Toolbox') || d.name.startsWith('Legacy')) {
    ctx.lineWidth = Math.max(1.5, size / 10);
    ctx.strokeStyle = '#061022e0';
    ctx.strokeText(text, -d.origin[0] * w, (0.5 - d.origin[1]) * size, w || undefined);
  }
  ctx.fillText(text, -d.origin[0] * w, (0.5 - d.origin[1]) * size, w || undefined);
}

// A split's title is independent of the status painted alongside it. Keep
// one layout per recording. Status changes can shorten the available width.
type Header = {
  slot: string;
  player: string;
  version: string;
  playback: string;
  mods: number;
  settings: NonNullable<Replay['lazer']>['mods'];
  font: string;
  generation: number;
  compact: boolean;
  short: string;
  full: string;
  measured: number;
  status: string;
  statusWidth: number;
};
const headers = new WeakMap<Replay, Header>();
export function panelTitle(
  ctx: Scene['ctx'],
  view: PaintView,
  slot: string,
  compact: boolean,
  status: string,
  width: number,
  unit: number,
  x: number,
  y: number,
) {
  const { replay, map } = view;
  const playback = playbackLabel(replay);
  let h = headers.get(replay);
  if (
    !h ||
    h.slot !== slot ||
    h.player !== replay.player ||
    h.version !== map.version ||
    h.playback !== playback ||
    h.mods !== replay.mods ||
    h.settings !== replay.lazer?.mods ||
    h.font !== ctx.font ||
    h.compact !== compact ||
    h.generation !== fontGeneration
  ) {
    const short = slot + ' · ' + replay.player + ' · ' + playback;
    const full = compact
      ? slot + ' · ' + replay.player + ' · ' + map.version
      : short + ' · ' + [map.version, modText(replay)].filter(Boolean).join(' · ');
    h = {
      slot,
      player: replay.player,
      version: map.version,
      playback,
      mods: replay.mods,
      settings: replay.lazer?.mods,
      font: ctx.font,
      generation: fontGeneration,
      compact,
      short,
      full,
      measured: ctx.measureText(full).width,
      status: '',
      statusWidth: 0,
    };
    headers.set(replay, h);
  }
  if (status !== h.status) {
    h.status = status;
    h.statusWidth = status ? ctx.measureText(status).width : 0;
  }
  const available = Math.max(
    0,
    width - 24 * unit - (status ? Math.min(width * 0.38, h.statusWidth) + 8 * unit : 0),
  );
  if (!available) return;
  const title = h.measured <= available ? h.full : h.short;
  ctx.fillText(title, x, y, available);
}
