import type { Skin } from '@osu-toolbox/module-replay-viewer/desktop';

type Rect = readonly [x: number, y: number, width: number, height: number];
const tones = {
  text: '#f5f7ff',
  supporting: '#a6b3cd',
  subtle: 'rgba(198, 214, 251, 0.12)',
  outline: 'rgba(198, 214, 251, 0.24)',
  dark: '#0d1426',
};
import { examples } from './song-data';
import { drawLazerSong, hitLazerSong } from './lazer-song';
import { drawStableMods, hitMod, modShortcut } from './stable-mods';
const modes = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'];
const modeIDs = ['osu', 'taiko', 'fruits', 'mania'];
const loadingPanel: Rect = [0.17, 0.045, 0.66, 0.405];
// Stable uses a 768-high skin grid. Full-width textures and the edge-anchored
// cookie are independent of the SD origin of the control strip.
function geometry(aspect: number) {
  const width = Math.max(1024, 768 * aspect);
  const footer = (x: number, w: number): Rect => [x / width, 678 / 768, w / width, 90 / 768];
  const cookie = [1 - 62 / width, 1 - 45 / 768] as const;
  return {
    width,
    cookie,
    back: footer(0, 220),
    buttons: [footer(224, 92), footer(316, 77), footer(393, 77), footer(470, 77)],
    mode: (i: number): Rect => [218 / width, 0.727 - i * 0.166, 330 / width, 0.161],
    options: (i: number): Rect => [0.232, 0.285 + i * 0.104, 0.536, 0.087],
  };
}
const controlsBar = ['mode', 'mods', 'random', 'options'];
const buttonNames = ['Mode', 'Mods', 'Random', 'Options'];
const optionNames = ['Manage collections', 'Delete beatmap…', 'Edit beatmap', 'Cancel'];
const songListTop = 0.152;
const songListBottom = 0.884;
const row = (i: number): Rect => [0.552 + 0.003 * i * i, 0.402 + i * 0.121, 0.53, 0.116];
function songIndex(active: number, distance: number) {
  return (active + distance + examples.length) % examples.length;
}
const loadingDuration = 2500;
export type StableMod = {
  key: string;
  short: string;
  title: string;
  modes?: readonly number[];
  previewOnly?: boolean;
};

