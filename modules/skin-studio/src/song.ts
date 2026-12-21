import type { Skin } from '@osu-toolbox/module-replay-viewer/desktop';

type Rect = readonly [x: number, y: number, width: number, height: number];
const tones = {
  text: '#f5f7ff',
  supporting: '#a6b3cd',
  surface: 'rgba(14, 20, 38, 0.9)',
  subtle: 'rgba(198, 214, 251, 0.12)',
  outline: 'rgba(198, 214, 251, 0.24)',
  dark: '#0d1426',
};
const examples = [
  { title: 'Paper Skies', artist: 'Kinu', diff: 'Beyond', bpm: 172 },
  { title: 'Moonlit Station', artist: 'Mira', diff: 'Journey', bpm: 138 },
  { title: 'Northern Signal', artist: 'Jun', diff: 'Radiant', bpm: 198 },
  { title: 'Glass Gardens', artist: 'Nori', diff: 'Reflection', bpm: 156 },
];
const modes = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'];
const modeIDs = ['osu', 'taiko', 'fruits', 'mania'];
const row = (i: number): Rect => [0.52, 0.2 + 0.152 * i, 0.43, 0.124];
const openButton: Rect = [0.08, 0.715, 0.36, 0.076];
const modsButton: Rect = [0.7, 0.896, 0.112, 0.068];
const modeButton: Rect = [0.562, 0.896, 0.128, 0.068];
const backButton: Rect = [0.046, 0.896, 0.11, 0.068];
const randomButton: Rect = [0.822, 0.896, 0.117, 0.068];
const closeModal: Rect = [0.845, 0.164, 0.052, 0.055];
const loadingPanel: Rect = [0.17, 0.045, 0.66, 0.405];
const modPanel: Rect = [0.08, 0.137, 0.84, 0.68];
const modePanel: Rect = [0.51, 0.46, 0.24, 0.412];
const modeCard = (i: number): Rect => [0.527, 0.477 + 0.098 * i, 0.206, 0.085];
function modCard(i: number, count: number): Rect {
  const spacing = 0.54 / Math.max(4, Math.ceil(count / 6));
  return [0.112 + (i % 6) * 0.13, 0.246 + Math.floor(i / 6) * spacing, 0.118, spacing * 0.8];
}
const loadingDuration = 2500;
const controls = [
  { key: 'nofail', short: 'NF', title: 'No Fail' },
  { key: 'easy', short: 'EZ', title: 'Easy' },
  { key: 'halftime', short: 'HT', title: 'Half Time' },
  { key: 'hidden', short: 'HD', title: 'Hidden' },
  { key: 'hardrock', short: 'HR', title: 'Hard Rock' },
  { key: 'doubletime', short: 'DT', title: 'Double Time' },
  { key: 'nightcore', short: 'NC', title: 'Nightcore' },
  { key: 'flashlight', short: 'FL', title: 'Flashlight' },
  { key: 'autoplay', short: 'AT', title: 'Auto' },
  { key: 'cinema', short: 'CM', title: 'Cinema' },
  { key: 'perfect', short: 'PF', title: 'Perfect' },
  { key: 'suddendeath', short: 'SD', title: 'Sudden Death' },
  { key: 'relax', short: 'RX', title: 'Relax', modes: [0, 1, 2] },
  { key: 'relax2', short: 'AP', title: 'Autopilot', modes: [0] },
  { key: 'spunout', short: 'SO', title: 'Spun Out', modes: [0] },
  { key: 'target', short: 'TP', title: 'Target Practice', modes: [0] },
  { key: 'touchdevice', short: 'TD', title: 'Touch Device', modes: [0] },
  { key: 'fadein', short: 'FI', title: 'Fade In', modes: [3] },
  { key: 'random', short: 'RD', title: 'Random', modes: [3] },
  { key: 'mirror', short: 'MR', title: 'Mirror', modes: [3] },
  ...Array.from({ length: 9 }, (_, i) => ({
    key: `key${i + 1}`,
    short: `${i + 1}K`,
    title: `${i + 1} keys`,
    modes: [3],
  })),
  { key: 'keycoop', short: 'CO', title: 'Co-op', modes: [3] },
  { key: 'scorev2', short: 'V2', title: 'Score V2' },
];
const mutuallyExclusive = [
  ['easy', 'hardrock'],
  ['halftime', 'doubletime', 'nightcore'],
  ['nofail', 'perfect', 'suddendeath'],
  ['autoplay', 'cinema', 'relax', 'relax2'],
  [...Array.from({ length: 9 }, (_, i) => `key${i + 1}`), 'keycoop'],
];
const contains = ([left, top, w, h]: Rect, x: number, y: number) =>
  x >= left && y >= top && x < left + w && y < top + h;

