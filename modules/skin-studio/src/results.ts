import type { Beatmap, Replay, Skin } from '@osu-toolbox/module-replay-viewer/desktop';

export const grades = [
  { value: 'XH', label: 'Silver SS' },
  { value: 'X', label: 'SS' },
  { value: 'SH', label: 'Silver S' },
  { value: 'S', label: 'S' },
  { value: 'A', label: 'A' },
  { value: 'B', label: 'B' },
  { value: 'C', label: 'C' },
  { value: 'D', label: 'D' },
] as const;

export type Grade = (typeof grades)[number]['value'];

function art(
  ctx: CanvasRenderingContext2D,
  skin: Skin,
  name: string,
  x: number,
  y: number,
  w: number,
  h: number,
): boolean {
  const image = skin.images[name.toLowerCase()];
  if (!image?.naturalWidth || !image.naturalHeight) return false;
  const scale = Math.min(w / image.naturalWidth, h / image.naturalHeight);
  const width = image.naturalWidth * scale,
    height = image.naturalHeight * scale;
  ctx.drawImage(image, x + (w - width) / 2, y + (h - height) / 2, width, height);
  return true;
}

/** A fixed-ratio results scene with representative score data, using stable art when available. */
export function drawResults(
  ctx: CanvasRenderingContext2D,
  skin: Skin,
  map: Beatmap,
  replay: Replay,
  grade: Grade,
  stable: boolean,
  customLayout = false,
) {
  const { width, height } = ctx.canvas;
  if (!width || !height) return;
  const unit = Math.min(width, height * 1.65);
  const label = grades.find((option) => option.value === grade)?.label ?? grade;
  const mark = label.replace('Silver ', '');
  const box = (x: number, y: number, w: number, h: number, fill: string) => {
    ctx.fillStyle = fill;
    ctx.fillRect(x * width, y * height, w * width, h * height);
  };
  const text = (
    value: string,
    x: number,
    y: number,
    size: number,
    fill = '#ecf0fc',
    emphasis = 620,
  ) => {
    ctx.fillStyle = fill;
    ctx.font = emphasis + ' ' + unit * size + 'px "Inter Variable", Inter, sans-serif';
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'left';
    ctx.fillText(value, x * width, y * height, width * (0.96 - x));
  };
  const accent = skin.colors[0] ?? '#f38bb8';
  ctx.save();
  ctx.resetTransform();
  ctx.clearRect(0, 0, width, height);
  const glow = ctx.createLinearGradient(0, 0, width, height);
  glow.addColorStop(0, '#162744');
  glow.addColorStop(0.6, '#252243');
  glow.addColorStop(1, '#141526');
  box(0, 0, 1, 1, '#151b2d');
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, width, height);
  if (customLayout) {
    ctx.restore();
    return;
  }
  box(0, 0, 1, 0.19, 'rgba(13, 20, 37, .8)');
  text(map.artist + ' – ' + map.title + ' [' + map.version + ']', 0.045, 0.095, 0.028);
  text('Results · Preview score', 0.045, 0.146, 0.016, '#a1abcd', 480);
  if (stable)
    art(ctx, skin, 'ranking-title', width * 0.755, height * 0.036, width * 0.185, height * 0.13);
  box(0.045, 0.255, 0.615, 0.565, 'rgba(13, 20, 37, .74)');
  if (stable)
    art(ctx, skin, 'ranking-panel', width * 0.045, height * 0.255, width * 0.615, height * 0.565);
  text('Total score', 0.081, 0.333, 0.018, '#a1abcd', 480);
  const score = replay.auto ? 872400 : replay.score;
  text(score.toLocaleString(), 0.081, 0.417, 0.052);
  box(0.081, 0.486, 0.544, 0.003, 'rgba(198, 214, 251, .18)');
  text('Accuracy', 0.081, 0.554, 0.018, '#a1abcd', 480);
  text((replay.accuracy ?? 98.72).toFixed(2) + '%', 0.081, 0.618, 0.032);
  text('Max combo', 0.385, 0.554, 0.018, '#a1abcd', 480);
  text((replay.auto ? 512 : replay.combo).toLocaleString() + '×', 0.385, 0.618, 0.032);
  if (stable) {
    art(ctx, skin, 'ranking-accuracy', width * 0.087, height * 0.705, width * 0.2, height * 0.077);
    art(ctx, skin, 'ranking-maxcombo', width * 0.385, height * 0.705, width * 0.2, height * 0.077);
  }
  box(0.713, 0.255, 0.242, 0.565, 'rgba(13, 20, 37, .74)');
  if (
    !stable ||
    !art(
      ctx,
      skin,
      'ranking-' + grade,
      width * 0.736,
      height * 0.292,
      width * 0.195,
      height * 0.385,
    )
  ) {
    const x = mark.length === 1 ? 0.791 : 0.744;
    text(mark, x, 0.48, 0.115, grade.endsWith('H') ? '#dce7f3' : accent, 780);
  }
  text('Grade', 0.754, 0.728, 0.019, '#a1abcd', 500);
  text(label, 0.754, 0.775, 0.017);
  if (stable) {
    art(ctx, skin, 'ranking-retry', width * 0.72, height * 0.863, width * 0.108, height * 0.084);
    art(ctx, skin, 'ranking-replay', width * 0.837, height * 0.863, width * 0.108, height * 0.084);
  }
  text('Illustrative results · Sample grade can be changed', 0.045, 0.917, 0.015, '#a1abcd', 450);
  ctx.restore();
}
