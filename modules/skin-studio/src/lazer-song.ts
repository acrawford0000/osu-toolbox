import type { Skin } from '@osu-toolbox/module-replay-viewer/desktop';
import { examples } from './song-data';

// SongSelect's native panels sit behind the full-screen SongSelect.json layer.
// Coordinates are in a 1920 × 1080 reference frame. Use the same positions for
// the carousel and hit testing so changing songs never leaves stale targets.
const cards = [
  { offset: -2, x: 1243, y: 219 },
  { offset: -1, x: 1224, y: 341 },
  { offset: 0, x: 1051, y: 469 },
  { offset: 1, x: 1214, y: 674 },
  { offset: 2, x: 1242, y: 797 },
  { offset: 3, x: 1261, y: 920 },
];
const difficulty = { x: 1080, y: 591, height: 74 };
const wrap = (i: number) => (i + examples.length) % examples.length;
const play = { x: 1796, y: 1019, radius: 155 };
const referenceAspect = 1920 / 1080;
const ranked = '#b7fb75';
const muted = '#c0d3dc';
const ink = '#182025';
const modes = ['◎', '◍', '∴', 'Ⅲ'];
const players = ['Kite', 'Halcyon', 'Rin', 'August', 'Studio'];
const maps = [
  { sky: '#355494', horizon: '#f0a9b9', accent: '#ff905e', stars: '4.35', length: '02:38' },
  { sky: '#2a275f', horizon: '#a2a1f0', accent: '#58e4dd', stars: '1.92', length: '03:16' },
  { sky: '#154566', horizon: '#70dfbd', accent: '#ff5e90', stars: '5.12', length: '02:54' },
  { sky: '#482f62', horizon: '#f4be72', accent: '#f6ef6d', stars: '3.14', length: '04:02' },
  { sky: '#324c72', horizon: '#ffb97c', accent: '#ff5975', stars: '4.79', length: '02:57' },
  { sky: '#2b3540', horizon: '#80bbc6', accent: '#c1f979', stars: '2.86', length: '03:29' },
  { sky: '#2b1e4d', horizon: '#ed708f', accent: '#bf7ff2', stars: '5.86', length: '01:53' },
  { sky: '#275e9b', horizon: '#e5f5bd', accent: '#ffb850', stars: '3.85', length: '02:43' },
];
// Multiple linked windows can repaint at display rate. Keep the static native
// scene per canvas, separate from the pulse and user layers that change each frame.
const scenes = new WeakMap<
  HTMLCanvasElement,
  {
    buffer: HTMLCanvasElement;
    mode: number;
    index: number;
    loading: boolean;
  }
>();

export function hitLazerSong(
  x: number,
  y: number,
  index: number,
  canvasAspect = referenceAspect,
): number | 'open' | 'back' | undefined {
  if (!(x >= 0 && x <= 1 && y >= 0 && y <= 1)) return;
  x *= 1920;
  y *= 1080;
  const aspect = referenceAspect / canvasAspect;
  if (Math.hypot((x - play.x) / aspect, y - play.y) <= play.radius * Math.min(1, 1 / aspect))
    return 'open';
  if (x <= 425 && y >= 979) return 'back';
  if (x >= 707 && x <= 883 && y >= 975) return wrap(index + 1);
  if (y < 283 || y >= 998) return;
  if (x >= difficulty.x && y >= difficulty.y && y < difficulty.y + difficulty.height) return 'open';
  const card = cards.find((entry) => x >= entry.x && y >= entry.y && y < entry.y + 116);
  if (card) return card.offset ? wrap(index + card.offset) : 'open';
}

