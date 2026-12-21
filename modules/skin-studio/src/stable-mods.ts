import type { Skin } from '@osu-toolbox/module-replay-viewer/desktop';
import type { StableMod } from './song';

export type ModAction = 'close' | 'reset' | string | undefined;
type Slot = readonly [shortcut: string, first: string, ...variants: string[]];

const reduction: Slot[] = [
  ['q', 'easy'],
  ['w', 'nofail'],
  ['e', 'halftime'],
];
const increase: Slot[] = [
  ['a', 'hardrock'],
  ['s', 'suddendeath', 'perfect'],
  ['d', 'doubletime', 'nightcore'],
  ['f', 'hidden'],
  ['g', 'flashlight'],
];
const maniaIncrease = increase.slice();
maniaIncrease[3] = ['f', 'fadein', 'hidden'];
const auto: Slot = ['v', 'autoplay', 'cinema'];
const score: Slot = ['b', 'scorev2'];
const relax: Slot = ['z', 'relax'];
const standard: Slot[] = [relax, ['x', 'relax2'], ['c', 'spunout'], auto, score];
const taikoCatch = [relax, auto, score];
const mania: Slot[] = [
  ['z', 'key4', 'key5', 'key6', 'key7', 'key8', 'key9', 'key1', 'key2', 'key3'],
  ['', 'keycoop'],
  ['', 'mirror'],
  ['x', 'random'],
  auto,
  score,
];
const rows = [
  [reduction, increase, standard],
  [reduction, increase, taikoCatch],
  [reduction, increase, taikoCatch],
  [reduction, maniaIncrease, mania],
];
const labels = ['Difficulty Reduction', 'Difficulty Increase', 'Special'];
const colors = ['#50c64b', '#ff5522', '#ffffff'];

// SongScene toggles the returned key. Repeating the last variant turns the slot off.
function next(slot: Slot, active: ReadonlySet<string>) {
  const index = slot.findIndex((key, i) => i > 0 && active.has(key));
  return index < 0 ? slot[1] : (slot[index + 1] ?? slot[index]);
}

export function modShortcut(key: string, mode: number, active: ReadonlySet<string>): ModAction {
  if (key === '1') return 'reset';
  if (key === '2' || key === 'Escape') return 'close';
  if (mode === 3 && /^[3-9]$/.test(key)) return 'key' + key;
  const shortcut = key.toLowerCase();
  if (!shortcut) return;
  for (const row of rows[mode] ?? []) {
    const slot = row.find(([letter]) => letter === shortcut);
    if (slot) return next(slot, active);
  }
}

// Stable uses a 768-high coordinate system. Fit all six columns on narrow previews.
const unitWidth = (aspect: number) => Math.min(1 / aspect, 0.75);
const columnGap = 0.1375;
const rowGap = 0.125;
const columnX = (column: number) => 0.5 + columnGap * column;
const rowY = (row: number) => 0.2875 + rowGap * row;
const buttons = [
  { action: 'reset', y: 509 / 768, label: '1. Reset All Mods', tint: '#e63400' },
  { action: 'close', y: 589 / 768, label: '2. Close', tint: '#696969' },
];
const buttonWidth = 736 / 768;
const buttonHeight = 64 / 768;

function hoveredSlot(x: number, y: number, aspect: number, mode: number) {
  const u = unitWidth(aspect);
  const col = Math.round((x / u - columnX(0)) / columnGap);
  const row = Math.round((y - rowY(0)) / rowGap);
  if (Math.abs(x / u - columnX(col)) <= 0.05 && Math.abs(y - rowY(row)) <= 0.05)
    return rows[mode]?.[row]?.[col];
}

export function hitMod(
  x: number,
  y: number,
  aspect: number,
  mode: number,
  active: ReadonlySet<string>,
): ModAction {
  if (Math.abs(x - 0.5) <= (buttonWidth * unitWidth(aspect)) / 2) {
    const button = buttons.find((b) => y >= b.y && y < b.y + buttonHeight);
    if (button) return button.action;
  }
  const slot = hoveredSlot(x, y, aspect, mode);
  return slot && next(slot, active);
}

