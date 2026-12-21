import { builtins } from '@osu-toolbox/module-replay-viewer/studio';
import { drawLazerSong } from './lazer-song';
import { examples } from './song-data';

const width = 1280;
const height = 720;
const markerRadius = 18;
const skyText = '#e7f5ff';
const muted = '#b4c8dc';
const gold = '#ffdaa3';
const ink = '#0b1424';

type Rect = readonly [x: number, y: number, width: number, height: number];
type Point = readonly [x: number, y: number];
type Callout = { area: Rect; marker: Point; end: Point };
type Context = CanvasRenderingContext2D;

const callouts: readonly (readonly Callout[])[] = [
  [
    { area: [1058, 87, 148, 42], marker: [1023, 108], end: [1058, 108] },
    { area: [1212, 87, 44, 42], marker: [1234, 65], end: [1234, 87] },
    { area: [1058, 140, 198, 54], marker: [1023, 167], end: [1058, 167] },
    { area: [1058, 203, 198, 34], marker: [1023, 220], end: [1058, 220] },
    { area: [1058, 246, 198, 34], marker: [1023, 263], end: [1058, 263] },
  ],
  [
    { area: [582, 320, 142, 44], marker: [548, 342], end: [582, 342] },
    { area: [572, 260, 162, 237], marker: [652, 530], end: [652, 497] },
    { area: [582, 274, 142, 35], marker: [652, 228], end: [652, 274] },
  ],
  [{ area: [1035, 485, 207, 182], marker: [1000, 574], end: [1035, 574] }],
];

function includes([x, y, w, h]: Rect, px: number, py: number) {
  return px >= x && px <= x + w && py >= y && py <= y + h;
}

/** The fractions refer to the media content, independent of backing resolution. */
export function exampleStepAt(xFraction: number, yFraction: number, guide: number) {
  const regions = callouts[guide];
  if (!regions || xFraction < 0 || xFraction > 1 || yFraction < 0 || yFraction > 1) return;
  const x = xFraction * width;
  const y = yFraction * height;
  // Test markers first, then small targets before their enclosing contrast panel.
  const marker = regions.findIndex(
    ({ marker: [mx, my] }) => Math.hypot(x - mx, y - my) <= markerRadius + 5,
  );
  if (marker >= 0) return marker;
  let match: number | undefined;
  let area = Infinity;
  for (const [i, region] of regions.entries()) {
    const size = region.area[2] * region.area[3];
    if (size < area && includes(region.area, x, y)) {
      match = i;
      area = size;
    }
  }
  return match;
}

function box(ctx: Context, [x, y, w, h]: Rect, radius: number, color: string | CanvasGradient) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, radius);
  ctx.fillStyle = color;
  ctx.fill();
}

function line(ctx: Context, a: Point, b: Point, color: string, thickness = 1) {
  ctx.beginPath();
  ctx.moveTo(...a);
  ctx.lineTo(...b);
  ctx.lineWidth = thickness;
  ctx.strokeStyle = color;
  ctx.stroke();
}

function disc(ctx: Context, x: number, y: number, radius: number, color: string) {
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, 2 * Math.PI);
  ctx.fillStyle = color;
  ctx.fill();
}

function path(ctx: Context, points: readonly Point[], color: string) {
  ctx.beginPath();
  ctx.moveTo(...points[0]!);
  for (const point of points.slice(1)) ctx.lineTo(...point);
  ctx.closePath();
  ctx.fillStyle = color;
  ctx.fill();
}

function label(
  ctx: Context,
  value: string,
  x: number,
  y: number,
  size: number,
  color = skyText,
  weight = 600,
  align: CanvasTextAlign = 'left',
) {
  ctx.font = `${weight} ${size}px "Inter Variable", "Segoe UI", sans-serif`;
  ctx.fillStyle = color;
  ctx.textBaseline = 'middle';
  ctx.textAlign = align;
  ctx.fillText(value, x, y);
}