const modesMods = modes.map((_, mode) =>
  controls.filter((mod) => !mod.modes || mod.modes.includes(mode)),
);

class Preview {
  readonly w: number;
  readonly h: number;
  readonly unit: number;
  readonly accent: string;
  constructor(
    readonly ctx: CanvasRenderingContext2D,
    readonly skin: Skin,
    readonly now: number,
  ) {
    this.w = ctx.canvas.width;
    this.h = ctx.canvas.height;
    this.unit = Math.min(this.w, this.h * 1.65);
    this.accent = skin.colors[0] ?? '#f28aba';
  }
  renderRect([x, y, w, h]: Rect): Rect {
    return [x * this.w, y * this.h, w * this.w, h * this.h];
  }
  rect(rect: Rect, fill: string, border?: string, radius = 0.011) {
    const { ctx } = this;
    const [x, y, w, h] = this.renderRect(rect);
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, Math.min(this.unit * radius, w / 2, h / 2));
    ctx.fillStyle = fill;
    ctx.fill();
    if (border) {
      ctx.lineWidth = this.unit * 0.001;
      ctx.strokeStyle = border;
      ctx.stroke();
    }
  }
  text(
    value: string,
    x: number,
    y: number,
    size: number,
    color = tones.text,
    weight = 500,
    width = 0.8,
  ) {
    const { ctx } = this;
    ctx.fillStyle = color;
    ctx.font = `${weight} ${this.unit * size}px "Inter Variable", Inter, sans-serif`;
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillText(value, x * this.w, y * this.h, width * this.w);
  }
  image(name: string, area: Rect, scaling: 'contain' | 'cover' = 'contain', opacity = 1) {
    const frames = this.skin.animations?.[name];
    const frameRate = this.skin.legacy?.frameRate || frames?.length || 1;
    const index = frames?.length
      ? Math.floor((Math.max(0, this.now) * frameRate) / 1000) % frames.length
      : 0;
    const image = frames?.[index] ?? this.skin.images[name];
    if (!image?.naturalWidth || !image.naturalHeight) return false;
    const [x, y, w, h] = this.renderRect(area);
    const scale = (scaling === 'cover' ? Math.max : Math.min)(
      w / image.naturalWidth,
      h / image.naturalHeight,
    );
    const iw = image.naturalWidth * scale;
    const ih = image.naturalHeight * scale;
    const { ctx } = this;
    ctx.save();
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.clip();
    ctx.globalAlpha *= opacity;
    ctx.drawImage(image, x + (w - iw) / 2, y + (h - ih) / 2, iw, ih);
    ctx.restore();
    return true;
  }
  circle(x: number, y: number, radius: number, color: string, line = 0) {
    const { ctx } = this;
    ctx.beginPath();
    ctx.arc(x * this.w, y * this.h, radius * this.unit, 0, Math.PI * 2);
    if (line) {
      ctx.lineWidth = line * this.unit;
      ctx.strokeStyle = color;
      ctx.stroke();
    } else {
      ctx.fillStyle = color;
      ctx.fill();
    }
  }
  button(area: Rect, image: string, label: string, active = false) {
    const [x, y, w, h] = area;
    this.rect(area, active ? this.accent : tones.subtle, active ? this.accent : tones.outline);
    const interior: Rect = [x + 0.006, y + 0.006, w - 0.012, h - 0.012];
    const rendered =
      this.image(image, interior) ||
      (image.endsWith('-over') && this.image(image.slice(0, -5), interior));
    if (!rendered)
      this.text(
        label,
        x + 0.013,
        y + h / 2,
        0.017,
        active ? tones.dark : tones.text,
        650,
        w - 0.022,
      );
  }
}