// The asset inspector also exposes variants that share a slot in stable.
const controls: readonly StableMod[] = [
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
  { key: 'target', short: 'TP', title: 'Target Practice', modes: [0], previewOnly: true },
  { key: 'touchdevice', short: 'TD', title: 'Touch Device', modes: [0], previewOnly: true },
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
  ['nofail', 'perfect', 'suddendeath', 'relax', 'relax2'],
  ['suddendeath', 'perfect', 'autoplay', 'cinema'],
  ['spunout', 'relax2', 'autoplay', 'cinema'],
  ['autoplay', 'cinema', 'relax', 'relax2'],
  ['hidden', 'fadein'],
  [...Array.from({ length: 9 }, (_, i) => `key${i + 1}`)],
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
  // Native-size art is allowed to extend outside its nominal button. Large
  // selection-mode and mode-*-small overlays often form the entire footer.
  native(
    name: string,
    x: number,
    y: number,
    origin: 'bottom' | 'center' | 'left-center' | 'top' = 'bottom',
    resize?: 'stretch' | 'extendRight',
  ) {
    const frames = this.skin.animations?.[name];
    const i = frames?.length
      ? Math.floor(
          (Math.max(0, this.now) * (this.skin.legacy?.frameRate || frames.length)) / 1000,
        ) % frames.length
      : 0;
    const image = frames?.[i] ?? this.skin.images[name];
    if (!image?.naturalWidth || !image.naturalHeight) return false;
    const density = this.skin.density?.[frames?.length ? name + '-' + i : name] ?? 1;
    const unit = Math.min(this.w / 1024, this.h / 768) / density;
    const w = resize === 'stretch' ? this.w : image.naturalWidth * unit;
    const h = image.naturalHeight * unit;
    if (resize === 'extendRight' && w < this.w) {
      // The right edge extends across wide displays without resizing the header layout.
      this.ctx.drawImage(
        image,
        image.naturalWidth - 1,
        0,
        1,
        image.naturalHeight,
        w,
        0,
        this.w - w,
        h,
      );
    }
    this.ctx.drawImage(
      image,
      this.w * x - (origin === 'center' ? w / 2 : 0),
      this.h * y -
        (origin === 'center' || origin === 'left-center' ? h / 2 : origin === 'bottom' ? h : 0),
      w,
      h,
    );
    return true;
  }
  center(
    value: string,
    x: number,
    y: number,
    size: number,
    color: string,
    max = 0.5,
    weight = 550,
  ) {
    const { ctx } = this;
    ctx.fillStyle = color;
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'center';
    ctx.font = weight + ' ' + size * this.unit + 'px "Inter Variable",sans-serif';
    ctx.fillText(value, x * this.w, y * this.h, max * this.w);
  }
}
/** Fictional stable-inspired skin preview. It neither starts a game nor requires songs on disk. */
export class SongScene {
  selectedSong = 0;
  get sampleTitle() {
    return examples[this.selectedSong]!.title;
  }
  private readonly modsByMode = modes.map(() => new Set<string>());
  get selectedMods() {
    return this.modsByMode[this.displayedMode]!;
  }
  hover?: [number, number];
  private aspect = 16 / 9;
  private panel: 'mods' | 'mode' | 'options' | null = null;
  private loadingUntil = -Infinity;
  private displayedMode = 0;
  private modeOverride: number | undefined;
  private inputMode = 0;
  showHud = true;
  dimBackground = true;