function terrain(ctx: Context) {
  const dusk = ctx.createLinearGradient(0, 0, 0, height);
  dusk.addColorStop(0, '#0e203b');
  dusk.addColorStop(0.56, '#354368');
  dusk.addColorStop(1, '#705a81');
  box(ctx, [0, 0, width, height], 0, dusk);
  const glow = ctx.createRadialGradient(267, 281, 0, 267, 281, 382);
  glow.addColorStop(0, '#eeb28599');
  glow.addColorStop(1, '#eeb28500');
  box(ctx, [0, 0, width, height], 0, glow);
  disc(ctx, 267, 281, 62, '#ffdcb4');
  // These positions are deterministic so choosing a different callout leaves the scene still.
  for (let i = 0; i < 67; i++) {
    const x = (192 + i * 967) % width;
    const y = 28 + ((i * 139) % 357);
    if (Math.hypot(x - 267, y - 281) < 68) continue;
    disc(ctx, x, y, i % 7 === 0 ? 2.1 : 1.1, i % 3 === 0 ? '#ffffff95' : '#fcddda62');
  }
  for (const [layer, color] of ['#39446c', '#2a3756', '#1b2b46', '#14243c'].entries()) {
    const ridge: Point[] = [[0, height]];
    for (let i = 0; i <= 20; i++) {
      const x = (width * i) / 20;
      const peaks = Math.sin(i * 0.7 + layer * 1.7) * 59 + Math.cos(i * 2.5 + layer) * 34;
      ridge.push([x, 410 + layer * 56 + peaks]);
    }
    ridge.push([width, height]);
    path(ctx, ridge, color);
  }
  const vignette = ctx.createRadialGradient(640, 349, 130, 640, 349, 760);
  vignette.addColorStop(0, '#08122400');
  vignette.addColorStop(1, '#071221bd');
  box(ctx, [0, 0, width, height], 0, vignette);
}

function gameplayHud(ctx: Context, score: string, accuracy: string, combo: string) {
  box(ctx, [23, 26, 360, 10], 5, '#101c32ba');
  box(ctx, [23, 26, 303, 10], 5, '#8fe1d4');
  label(ctx, score, 1253, 29, 28, skyText, 700, 'right');
  label(ctx, accuracy, 28, 52, 16, muted);
  label(ctx, combo, 25, 663, 44, skyText, 700);
  box(ctx, [27, 695, 1226, 3], 1.5, '#dfebff38');
  box(ctx, [27, 695, 472, 3], 1.5, '#e9f9ff');
  disc(ctx, 499, 696.5, 4, '#e9f9ff');
}

function drum(ctx: Context, x: number, y: number, rim: boolean) {
  disc(ctx, x, y, 27, rim ? '#09354c' : '#53253b');
  disc(ctx, x, y, 23, rim ? '#55bbe2' : '#ff756f');
  disc(ctx, x, y, 17, rim ? '#1883b2' : '#dd514f');
  if (rim) {
    line(ctx, [x - 9, y], [x + 9, y], '#ebfcff', 2.7);
    line(ctx, [x - 6, y - 5], [x + 6, y - 5], '#ebfcff', 2);
  } else {
    disc(ctx, x - 4, y - 4, 4, '#ffb1a2');
  }
}

function taiko(ctx: Context) {
  gameplayHud(ctx, '684,120', '99.42%', '286×');
  box(ctx, [0, 311, width, 118], 0, '#0a1426ed');
  line(ctx, [0, 311], [width, 311], '#cee2ff72', 2);
  line(ctx, [0, 429], [width, 429], '#cee2ff55', 2);
  for (const x of [164, 468, 772, 1076]) {
    line(ctx, [x, 312], [x, 428], '#def1ff39');
  }
  disc(ctx, 85, 370, 41, '#b4c8dc');
  disc(ctx, 85, 370, 37, '#162339');
  disc(ctx, 85, 370, 30, '#3e4d68');
  disc(ctx, 164, 370, 32, '#eef6ff67');
  disc(ctx, 164, 370, 28, '#152238');
  for (const [i, x] of [163, 241, 319, 396, 553, 631, 709, 863, 942, 1020, 1175].entries())
    drum(ctx, x, 370, [1, 4, 5, 8, 10].includes(i));
  label(ctx, 'GREAT', 163, 292, 18, gold, 800, 'center');

  box(ctx, [1047, 80, 219, 207], 11, '#081423e6');
  label(ctx, 'Aster Vale', 1066, 110, 24, skyText, 720);
  box(ctx, [1219, 97, 30, 23], 4, '#fff6e5');
  disc(ctx, 1234, 108.5, 6, '#cb3b61');
  ['D', 'F', 'J', 'K'].forEach((key, i) => {
    const x = 1065 + 47 * i;
    box(ctx, [x, 149, 40, 38], 7, i === 2 ? '#ed777b' : '#273a50');
    label(ctx, key, x + 20, 169, 18, i === 2 ? ink : skyText, 700, 'center');
  });
  line(ctx, [1066, 198], [1247, 198], '#364c62');
  label(ctx, 'Keys per second', 1067, 221, 16, muted);
  label(ctx, '8.2', 1244, 221, 18, skyText, 720, 'right');
  label(ctx, 'Tempo', 1067, 264, 16, muted);
  label(ctx, '172 BPM', 1244, 264, 18, gold, 720, 'right');
}

function readingList(ctx: Context) {
  const song = examples[0]!;
  box(ctx, [572, 260, 162, 237], 12, '#101725eb');
  label(ctx, 'MAP STATS', 586, 292, 16, gold, 800);
  const stats = [
    ['Difficulty', '4.35★'],
    ['Approach', '8.0'],
    ['Tempo', String(song.bpm)],
    ['Length', '2:38'],
  ];
  stats.forEach(([name, value], i) => {
    const y = 341 + 44 * i;
    if (i > 0) line(ctx, [586, y - 21], [720, y - 21], '#59708c54');
    label(ctx, name!, 587, y, 15, muted);
    label(ctx, value!, 720, y, 17, skyText, 720, 'right');
  });
}