/** Fictional stable-inspired skin preview. It neither starts a game nor requires songs on disk. */
export class SongScene {
  selectedSong = 0;
  selectedMods = new Set<string>();
  private panel: 'mods' | 'mode' | null = null;
  private loadingUntil = -Infinity;
  private displayedMode = 0;
  private modeOverride: number | undefined;
  private inputMode = 0;
  showHud = true;
  dimBackground = true;

  phase(now: number) {
    if (now < this.loadingUntil) return 'loading';
    return this.panel ?? 'songs';
  }
  open(now: number) {
    this.panel = null;
    this.loadingUntil = now + loadingDuration;
  }
  mods() {
    this.loadingUntil = -Infinity;
    this.panel = this.panel === 'mods' ? null : 'mods';
  }
  close() {
    this.panel = null;
    this.loadingUntil = -Infinity;
  }
  availableMods() {
    return modesMods[this.displayedMode]!;
  }
  toggleMod(key: string): 'check-on' | 'check-off' | undefined {
    if (!this.availableMods().some((mod) => mod.key === key)) return;
    if (this.selectedMods.delete(key)) return 'check-off';
    for (const group of mutuallyExclusive) {
      if (group.includes(key)) for (const id of group) this.selectedMods.delete(id);
    }
    this.selectedMods.add(key);
    return 'check-on';
  }
  click(x: number, y: number, now: number): string | undefined {
    const phase = this.phase(now);
    if (phase === 'loading') {
      if (!contains(loadingPanel, x, y)) {
        this.close();
        return 'menuback';
      }
      if (y >= 0.275 && y < 0.335) this.dimBackground = !this.dimBackground;
      else if (y >= 0.335 && y < 0.395) this.showHud = !this.showHud;
      else return;
      return (y < 0.335 ? this.dimBackground : this.showHud) ? 'check-on' : 'check-off';
    }
    if (phase === 'mods') {
      if (!contains(modPanel, x, y) || contains(closeModal, x, y)) {
        this.close();
        return 'menuback';
      }
      const options = this.availableMods();
      const index = options.findIndex((_, i) => contains(modCard(i, options.length), x, y));
      if (index === -1) return;
      return this.toggleMod(options[index]!.key);
    }
    if (phase === 'mode') {
      const mode = modes.findIndex((_, i) => contains(modeCard(i), x, y));
      if (mode !== -1) this.modeOverride = mode;
      this.close();
      return mode === -1 ? 'menuback' : 'click-short-confirm';
    }
    if (contains(modsButton, x, y)) {
      this.mods();
      return 'select-expand';
    }
    if (contains(modeButton, x, y)) {
      this.panel = 'mode';
      return 'select-expand';
    }
    if (contains(randomButton, x, y)) {
      this.selectedSong = (this.selectedSong + 1) % examples.length;
      return 'select-difficulty';
    }
    if (contains(backButton, x, y)) {
      this.selectedSong = 0;
      return 'menuback';
    }
    const found = examples.findIndex((_, i) => contains(row(i), x, y));
    if (found !== -1) this.selectedSong = found;
    if (found !== -1 || contains(openButton, x, y)) {
      this.open(now);
      return 'select-expand';
    }
  }
  draw(ctx: CanvasRenderingContext2D, skin: Skin, mode: number, now: number) {
    if (!ctx.canvas.width || !ctx.canvas.height) return;
    if (mode !== this.inputMode) {
      this.inputMode = mode;
      this.modeOverride = undefined;
    }
    this.displayedMode = this.modeOverride ?? (modeIDs[mode] ? mode : 0);
    const scene = new Preview(ctx, skin, now);
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.backdrop(scene);
    this.songs(scene);
    switch (this.phase(now)) {
      case 'mods':
        this.paintMods(scene);
        break;
      case 'mode':
        this.paintModes(scene);
        break;
      case 'loading':
        this.paintLoading(scene);
        break;
    }
    ctx.restore();
  }
  private backdrop(p: Preview) {
    const gradient = p.ctx.createLinearGradient(0, 0, p.w, p.h);
    gradient.addColorStop(0, '#162744');
    gradient.addColorStop(0.56, '#281c42');
    gradient.addColorStop(1, '#101726');
    p.ctx.fillStyle = gradient;
    p.ctx.fillRect(0, 0, p.w, p.h);
    const withBackground = p.image(
      'menu-background',
      [0, 0, 1, 1],
      'cover',
      this.dimBackground ? 0.38 : 0.85,
    );
    if (!withBackground) {
      // A quiet, original constellation behind the fictional song list.
      for (let i = 0; i < 21; i++)
        p.circle(
          0.02 + ((i * 31) % 97) / 100,
          0.16 + ((i * 13) % 63) / 100,
          i % 4 === 0 ? 0.0018 : 0.0009,
          tones.outline,
        );
      p.circle(0.26, 0.49, 0.235, tones.subtle, 0.001);
      p.circle(0.26, 0.49, 0.275, tones.subtle, 0.001);
    }
    p.rect([0, 0, 1, 0.145], tones.surface, undefined, 0);
    p.rect([0, 0.862, 1, 0.138], tones.surface, undefined, 0);
    p.image('songselect-top', [0, 0, 1, 0.145], 'cover', 0.75);
    p.image('songselect-bottom', [0, 0.862, 1, 0.138], 'cover', 0.75);
    p.text('Song selection', 0.046, 0.06, 0.031, tones.text, 700);
    p.text('Studio preview', 0.046, 0.108, 0.017, tones.supporting);
    const mode = this.displayedMode;
    const logo = 'mode-' + modeIDs[mode];
    p.image('selection-tab', [0.73, 0.03, 0.226, 0.085]);
    p.text(modes[mode]!, 0.84, 0.077, 0.019, tones.text, 700, 0.105);
    p.image(logo + '-small', [0.762, 0.043, 0.063, 0.067]);
    const beat = 60_000 / examples[this.selectedSong]!.bpm;
    const pulse = 1 + 0.1 * Math.pow(1 - (Math.max(0, p.now) % beat) / beat, 3);
    p.circle(0.972, 0.93, 0.022 * pulse, p.accent, 0.002);
    p.circle(0.972, 0.93, 0.0165 * pulse, tones.subtle);
    const radius = (0.042 * p.unit * pulse) / p.w;
    const height = (0.042 * p.unit * pulse) / p.h;
    if (!p.image(logo, [0.972 - radius / 2, 0.93 - height / 2, radius, height])) {
      p.circle(0.972, 0.93, 0.011 * pulse, p.accent, 0.0015);
      p.circle(0.972, 0.93, 0.004 * pulse, p.accent);
    }
  }
  private songs(p: Preview) {
    const selected = examples[this.selectedSong]!;
    p.text('PRACTICE ROOM', 0.08, 0.385, 0.015, p.accent, 650);
    p.text(selected.title, 0.08, 0.475, 0.054, tones.text, 720, 0.4);
    p.text(
      `${selected.artist}  ·  ${selected.diff}`,
      0.08,
      0.553,
      0.022,
      tones.supporting,
      500,
      0.4,
    );
    p.text(
      `${selected.bpm} BPM  ·  Fictional difficulty`,
      0.08,
      0.622,
      0.017,
      tones.supporting,
      500,
      0.4,
    );
    p.button(openButton, 'button-middle', 'Open sample song', true);
    for (let i = 0; i < examples.length; i++) {
      const song = examples[i]!;
      const area = row(i);
      const [, y] = area;
      const current = i === this.selectedSong;
      p.rect(
        area,
        current ? 'rgba(239, 151, 223, 0.20)' : tones.surface,
        current ? p.accent : tones.outline,
      );
      p.image('menu-button-background', area, 'cover', current ? 0.76 : 0.47);
      p.rect([0.522, y + 0.018, 0.004, 0.088], current ? p.accent : tones.outline);
      p.text(song.title, 0.547, y + 0.039, 0.024, tones.text, 660, 0.3);
      p.text(
        `${song.artist} · ${song.diff} · ${song.bpm} BPM`,
        0.547,
        y + 0.087,
        0.016,
        tones.supporting,
        500,
        0.34,
      );
      p.image('star', [0.899, y + 0.027, 0.028, 0.032]);
    }
    p.button(backButton, 'menu-back', 'Back');
    p.button(modeButton, this.panel === 'mode' ? 'selection-mode-over' : 'selection-mode', 'Mode');
    p.button(modsButton, this.panel === 'mods' ? 'selection-mods-over' : 'selection-mods', 'Mods');
    p.button(randomButton, 'selection-random', 'Next sample');
  }
  private paintMods(p: Preview) {
    p.rect([0, 0, 1, 1], 'rgba(9, 12, 24, 0.64)', undefined, 0);
    p.rect(modPanel, tones.dark, tones.outline);
    p.text('Game modifiers', 0.114, 0.195, 0.03, tones.text, 710);
    p.button(closeModal, '', '×');
    const options = this.availableMods();
    options.forEach((mod, i) => {
      const area = modCard(i, options.length);
      const [x, y, w, h] = area;
      const active = this.selectedMods.has(mod.key);
      p.rect(
        area,
        active ? 'rgba(235, 144, 217, 0.2)' : tones.surface,
        active ? p.accent : tones.outline,
      );
      if (!p.image('selection-mod-' + mod.key, [x + 0.01, y + 0.004, w - 0.02, h * 0.69])) {
        p.text(
          mod.short,
          x + 0.015,
          y + 0.038,
          0.024,
          active ? p.accent : tones.text,
          730,
          w - 0.03,
        );
      }
      p.text(mod.title, x + 0.013, y + h * 0.805, 0.013, tones.supporting, 570, w - 0.026);
    });
  }
  private paintModes(p: Preview) {
    p.rect(modePanel, tones.dark, tones.outline);
    modes.forEach((label, mode) => {
      const area = modeCard(mode);
      const [x, y, w, h] = area;
      p.rect(
        area,
        mode === this.displayedMode ? 'rgba(235, 144, 217, 0.2)' : tones.surface,
        tones.outline,
      );
      p.image(`mode-${modeIDs[mode]}-med`, [x + 0.007, y + 0.009, 0.052, h - 0.018]);
      p.text(label, x + 0.065, y + h / 2, 0.017, tones.text, 620, w - 0.08);
    });
  }
  private paintLoading(p: Preview) {
    const song = examples[this.selectedSong]!;
    const remaining = Math.max(0, (this.loadingUntil - p.now) / loadingDuration);
    p.rect([0, 0, 1, 1], 'rgba(9, 12, 24, 0.64)', undefined, 0);
    p.rect(loadingPanel, tones.dark, tones.outline);
    p.text('Visual settings', 0.215, 0.116, 0.033, tones.text, 710);
    p.text(`${song.artist} · ${song.title} [${song.diff}]`, 0.215, 0.18, 0.019, tones.supporting);
    p.rect([0.215, 0.226, 0.57, 0.006], tones.subtle, undefined, 0);
    if (remaining > 0) p.rect([0.215, 0.226, 0.57 * remaining, 0.006], p.accent, undefined, 0);
    this.setting(p, 0.299, 'Background dim', this.dimBackground);
    this.setting(p, 0.359, 'Show HUD', this.showHud);
    p.text(
      'Sample returns to song selection automatically',
      0.215,
      0.415,
      0.013,
      tones.supporting,
      500,
      0.55,
    );
  }
  private setting(p: Preview, y: number, label: string, checked: boolean) {
    p.rect(
      [0.215, y - 0.014, 0.017, 0.028],
      checked ? p.accent : tones.subtle,
      tones.outline,
      0.003,
    );
    p.text(label, 0.251, y, 0.016);
  }
}