function multiplier(mode: number, active: ReadonlySet<string>) {
  // The sample has no source key count. Treat it as a native mania map.
  let value = 1;
  const mania = mode === 3;
  for (const key of active) {
    switch (key) {
      case 'relax':
      case 'relax2':
      case 'random':
        return 0;
      case 'easy':
      case 'nofail':
        value *= 0.5;
        break;
      case 'halftime':
        value *= mania ? 0.5 : 0.3;
        break;
      case 'hardrock':
        value *= mania ? 1 : mode === 2 ? 1.12 : 1.06;
        break;
      case 'doubletime':
      case 'nightcore':
        value *= mania ? 1 : mode === 2 ? 1.06 : 1.12;
        break;
      case 'hidden':
        value *= mania ? 1 : 1.06;
        break;
      case 'flashlight':
        value *= mania ? 1 : 1.12;
        break;
      case 'spunout':
        value *= 0.9;
        break;
    }
  }
  return value;
}

const descriptions: Record<string, string> = {
  easy: 'Looser timing and gentler health drain',
  nofail: 'Keep playing with an empty health bar',
  halftime: 'Play at 75% speed',
  hardrock: 'Tighter timing and tougher health drain',
  suddendeath: 'Fail when you break your combo',
  perfect: 'Restart if your accuracy falls below 100%',
  doubletime: 'Play at 150% speed',
  nightcore: 'Play at 150% speed with higher pitch',
  hidden: 'Notes disappear before you hit them',
  fadein: 'Notes appear near the hit line',
  flashlight: 'Limit the visible play area',
  relax: 'Let the game tap for you',
  relax2: 'Let the game aim for you',
  spunout: 'Complete spinners automatically',
  autoplay: 'Watch an automatic playthrough',
  cinema: 'Watch the background without hit objects',
  scorev2: 'Use the experimental scoring system',
  keycoop: 'Share the keyboard with a second player',
  mirror: 'Reverse the order of the columns',
  random: 'Shuffle the columns',
};

function describe(key: string, mode: number) {
  if (mode === 1) {
    if (key === 'relax') return 'Hit notes with either drum colour';
    if (key === 'easy') return 'Slower notes and looser timing';
  }
  if (mode === 2) {
    if (key === 'relax') return 'Move the catcher with your mouse';
    if (key === 'easy') return 'Catch larger fruit with a wider catcher';
    if (key === 'hardrock') return 'Catch smaller fruit at higher speed';
    if (key === 'hidden') return 'Fruit fades out as it falls';
  }
  return descriptions[key] ?? 'Set the column count on converted maps';
}

function buttonArt(
  ctx: CanvasRenderingContext2D,
  skin: Skin,
  x: number,
  y: number,
  width: number,
  height: number,
  tint: string,
  hovered: boolean,
) {
  const left = skin.images['button-left'];
  const middle = skin.images['button-middle'];
  const right = skin.images['button-right'];
  const cap = (image?: HTMLImageElement) =>
    image?.naturalHeight
      ? Math.min(width / 2, (image.naturalWidth * height) / image.naturalHeight)
      : 0;
  const start = cap(left);
  const end = cap(right);
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(x, y, width, height, left || right || middle ? 0 : height * 0.12);
  ctx.clip();
  if (left && start) ctx.drawImage(left, x, y, start, height);
  if (right && end) ctx.drawImage(right, x + width - end, y, end, height);
  if (middle?.naturalWidth) ctx.drawImage(middle, x + start, y, width - start - end, height);
  else {
    ctx.fillStyle = '#fff';
    ctx.fillRect(x + start, y, width - start - end, height);
  }
  ctx.globalCompositeOperation = 'multiply';
  ctx.fillStyle = tint;
  ctx.fill();
  if (hovered) {
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = '#ffffff33';
    ctx.fill();
  }
  ctx.restore();
}