/** Native chrome uses its own palette. The caller draws the skin's layout on top. */
export function drawLazerSong(
  ctx: CanvasRenderingContext2D,
  _skin: Skin,
  now: number,
  mode: number,
  index: number,
  loading: boolean,
): void {
  const { width, height } = ctx.canvas;
  if (!width || !height) return;
  if (!modes[mode]) mode = 0;
  const aspect = referenceAspect / (width / height);
  const song = examples[index]!;
  const pulse = (1 - ((Math.max(now, 0) * song.bpm) % 60000) / 60000) ** 3;
  let scene = scenes.get(ctx.canvas);
  if (
    !scene ||
    scene.buffer.width !== width ||
    scene.buffer.height !== height ||
    scene.mode !== mode ||
    scene.index !== index ||
    scene.loading !== loading
  ) {
    const buffer = scene?.buffer ?? ctx.canvas.ownerDocument?.createElement('canvas');
    const backing = buffer?.getContext('2d');
    if (backing && buffer) {
      buffer.width = width;
      buffer.height = height;
      backing.scale(width, height);
      paintMenu(backing, mode, index, loading);
      scene = { buffer, mode, index, loading };
      scenes.set(ctx.canvas, scene);
    } else {
      scene = undefined;
      paintMenu(ctx, mode, index, loading);
    }
  }
  if (scene) ctx.drawImage(scene.buffer, 0, 0, 1, 1);
  const { x, y, radius } = loading ? { x: 960, y: 256, radius: 160 } : play;
  const size = radius * (1 + 0.018 * pulse) * Math.min(1, 1 / aspect);
  ctx.save();
  ctx.scale(aspect / 1920, 1 / 1080);
  ctx.translate(x / aspect, y);
  for (const [color, scale] of [
    ['#fff', 1],
    ['#d85391', 0.9],
    ['#ef619c', 0.87],
  ] as const) {
    ctx.beginPath();
    ctx.arc(0, 0, size * scale, 0, Math.PI * 2);
    ctx.fillStyle = color;
    ctx.fill();
  }
  ctx.font = `750 ${size * 0.48}px "Inter Variable", "Segoe UI", sans-serif`;
  ctx.fillStyle = '#fff';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText('Play', 0, 0);
  ctx.restore();
}