function mascot(ctx: Context) {
  gameplayHud(ctx, '938,920', '98.80%', '121×');
  const notes = [
    [339, 429, '1', '#92d4f3'],
    [466, 312, '2', '#92d4f3'],
    [650, 276, '3', '#92d4f3'],
    [781, 406, '1', '#ffc99f'],
  ] as const;
  for (const [x, y, n, color] of notes) {
    disc(ctx, x, y, 37, color);
    disc(ctx, x, y, 32, '#243655');
    label(ctx, n, x, y + 1, 27, skyText, 750, 'center');
  }
  ctx.beginPath();
  ctx.arc(781, 406, 66, 0, 2 * Math.PI);
  ctx.strokeStyle = '#ffc99fc0';
  ctx.lineWidth = 3;
  ctx.stroke();

  // Original translucent-background sprite. Its silhouette stays inside the callout.
  const trail = ctx.createLinearGradient(1049, 644, 1186, 527);
  trail.addColorStop(0, '#80d7e811');
  trail.addColorStop(1, '#a6e5f5d0');
  ctx.beginPath();
  ctx.moveTo(1046, 650);
  ctx.bezierCurveTo(1124, 657, 1134, 621, 1203, 539);
  ctx.bezierCurveTo(1181, 566, 1135, 588, 1046, 650);
  ctx.fillStyle = trail;
  ctx.fill();
  const facets: [readonly Point[], string][] = [
    [
      [
        [1061, 588],
        [1221, 507],
        [1201, 628],
        [1159, 589],
      ],
      '#b8edfa',
    ],
    [
      [
        [1061, 588],
        [1221, 507],
        [1140, 596],
      ],
      '#effaff',
    ],
    [
      [
        [1140, 596],
        [1221, 507],
        [1159, 589],
        [1148, 633],
      ],
      '#6c9cc7',
    ],
    [
      [
        [1148, 633],
        [1159, 589],
        [1176, 606],
      ],
      '#b9e7ed',
    ],
  ];
  for (const [points, color] of facets) path(ctx, points, color);
  for (const [x, y, r] of [
    [1081, 532, 10],
    [1109, 515, 7],
    [1213, 648, 9],
  ] as const) {
    path(
      ctx,
      [
        [x, y - r],
        [x + r * 0.37, y - r * 0.37],
        [x + r, y],
        [x + r * 0.37, y + r * 0.37],
        [x, y + r],
        [x - r * 0.37, y + r * 0.37],
        [x - r, y],
        [x - r * 0.37, y - r * 0.37],
      ],
      gold,
    );
  }
}

function highlight(ctx: Context, callout: Callout, active: boolean, i: number) {
  const color = active ? gold : '#d9ebff';
  const [x, y, w, h] = callout.area;
  if (active) {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, 8);
    ctx.strokeStyle = ink;
    ctx.lineWidth = 6;
    ctx.stroke();
    ctx.strokeStyle = color;
    ctx.lineWidth = 2.5;
    ctx.stroke();
  }
  line(ctx, callout.marker, callout.end, ink, 4);
  line(ctx, callout.marker, callout.end, color, active ? 2.5 : 1.5);
  const [mx, my] = callout.marker;
  disc(ctx, mx, my, markerRadius + 2, ink);
  disc(ctx, mx, my, markerRadius, color);
  if (!active) disc(ctx, mx, my, markerRadius - 1.5, ink);
  label(ctx, String(i + 1), mx, my + 0.5, 19, active ? ink : color, 800, 'center');
}

/** Paint a single annotated frame at the backing resolution provided by the caller. */
export function drawExample(canvas: HTMLCanvasElement, guide: number, step: number): void {
  const ctx = canvas.getContext('2d');
  const annotations = callouts[guide];
  if (!ctx || !annotations || !canvas.width || !canvas.height) return;
  ctx.save();
  if (guide === 1) {
    // Render the same fictional lazer stage as the Studio workspace behind user layers.
    ctx.setTransform(canvas.width, 0, 0, canvas.height, 0, 0);
    drawLazerSong(ctx, builtins[0]!, 0, 0, 0, false);
  }
  ctx.setTransform(canvas.width / width, 0, 0, canvas.height / height, 0, 0);
  if (guide === 1) readingList(ctx);
  else {
    terrain(ctx);
    if (guide === 0) taiko(ctx);
    else mascot(ctx);
  }
  annotations.forEach((item, i) => highlight(ctx, item, i === step, i));
  ctx.restore();
}