  phase(now: number, lazer = false) {
    if (now < this.loadingUntil) return 'loading';
    if (lazer && this.panel === 'mods') return 'songs';
    return this.panel ?? 'songs';
  }
  open(now: number) {
    this.panel = null;
    this.loadingUntil = now + loadingDuration;
  }
  private setMode(mode: number) {
    if (mode !== this.inputMode) {
      this.inputMode = mode;
      this.modeOverride = undefined;
    }
    this.displayedMode = this.modeOverride ?? (modeIDs[mode] ? mode : 0);
  }
  showMods(mode?: number, lazer = false): 'select-expand' | undefined {
    if (lazer) return;
    if (mode !== undefined) {
      this.modeOverride = undefined;
      this.setMode(mode);
    }
    const open = this.panel === 'mods';
    this.loadingUntil = -Infinity;
    this.panel = 'mods';
    if (!open) return 'select-expand';
  }
  mods(lazer = false): 'select-expand' | 'menuback' | undefined {
    if (lazer) return;
    if (this.panel !== 'mods') return this.showMods();
    this.close();
    return 'menuback';
  }
  close() {
    this.panel = null;
    this.loadingUntil = -Infinity;
  }
  availableMods(lazer = false) {
    return lazer ? [] : modesMods[this.displayedMode]!;
  }
  resetMods(lazer = false): 'check-off' | undefined {
    if (lazer || !this.selectedMods.size) return;
    this.selectedMods.clear();
    return 'check-off';
  }
  replaceMods(value: string) {
    this.selectedMods.clear();
    for (const key of value.split(',')) {
      if (key && !this.selectedMods.has(key)) this.toggleMod(key);
    }
  }
  toggleMod(key: string, lazer = false): 'check-on' | 'check-off' | undefined {
    if (!this.availableMods(lazer).some((mod) => mod.key === key && !mod.previewOnly)) return;
    if (this.selectedMods.delete(key)) return 'check-off';
    for (const group of mutuallyExclusive) {
      if (group.includes(key)) for (const id of group) this.selectedMods.delete(id);
    }
    if (this.displayedMode === 3 && ['fadein', 'hidden', 'flashlight'].includes(key)) {
      this.selectedMods.delete('hidden');
      this.selectedMods.delete('fadein');
      this.selectedMods.delete('flashlight');
    }
    this.selectedMods.add(key);
    return 'check-on';
  }
  private act(key: string | undefined) {
    if (!key) return;
    if (key === 'close') {
      this.close();
      return 'menuback';
    }
    if (key === 'reset') return this.resetMods();
    return this.toggleMod(key);
  }
  shortcut(e: KeyboardEvent) {
    if (
      e.defaultPrevented ||
      e.isComposing ||
      e.repeat ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      document.querySelector('[role="dialog"]:not([data-state="closed"])') ||
      (e.target instanceof Element &&
        e.target.closest('select,input,textarea,[contenteditable=true]'))
    )
      return;
    const key = e.key.toLowerCase();
    const action =
      this.panel === 'mods' ? modShortcut(e.key, this.displayedMode, this.selectedMods) : undefined;
    if (!action && !['f1', 'f2', 'f3'].includes(key) && !(key === 'escape' && this.panel)) return;
    e.preventDefault();
    if (action) return this.act(action);
    if (key === 'f1') return this.mods();
    if (key === 'escape') return this.act('close');
    if (key === 'f2') return this.random(e.shiftKey ? -1 : 1);
    this.panel = 'options';
    return 'select-expand';
  }
  private random(step: number) {
    this.selectedSong = songIndex(this.selectedSong, step);
    this.close();
    return 'select-difficulty';
  }
  click(x: number, y: number, now: number, lazer = false): string | undefined {
    if (lazer) {
      if (this.phase(now, true) === 'loading') {
        this.close();
        return 'menuback';
      }
      const hit = hitLazerSong(x, y, this.selectedSong, this.aspect);
      if (hit === 'open') {
        this.open(now);
        return 'select-expand';
      }
      if (hit === 'back') {
        this.selectedSong = 0;
        return 'menuback';
      }
      if (typeof hit === 'number') {
        this.selectedSong = hit;
        return 'select-difficulty';
      }
      return;
    }
    const phase = this.phase(now, lazer);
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
    const g = geometry(this.aspect);
    if (phase === 'mods')
      return this.act(hitMod(x, y, this.aspect, this.displayedMode, this.selectedMods));
    if (phase === 'options') {
      this.close();
      return optionNames.some((_, i) => contains(g.options(i), x, y))
        ? 'click-short-confirm'
        : 'menuback';
    }
    if (phase === 'mode') {
      const mode = modes.findIndex((_, i) => contains(g.mode(i), x, y));
      if (mode !== -1) {
        this.modeOverride = mode;
        this.setMode(this.inputMode);
      }
      this.close();
      return mode === -1 ? 'menuback' : 'click-short-confirm';
    }
    if (contains(g.back, x, y)) {
      this.selectedSong = 0;
      return 'menuback';
    }
    switch (g.buttons.findIndex((b) => contains(b, x, y))) {
      case 0:
        this.panel = 'mode';
        return 'select-expand';
      case 1:
        return this.mods();
      case 2:
        return this.random(1);
      case 3:
        this.panel = 'options';
        return 'select-expand';
    }
    if (Math.hypot((x - g.cookie[0]) * g.width, (y - g.cookie[1]) * 768) < 105) {
      this.open(now);
      return 'select-expand';
    }
    if (y > songListTop && y < songListBottom) {
      for (let i = -3; i <= 3; i++)
        if (contains(row(i), x, y)) {
          if (i === 0) {
            this.open(now);
            return 'select-expand';
          }
          this.selectedSong = songIndex(this.selectedSong, i);
          return 'select-difficulty';
        }
    }
  }
  draw(ctx: CanvasRenderingContext2D, skin: Skin, mode: number, now: number, lazer = false) {
    if (!ctx.canvas.width || !ctx.canvas.height) return;
    this.setMode(mode);
    this.aspect = ctx.canvas.width / ctx.canvas.height;
    ctx.save();
    try {
      if (lazer) {
        ctx.setTransform(ctx.canvas.width, 0, 0, ctx.canvas.height, 0, 0);
        drawLazerSong(ctx, skin, now, mode, this.selectedSong, this.phase(now, true) === 'loading');
        return;
      }
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      const scene = new Preview(ctx, skin, now);
      this.base(scene);
      this.bars(scene);
      switch (this.phase(now)) {
        case 'mods':
          drawStableMods(
            ctx,
            skin,
            this.displayedMode,
            this.selectedMods,
            this.availableMods(),
            this.hover,
          );
          break;
        case 'mode':
          this.paintModes(scene);
          break;
        case 'loading':
          this.paintLoading(scene);
          break;
        case 'options':
          this.options(scene);
          break;
      }
    } finally {
      ctx.restore();
    }
  }
  // The ranking list and song cards are stationary. Cache only the latest
  // frame per canvas, and keep the pulse and animated skin controls live.
  private backgrounds = new WeakMap<
    HTMLCanvasElement,
    { bitmap: HTMLCanvasElement; skin: Skin; key: string }
  >();
  private base(p: Preview) {
    const canvas = p.ctx.canvas;
    const key = [p.w, p.h, this.selectedSong, this.dimBackground, ...this.selectedMods].join('/');
    const cached = this.backgrounds.get(canvas);
    if (cached?.key === key && cached.skin === p.skin) {
      p.ctx.drawImage(cached.bitmap, 0, 0);
      return;
    }
    if (!canvas.ownerDocument || p.w * p.h > 3_000_000) {
      this.backdrop(p);
      this.songs(p);
      return;
    }
    const bitmap = cached?.bitmap ?? canvas.ownerDocument.createElement('canvas');
    bitmap.width = p.w;
    bitmap.height = p.h;
    const bg = bitmap.getContext('2d');
    if (!bg) {
      this.backdrop(p);
      this.songs(p);
      return;
    }
    const preview = new Preview(bg, p.skin, p.now);
    this.backdrop(preview);
    this.songs(preview);
    this.backgrounds.set(canvas, { bitmap, skin: p.skin, key });
    p.ctx.drawImage(bitmap, 0, 0);
  }
  private backdrop(p: Preview) {
    const { ctx, w, h } = p;
    const gradient = ctx.createLinearGradient(0, 0, w * 0.34, h);
    gradient.addColorStop(0, '#172640');
    gradient.addColorStop(0.46, '#805689');
    gradient.addColorStop(0.65, '#ed9980');
    gradient.addColorStop(1, '#202038');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, w, h);
    if (!p.image('menu-background', [0, 0, 1, 1], 'cover', 0.83)) {
      p.circle(0.375, 0.539, 0.046, '#ffdfb6');
      for (let j = 0; j < 3; j++) {
        ctx.fillStyle = ['#764967', '#513654', '#292343'][j]!;
        ctx.beginPath();
        ctx.moveTo(0, h);
        for (let i = 0; i < 45; i++)
          ctx.lineTo(
            (i * w) / 44,
            h *
              (0.57 +
                j * 0.088 -
                0.055 * Math.sin(i * 0.58 + j * 4) -
                0.021 * Math.cos(i * 1.33 + j * 0.82)),
          );
        ctx.lineTo(w, h);
        ctx.fill();
      }
      for (let i = 0; i < 39; i++)
        p.circle(
          ((i * 71) % 97) / 100,
          0.16 + ((i * 47) % 31) / 100,
          0.00045 + (i % 5) * 0.00016,
          '#ffffff80',
        );
    }
    p.rect([0, 0, 1, 1], this.dimBackground ? '#07081b47' : '#0d132416', undefined, 0);
  }
  private fullMenuArt(skin: Skin) {
    // Stable skins sometimes draw the complete menu using a bottom-aligned
    // mode button or a centered mode icon. Account for SD and HD textures.
    const height = (name: string) =>
      (skin.images[name]?.naturalHeight ?? 0) / (skin.density?.[name] ?? 1);
    return (
      height('selection-mode') >= 665 ||
      height('mode-' + modeIDs[this.displayedMode] + '-small') >= 1200
    );
  }
  private songs(p: Preview) {
    const { ctx, w, h } = p;
    const { width: gridWidth } = geometry(this.aspect);
    const players = ['You', 'Nori', 'Kai', 'Rin', 'Sky'];
    for (let i = 0; i < players.length; i++) {
      const y = 0.252 + i * 0.104;
      p.rect([0.003, y, 0.267, 0.098], i === 0 ? '#573f59dc' : '#1b1622bf', '#d7c7d12d', 0.004);
      const rank = ['s', 'a', 'a', 'b', 'c'][i]!;
      if (!p.image('ranking-' + rank + '-small', [0.009, y + 0.018, 0.043, 0.062]))
        p.center(
          rank.toUpperCase(),
          0.03,
          y + 0.047,
          0.028,
          ['#f9d348', '#90f576', '#90f576', '#7bb8ff', '#ff99cc'][i]!,
          0.036,
          800,
        );
      p.text(players[i]!, 0.059, y + 0.023, 0.016, '#fff', 650, 0.103);
      p.text(
        (5934072 - i * 712190).toLocaleString('en-US') + ' (' + (826 - i * 103) + 'x)',
        0.06,
        y + 0.054,
        0.012,
        '#ddd9e8',
        500,
        0.152,
      );
      p.text(
        i === 0 ? 'Personal best' : i + 1 + ' days ago',
        0.06,
        y + 0.079,
        0.0105,
        '#adabb7',
        480,
        0.124,
      );
      p.text((99.26 - i * 3.65).toFixed(2) + '%', 0.201, y + 0.079, 0.011, '#eee9f2', 550, 0.063);
      p.center('#' + (i + 1), 0.234, y + 0.035, 0.03, '#ffffff2b', 0.068);
    }
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, songListTop * h, w, (songListBottom - songListTop) * h);
    ctx.clip();
    for (let i = -3; i <= 3; i++) {
      const index = songIndex(this.selectedSong, i),
        song = examples[index]!;
      const [x, y, rw, rh] = row(i),
        current = i === 0;
      const thumb = Math.min(0.094, 0.148 / this.aspect);
      const left = x + thumb + 0.01;
      const card: Rect = [x + thumb, y, rw, rh];
      // Stable's thumbnail starts nine SD pixels into the button texture.
      // Retain transparent padding and HD density around the supplied tile.
      ctx.save();
      ctx.globalAlpha *= current ? 1 : 0.6;
      const custom = p.native(
        'menu-button-background',
        x - 9 / gridWidth,
        y + rh / 2,
        'left-center',
      );
      ctx.restore();
      if (!custom)
        p.rect(card, current ? '#e6e8f2' : '#292e56a8', current ? '#fff' : '#ffffff70', 0.006);
      const palette = [
        '#cd859d',
        '#719bb7',
        '#77629f',
        '#dd9166',
        '#7b90c4',
        '#ab8793',
        '#cdd387',
        '#4b948a',
      ];
      p.rect([x, y + 0.002, thumb, rh - 0.004], palette[index]!, undefined, 0.002);
      ctx.save();
      ctx.beginPath();
      ctx.rect(x * w, (y + 0.002) * h, thumb * w, (rh - 0.004) * h);
      ctx.clip();
      p.circle(x + thumb * 0.48, y + 0.079, 0.035, '#35225173');
      p.circle(x + thumb * 0.8, y + 0.039, 0.013, '#fff2c2cb');
      ctx.restore();
      const ink = current
        ? (p.skin.legacy?.songSelectActiveText ?? (custom ? '#fff' : '#222637'))
        : (p.skin.legacy?.songSelectInactiveText ?? '#fff');
      ctx.save();
      ctx.globalAlpha *= current ? 1 : 0.62;
      p.text(song.title, left, y + 0.023, 0.017, ink, 500, 0.27);
      p.text(song.artist + '  //  Nori', left, y + 0.046, 0.012, ink, 500, 0.27);
      ctx.globalAlpha = 1;
      p.text(song.diff, left, y + 0.069, 0.012, ink, 670, 0.27);
      const filled = 3 + (index % 4);
      for (let k = 0; k < 10; k++) {
        const sx = left + k * 0.0227;
        const solid = k < filled;
        if (!p.image('star', [sx, y + 0.082, 0.017, 0.013], 'contain', solid ? 1 : 0.22))
          p.rect([sx, y + 0.09, 0.011, 0.006], solid ? '#efecdd' : '#ffffff25', undefined, 0);
      }
      ctx.restore();
    }
    ctx.restore();

    if (this.selectedMods.size) {
      let n = 0;
      for (const name of this.selectedMods) {
        const x = 0.87 - n++ * 0.04;
        if (!p.image('selection-mod-' + name, [x, 0.801, 0.042, 0.07]))
          p.center(
            controls.find((mod) => mod.key === name)?.short ?? name,
            x + 0.02,
            0.84,
            0.015,
            '#fff',
            0.043,
            740,
          );
      }
    }
  }
  private bars(p: Preview) {
    const active = examples[this.selectedSong]!,
      g = geometry(this.aspect);
    const { w } = p;
    const logo = 'mode-' + modeIDs[this.displayedMode];
    const over = (bounds: Rect) => !!this.hover && contains(bounds, this.hover[0], this.hover[1]);
    const topArt = p.native('songselect-top', 0, 0, 'top', 'extendRight');
    const artwork = this.fullMenuArt(p.skin);
    if (!artwork && !topArt) {
      const { ctx, h } = p;
      ctx.beginPath();
      ctx.moveTo(0, 0.192 * h);
      ctx.lineTo(0.264 * w, 0.192 * h);
      ctx.quadraticCurveTo(0.3 * w, 0.105 * h, 0.396 * w, 0.105 * h);
      ctx.lineTo(w, 0.105 * h);
      ctx.strokeStyle = '#7789bc';
      ctx.lineWidth = 0.004 * h;
      ctx.stroke();
      ctx.lineTo(w, 0);
      ctx.lineTo(0, 0);
      ctx.closePath();
      ctx.fillStyle = '#0c0e18';
      ctx.fill();
    }
    if (!p.skin.images['songselect-bottom'])
      p.rect([0, 0.884, 1, 0.116], '#15111fe8', undefined, 0);
    // Preview the pulse first. Oversized skin artwork can mask or decorate
    // the cookie just as it does in stable.
    const [cx, cy] = g.cookie;
    const beat = ((p.now * active.bpm) / 60000) % 1;
    const pulse = 1 + 0.065 * Math.pow(1 - beat, 3);
    const radius = ((101 * w) / g.width / p.unit) * pulse;
    p.circle(cx, cy, radius * 1.17, '#ffffff2c');
    p.circle(cx, cy, radius, '#fff');
    p.circle(cx, cy, radius * 0.91, '#ec68a2');
    p.circle(cx - 0.018, cy - 0.027, radius * 0.53, '#ffc1df40');
    p.center('osu!', cx - 0.003, cy, 0.041 * pulse, '#fff', 0.097, 820);
    p.native('songselect-bottom', 0, 1, 'bottom', 'stretch');
    const avatar = Math.min(0.1, 0.098 / this.aspect);
    const cardX = Math.max(0.458, 560 / g.width),
      cardW = Math.min(0.849 - cardX, 322 / g.width);
    p.rect([cardX, 0.901, cardW, 0.099], '#191421dc', undefined, 0.002);
    p.rect([cardX, 0.901, avatar, 0.099], '#795f89', undefined, 0.002);
    p.circle(cardX + avatar / 2, 0.934, 0.012, '#ffdbea');
    p.circle(cardX + avatar / 2, 0.999, 0.021, '#ffdbea');
    const tx = cardX + avatar + 0.006;
    p.text('You', tx, 0.915, 0.015, '#fff', 650, cardW - avatar - 0.012);
    p.text('Performance: 6,412pp', tx, 0.942, 0.0106, '#ece4ef', 480, cardW - avatar - 0.012);
    p.text('Accuracy: 98.42%', tx, 0.963, 0.0106, '#ece4ef', 480, cardW - avatar - 0.012);
    p.text('Lv100', tx, 0.985, 0.0109, 'white', 560, 0.037);
    p.rect(
      [tx + 0.044, 0.981, Math.max(0.005, cardW - avatar - 0.06), 0.008],
      '#5b4c5e',
      undefined,
      0.002,
    );
    p.rect(
      [tx + 0.044, 0.981, Math.max(0.005, cardW - avatar - 0.06) * 0.68, 0.008],
      '#f8be58',
      undefined,
      0.002,
    );
    p.center('#12,345', cardX + cardW * 0.802, 0.915, 0.015, '#dad1dfa6', cardW * 0.353, 680);
    if (!p.native('menu-back', 0, 1)) {
      p.rect(
        [-0.02, 0.895, g.back[2] + 0.009, 0.127],
        over(g.back) ? '#f188ac' : '#d54879',
        undefined,
        0.024,
      );
      p.center('‹  Back', g.back[2] * 0.46, 0.947, 0.024, '#fff', g.back[2] * 0.88, 650);
    }
    g.buttons.forEach((area, i) => {
      const [x, y, bw, bh] = area,
        name = 'selection-' + controlsBar[i];
      const active = over(area);
      const base = p.native(name, x, 1);
      const highlighted = active && p.native(name + '-over', x, 1);
      if (!base && !highlighted) {
        p.rect(
          [x + 0.001, y + 0.003, bw - 0.002, bh],
          active ? '#b24e79' : '#f2eaf11a',
          '#ffffff47',
          0.004,
        );
        p.center(buttonNames[i]!, x + bw / 2, y + 0.082, 0.012, '#fff', bw * 0.96, 580);
        if (i > 0)
          p.center(
            ['', 'F1', 'F2', 'F3'][i]!,
            x + bw / 2,
            y + 0.033,
            0.016,
            '#ffbbd7',
            bw * 0.86,
            750,
          );
      }
    });
    const modeX = 270 / g.width;
    if (!p.native(logo + '-small', modeX, 0.926, 'center')) {
      p.circle(modeX, 0.926, 0.009, '#fff', 0.002);
      p.center(String(this.displayedMode + 1), modeX, 0.926, 0.011, '#fff', 0.016, 600);
    }
    // The map, sorting and ranking values are live text above the menu art.
    p.text(modes[this.displayedMode]!, 0.006, 0.023, 0.012, '#9bd5f5', 720, 0.016);
    p.text(
      active.artist + ' - ' + active.title + ' [' + active.diff + ']',
      0.027,
      0.017,
      0.018,
      '#fff',
      500,
      0.503,
    );
    p.text('Mapped by Nori', 0.028, 0.039, 0.012, '#fff', 550, 0.28);
    p.text(
      'Length: 03:16   BPM: ' + active.bpm + '   Objects: 826',
      0.003,
      0.063,
      0.0115,
      '#fff',
      600,
      0.34,
    );
    p.text('Circles: 495   Sliders: 330   Spinners: 1', 0.003, 0.087, 0.0105, '#eeeafd', 480, 0.33);
    p.text('CS:4  AR:9  OD:8  HP:6   ★ 5.62', 0.003, 0.107, 0.0088, '#eeeafd', 520, 0.32);
    for (const [i, label] of ['No Grouping', 'By Title'].entries()) {
      const x = 0.651 + i * 0.197;
      p.text(
        i ? 'Sort' : 'Group',
        x - (i ? 0.043 : 0.063),
        0.053,
        0.019,
        i ? '#b2c993' : '#91afce',
        400,
        i ? 0.04 : 0.064,
      );
      p.rect([x, 0.037, 0.14, 0.03], '#10101ae8', '#ffffff65', 0.003);
      p.text(label, x + 0.003, 0.052, 0.013, '#fff', 500, 0.122);
      p.text('⌄', x + 0.122, 0.049, 0.018, '#fff', 600, 0.015);
    }
    const labels = ['Collections', 'Recently Played', 'By Artist', 'By Difficulty', 'No Grouping'];
    for (const [i, label] of labels.entries()) {
      const x = 0.539 + i * 0.0896;
      const area: Rect = [x, 0.069, 0.0896, 0.03];
      if (!p.image('selection-tab', area, 'cover', i === 4 ? 1 : 0.77) && !artwork)
        p.rect(area, i === 4 ? '#6e6e7b' : '#482538', '#ffffff35', 0.001);
      p.center(label, x + 0.0448, 0.086, 0.01, '#fff', 0.085, 560);
    }
    const rankY = 0.1515;
    p.rect([0.005, rankY, 0.226, 0.032], '#14121dcc', '#ffffff52', 0.003);
    p.text('Local Ranking', 0.009, rankY + 0.016, 0.013, tones.text, 510, 0.195);
    p.text('⌄', 0.212, rankY + 0.011, 0.018, '#fff', 600, 0.017);
    p.rect([0.643, 0.108, 0.357, 0.043], '#0b09167a', undefined, 0);
    p.text('Search:', 0.744, 0.127, 0.014, '#d0fc5c', 650);
    p.text('Type to search!', 0.794, 0.127, 0.014, '#fff', 600);
    if (this.hover) {
      const index = g.buttons.findIndex(over);
      if (index >= 0) {
        const txt = [
          'Change game mode',
          'Game modifiers (F1)',
          'Random beatmap (F2)',
          'Beatmap options (F3)',
        ][index]!;
        p.rect([this.hover[0], 0.82, 0.205, 0.05], tones.dark);
        p.text(txt, this.hover[0] + 0.008, 0.845, 0.012, 'white', 500, 0.19);
      }
    }
  }
  private paintModes(p: Preview) {
    const g = geometry(this.aspect);
    p.rect([0, 0, 1, 0.884], '#06050ddc', undefined, 0);
    modes.forEach((label, i) => {
      const area = g.mode(i),
        [x, y, w, h] = area;
      if (this.hover && contains(area, ...this.hover)) p.rect(area, '#ffffff25');
      const image = 'mode-' + modeIDs[i] + '-med';
      if (!p.image(image, [x, y, w * 0.35, h])) {
        p.circle(x + 0.16 * w, y + h / 2, 0.032, tones.outline);
        p.center(['●', '◎', '◡', '❚❚'][i]!, x + 0.16 * w, y + h / 2, 0.025, '#fff');
      }
      p.text(label, x + w * 0.37, y + h / 2, 0.023, 'white', 650, 0.25);
    });
  }
  private options(p: Preview) {
    p.rect([0, 0, 1, 1], '#070612ee', undefined, 0);
    p.center('Beatmap options', 0.5, 0.21, 0.03, '#fff');
    optionNames.forEach((opt, i) => {
      const area = geometry(this.aspect).options(i);
      p.rect(area, i === 3 ? '#545063' : '#a54573', undefined, 0.003);
      p.center(i + 1 + '. ' + opt, 0.5, area[1] + 0.043, 0.021, '#fff');
    });
    p.center('Preview only · No beatmap files will change', 0.5, 0.751, 0.014, tones.supporting);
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