function paintMenu(ctx: CanvasRenderingContext2D, mode: number, index: number, loading: boolean) {
  const { width, height } = ctx.canvas;
  const aspect = referenceAspect / (width / height);
  const song = examples[index]!;
  const map = maps[index]!;
  ctx.save();
  ctx.scale(1 / 1920, 1 / 1080);
  ctx.textBaseline = 'middle';

  function label(
    value: string,
    x: number,
    y: number,
    size: number,
    color = '#fff',
    weight = 600,
    max = 600,
    center = false,
  ) {
    ctx.save();
    // Counteract non-square scaling for text and glyphs on 4:3 and wide canvases.
    ctx.scale(aspect, 1);
    ctx.font = `${weight} ${size * Math.min(1, 1 / Math.sqrt(aspect))}px "Inter Variable", "Segoe UI", sans-serif`;
    ctx.fillStyle = color;
    ctx.textAlign = center ? 'center' : 'left';
    ctx.fillText(value, x / aspect, y, max / aspect);
    ctx.restore();
  }
  function panel(
    x: number,
    y: number,
    w: number,
    h: number,
    fill: string | CanvasGradient,
    skew = 0,
    radius = 14,
  ) {
    ctx.save();
    ctx.translate(x, y);
    if (skew) ctx.transform(1, 0, -skew, 1, 0, 0);
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.roundRect(0, 0, w, h, radius);
    ctx.fill();
    ctx.restore();
  }
  function disc(x: number, y: number, r: number, fill: string) {
    ctx.beginPath();
    ctx.ellipse(x, y, r * aspect, r, 0, 0, Math.PI * 2);
    ctx.fillStyle = fill;
    ctx.fill();
  }
  // Reuse a small original landscape for each fictional song's cover and backdrop.
  function landscape(i: number, x: number, y: number, w: number, h: number) {
    const theme = maps[i]!;
    ctx.save();
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, x ? 15 : 0);
    ctx.clip();
    const sky = ctx.createLinearGradient(0, y, 0, y + h);
    sky.addColorStop(0, theme.sky);
    sky.addColorStop(0.75, theme.horizon);
    sky.addColorStop(1, '#482e57');
    ctx.fillStyle = sky;
    ctx.fillRect(x, y, w, h);
    disc(x + w * (h > 300 ? 0.53 : 0.71), y + h * 0.46, h * 0.145, '#fff7dfcb');
    for (let layer = 0; layer < 3; layer++) {
      ctx.beginPath();
      ctx.moveTo(x, y + h);
      for (let j = 0; j <= 18; j++) {
        const ridge = Math.sin(j * 2.3 + i + layer) * 0.09 + Math.cos(j + i * 2) * 0.08;
        ctx.lineTo(x + (w * j) / 18, y + h * (0.6 + layer * 0.13 + ridge));
      }
      ctx.lineTo(x + w, y + h);
      ctx.fillStyle = ['#41355388', '#1c2948bb', '#101727de'][layer]!;
      ctx.fill();
    }
    const shade = ctx.createLinearGradient(x, 0, x + w, 0);
    shade.addColorStop(0, x ? '#080e19fa' : '#10172380');
    shade.addColorStop(0.54, x ? '#090e1e6e' : '#10172311');
    shade.addColorStop(1, '#14172b66');
    ctx.fillStyle = shade;
    ctx.fillRect(x, y, w, h);
    ctx.restore();
  }
  function badge(x: number, y: number, text: string, color: string, w: number, h: number) {
    panel(x, y, w, h, color, 0, h / 2);
    label(text, x + w / 2, y + h / 2, 16, ink, 800, w - 10, true);
  }
  function toolbar() {
    panel(0, 0, 1920, 70, '#191919', 0, 0);
    label('⚙', 47, 35, 35, '#fff', 500, 46, true);
    label('⌂', 145, 35, 41, '#fff', 500, 46, true);
    panel(196, 0, 280, 70, '#ffffff08', 0, 0);
    modes.forEach((icon, i) => {
      const x = 230 + 70 * i;
      const color = i === mode ? '#00ffc2' : '#fff';
      disc(x, 33, 17, color);
      disc(x, 33, 14, '#1d2023');
      if (i === 0) disc(x, 33, 10, color);
      else label(icon, x, 33, 22, color, 600, 22, true);
      if (i === mode) panel(x - 16, 63, 32, 5, '#fff');
    });
    ['◫', '‹/›', '▤', '♜', '♫', '◌', '⊕', '♪'].forEach((icon, i) =>
      label(icon, 875 + 70 * i, 35, 29, '#fff', 500, 43, true),
    );
    label('Studio', 1460, 35, 24, '#fff', 500, 82);
    panel(1547, 8, 54, 54, map.sky, 0, 8);
    label('S', 1574, 35, 28, '#fff', 750, 38, true);
    label('◷  14:12:00', 1666, 30, 23, '#fff', 500, 172);
    label('running 00:12:00', 1710, 50, 14, '#ff9dcc', 650, 136);
  }
  function summary() {
    panel(-30, 46, 995, 355, '#161f24cf', 0.2, 21);
    badge(26, 90, 'RANKED', ranked, 90, 25);
    label(song.title, 26, 153, 40, '#fff', 470);
    label(song.artist, 26, 193, 23);
    label(
      `▷  12,013       ♡  150       ◷  ${map.length}       ♫  ${song.bpm} BPM`,
      26,
      237,
      22,
      muted,
      650,
      760,
    );
    panel(-20, 266, 938, 134, '#22282bdc', 0.2);
    badge(28, 275, '★ ' + map.stars, map.accent, 86, 31);
    label(song.diff, 124, 290, 21, map.accent, 650, 140);
    label('mapped by Studio', 277, 290, 20, muted, 500);
    const objects = [
      ['Circles', 'Sliders', 'Spinners'],
      ['Hits', 'Drumrolls', 'Swells'],
      ['Fruits', 'Juice Streams', 'Banana Showers'],
      ['Notes', 'Hold Notes'],
    ][mode]!;
    objects.forEach((title, i) => {
      label(title, 26, 337 + i * 20, 15, muted, 600, 120);
      label(['284', '132', '2'][i]!, 157, 337 + i * 20, 15);
    });
    const stats: [string, number, number][] = [];
    if (mode === 0 || mode === 2) stats.push(['Circle Size', 4, 10], ['Approach Rate', 8, 10]);
    if (mode === 3) stats.push(['Key Count', 4, 18]);
    if (mode !== 2) stats.push(['Accuracy', 7, 10]);
    stats.push(['HP Drain', 5, 10]);
    if (mode === 1) stats.push(['Scroll Speed', 1, 4]);
    stats.forEach(([title, value, max], i) => {
      const x = 308 + (4 - stats.length + i) * 145;
      panel(x, 327, 132, 3, '#0a0a0a');
      panel(x, 327, (value / max) * 132, 3, map.accent);
      label(title, x, 347, 17, muted, 600, 134);
      label(String(value), x, 372, 20, '#fff', 450);
    });
  }
  function leaderboard() {
    label('Details', 26, 435, 20, muted, 500, 85);
    label('Ranking', 128, 435, 20, '#fff', 650, 95);
    panel(127, 452, 82, 3, '#57ccff');
    ['Scope    Global  ⌄', 'Sort    Score  ⌄', 'Selected Mods'].forEach((title, i) => {
      const x = 315 + i * 190;
      panel(x, 412, 180, 48, i === 1 ? '#222729' : '#394346', 0.2);
      label(title, x + 85, 436, 19, '#fff', 560, 150, true);
    });
    players.forEach((name, i) => {
      const personal = i === players.length - 1;
      const y = personal ? 859 : 473 + i * 88;
      const x = 104 - (y - 473) * 0.2;
      const grade = i < 2 ? '#dd319b' : i === 2 ? '#ffbc52' : '#87c93f';
      if (personal) {
        panel(x - 5, y - 33, 826, 123, '#192227cb', 0.2);
        label('Personal Best (#64 of 302)', x + 23, y - 17, 17, muted, 620);
      }
      const score = ctx.createLinearGradient(0, 0, 784, 0);
      score.addColorStop(0, '#162126ed');
      score.addColorStop(0.57, '#162126bf');
      score.addColorStop(1, grade + 'dc');
      panel(x, y, 793, 81, score, 0.2);
      panel(x, y, 80, 81, maps[wrap(i)]!.sky, 0.2);
      label(name[0]!, x + 32, y + 41, 37, muted, 720, 47, true);
      label(`${i + 1}yrs`, x + 95, y + 22, 16, muted, 620);
      label(name, x + 90, y + 54, 23, '#fff', 640, 210);
      label('MAX COMBO', x + 364, y + 14, 12, muted);
      label(`${418 - i * 26}×`, x + 361, y + 33, 15, ranked);
      label('ACCURACY', x + 357, y + 51, 12, muted);
      label(['100.00', '99.82', '98.60', '96.37', '94.55'][i]! + '%', x + 354, y + 69, 15, ranked);
      label(
        (1000000 - 41706 * i).toLocaleString('en-US'),
        x + 631,
        y + 31,
        33,
        '#fff',
        370,
        184,
        true,
      );
      panel(x + 738, y, 55, 81, grade, 0.2);
      label(['SS', 'S', 'S', 'A', 'A'][i]!, x + 758, y + 41, 28, '#fff', 700, 41, true);
    });
  }
  function filters() {
    panel(1029, 78, 900, 88, '#303639', 0.2);
    label('search...', 1033, 116, 27, '#9aa9af');
    label(examples.length + ' matches', 1033, 144, 15, '#ffce41', 720);
    ctx.beginPath();
    ctx.ellipse(1865, 120, 9 * aspect, 9, 0, 0, Math.PI * 2);
    ctx.moveTo(1865 + 7 * aspect, 127);
    ctx.lineTo(1865 + 16 * aspect, 136);
    ctx.strokeStyle = '#fff';
    ctx.lineWidth = 4;
    ctx.stroke();
    panel(1007, 175, 681, 48, '#383f42', 0.2);
    label('Star Rating', 1027, 201, 20, '#fff', 620, 117);
    const stars = ctx.createLinearGradient(0, 0, 520, 0);
    ['#478cff', '#54dcb6', '#d1d757', '#f15869', '#6b72bc', '#181630'].forEach((color, i) =>
      stars.addColorStop(i / 5, color),
    );
    panel(1162, 175, 515, 48, stars, 0.2, 7);
    label('0.0', 1171, 201, 20, ink);
    label('∞', 1633, 199, 25);
    panel(1686, 175, 214, 48, '#67caff', 0.2);
    label('Show converts', 1786, 201, 21, ink, 520, 180, true);
    panel(995, 231, 938, 52, '#202628', 0.2);
    ['Sort', 'Group', 'Collection'].forEach((title, i) => {
      const x = 995 + i * 299;
      const w = [88, 104, 142][i]!;
      panel(x, 232, w, 48, '#394144', 0.2);
      label(title, x + w / 2 - 5, 258, 20, '#fff', 650, w - 20, true);
      label(['Date Added', 'None', 'All beatmaps'][i]!, x + w + 12, 258, 20, '#fff', 480, 239 - w);
      label('⌄', x + 257, 252, 28);
    });
  }
  function carousel() {
    for (const { x, y, offset } of cards) {
      const i = wrap(index + offset);
      const sample = examples[i]!;
      const left = offset ? x : x + 29;
      if (!offset) {
        panel(x, y - 2, 920, 120, '#fff');
        label('›', x + 10, y + 58, 28, ink);
      }
      landscape(i, left, y, 1940 - left, 116);
      label(sample.title, left + 24, y + 29, 27, '#fff', 780, 490);
      label(sample.artist, left + 24, y + 59, 20);
      badge(left + 24, y + 77, 'RANKED', ranked, 73, 21);
      label(modes[mode]!, left + 115, y + 88, 25, '#fff', 500, 24);
      panel(left + 140, y + 78, 11, 19, maps[i]!.accent);
    }
    const { x, y, height } = difficulty;
    panel(x, y, 879, height, map.accent, 0, 18);
    panel(x + 21, y + 2, 862, height - 4, '#253239bb');
    label(modes[mode]!, x + 11, y + 38, 16, ink, 650, 16, true);
    label(song.diff + '  mapped by Studio', x + 35, y + 23, 20);
    badge(x + 35, y + 42, '★ ' + map.stars, map.accent, 73, 22);
    label('★'.repeat(Math.round(+map.stars)), x + 118, y + 53, 15, map.accent);
    panel(1901, 295 + (index * 565) / (examples.length - 1), 13, 112, '#ffffffc4');
  }
  function footer() {
    panel(0, 998, 1920, 82, '#222729', 0, 0);
    panel(40, 979, 392, 81, '#dd329c', 0.2);
    label('‹', 160, 1015, 53);
    label('Back', 215, 1020, 21, '#fff', 480);
    if (loading) return;
    ['Mods', 'Random', 'Options'].forEach((name, i) => {
      const x = 509 + 201 * i;
      const color = [ranked, '#6ad0ff', '#9070ff'][i]!;
      const background = ctx.createLinearGradient(0, 0, 0, 118);
      background.addColorStop(0, '#394246');
      background.addColorStop(1, ['#485945', '#405564', '#464962'][i]!);
      panel(x, 975, 189, 122, background, 0.2);
      label(['⇄', '⤨', '⚙'][i]!, x + 86, 1004, 30, color, 700, 54, true);
      label(name, x + 81, 1047, 21, '#fff', 480, 172, true);
      panel(x - 5, 1076, 159, 7, color);
    });
  }
  function loader() {
    panel(0, 0, 1920, 1080, '#110d1b91', 0, 0);
    label(song.title, 960, 465, 48, '#fff', 550, 760, true);
    label(song.artist, 960, 519, 35, muted, 550, 760, true);
    landscape(index, 716, 565, 488, 98);
    label(song.diff, 960, 707, 35, '#fff', 560, 760, true);
    badge(905, 748, '★ ' + map.stars, map.accent, 110, 37);
    label('Mapper    Studio', 960, 854, 22, muted, 560, 440, true);
    ['Visual settings', 'Audio settings', 'Input settings'].forEach((title, i) => {
      const y = [40, 315, 503][i]!;
      panel(1450, y, 430, i === 0 ? 250 : 162, '#261e30db');
      label(title, 1478, y + 36, 25, '#d5baff');
      const controls = [
        ['Background dim', 'Background blur'],
        ['Positional hitsounds'],
        ['Gameplay cursor size'],
      ][i]!;
      controls.forEach((name, j) => {
        label(name, 1478, y + 88 + 85 * j, 21);
        panel(1478, y + 116 + 85 * j, 370, 5, '#645776');
        panel(1478, y + 116 + 85 * j, j ? 40 : 272, 5, '#c497ff');
      });
    });
  }
  landscape(index, 0, 0, 1920, 1080);
  if (loading) loader();
  else {
    summary();
    leaderboard();
    carousel();
    filters();
    toolbar();
  }
  footer();
  ctx.restore();
}