export function drawStableMods(
  ctx: CanvasRenderingContext2D,
  skin: Skin,
  mode: number,
  active: ReadonlySet<string>,
  options: readonly StableMod[],
  hover?: [number, number],
) {
  const { width: w, height: h } = ctx.canvas;
  const aspect = w / h;
  const u = unitWidth(aspect) * w;
  const over = hover && hoveredSlot(hover[0], hover[1], aspect, mode);
  const overAction = hover && hitMod(hover[0], hover[1], aspect, mode, active);
  ctx.save();
  ctx.fillStyle = 'rgba(0,0,0,0.94)';
  ctx.fillRect(0, 0, w, h);
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  const font = (size: number, weight = 400) =>
    `${weight} ${(size * u) / 768}px "Segoe UI", sans-serif`;
  ctx.font = font(32, 300);
  ctx.fillStyle = '#fff';
  ctx.fillText(
    'Mods change how a beatmap plays and can affect your score.',
    0.01 * u,
    0.028 * h,
    w - 0.02 * u,
  );
  ctx.fillText(
    'Try a different challenge or use a mod just for fun.',
    0.01 * u,
    0.078 * h,
    w - 0.02 * u,
  );
  ctx.textAlign = 'center';
  const value = multiplier(mode, active);
  ctx.font = font(40, 300);
  ctx.fillStyle = value > 1 ? '#baff30' : value < 1 ? '#ff6540' : '#fff';
  ctx.fillText('Score Multiplier: ' + value.toFixed(2) + 'x', w / 2, 0.169 * h);

  let tooltip = '';
  rows[mode]?.forEach((slots, row) => {
    const y = rowY(row) * h;
    ctx.textAlign = 'left';
    ctx.fillStyle = colors[row]!;
    ctx.font = font(32, 350);
    ctx.fillText(labels[row]!, 0.05 * u, y, 0.395 * u);
    ctx.textAlign = 'center';
    slots.forEach((slot, col) => {
      const selected = slot.find((id, i) => i > 0 && active.has(id));
      const key = selected ?? slot[1];
      const mod = options.find((option) => option.key === key);
      if (!mod) return;
      const name = 'selection-mod-' + key;
      const image = skin.images[name];
      const hovered = slot === over;
      const size = (u / 768) * (selected ? 1.2 : hovered ? 1.1 : 1);
      ctx.save();
      ctx.translate(columnX(col) * u, y);
      if (selected) ctx.rotate(Math.PI / 18);
      if (image?.naturalWidth && image.naturalHeight) {
        const scale = size / (skin.density?.[name] || 1);
        const width = image.naturalWidth * scale;
        const height = image.naturalHeight * scale;
        ctx.drawImage(image, -width / 2, -height / 2, width, height);
      } else {
        const scoreVersion = mod.key === 'scorev2';
        const tint = scoreVersion ? '#363636' : ['#368346', '#a43b50', '#3269a0'][row]!;
        ctx.fillStyle = tint;
        ctx.beginPath();
        ctx.roundRect(-32 * size, -32 * size, 64 * size, 64 * size, (scoreVersion ? 3 : 10) * size);
        ctx.fill();
        ctx.strokeStyle = selected ? '#fff' : '#ffffff55';
        ctx.lineWidth = (selected ? 3 : 1) * size;
        ctx.stroke();
        ctx.fillStyle = '#fff';
        ctx.font = scoreVersion ? font(13, 500) : font(27, 650);
        ctx.fillText(scoreVersion ? 'Score V2' : mod.short, 0, 0, 58 * size);
      }
      ctx.restore();
      if (hovered) {
        const shortcut = slot[0] && ' (' + slot[0].toUpperCase() + ')';
        tooltip = mod.title + shortcut + '  ·  ' + describe(key, mode);
      }
    });
  });
  for (const button of buttons) {
    const width = buttonWidth * u;
    const height = buttonHeight * h;
    const x = (w - width) / 2;
    const y = button.y * h;
    buttonArt(ctx, skin, x, y, width, height, button.tint, overAction === button.action);
    ctx.font = font(40);
    ctx.fillStyle = '#fff';
    ctx.fillText(button.label, w / 2, y + height / 2);
  }
  if (hover && tooltip) {
    ctx.font = font(21);
    ctx.textAlign = 'left';
    const padding = 0.014 * u;
    const width = Math.min(w - padding * 2, ctx.measureText(tooltip).width + padding * 2);
    const x = Math.min(hover[0] * w + padding, w - width - padding);
    const y = hover[1] * h + 0.04 * u;
    ctx.fillStyle = '#101010f5';
    ctx.strokeStyle = '#ffffffa0';
    ctx.lineWidth = u / 768;
    ctx.beginPath();
    ctx.roundRect(x, y, width, 0.065 * u, 0.008 * u);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#fff';
    ctx.fillText(tooltip, x + padding, y + 0.0325 * u, width - padding * 2);
  }
  ctx.restore();
}
