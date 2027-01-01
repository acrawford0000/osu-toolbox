import type { Board, Pair, Side } from './match';
import { available, type Feed } from './capture';
import { scenery, gradientLayer } from './scenery';
import { groups, bounded, typefaces, type Box, type Studio } from './studio';

export type Slot = {
  id: string;
  name: string;
  feed?: Feed;
  stream?: import('./spectate').Stream;
  play?: import('./spectate').Stream;
  incoming?: string;
  status?: string;
};
export type Scene = { board: Board; observer?: Slot; players: Pair<Slot[]>; studio: Studio };

// Maximise the area of a 16:9 feed in each half of the broadcast.
// A partial last row stays centred. Keep each team on its own side, even for uneven lineups.
export function arrangement(count: number, width: number, height: number) {
  let columns = 1,
    best = 0;
  for (let i = 1; i <= count; ++i) {
    const size = Math.min(width / i, ((height / Math.ceil(count / i)) * 16) / 9);
    if (size > best) {
      columns = i;
      best = size;
    }
  }
  return { columns, rows: Math.ceil(count / columns) };
}

// Keep overrides relative to the team's portion of the grid, even after a swap.
export function playerKey(id: Side, index: number) {
  return 'slot-' + id + '-' + index;
}
export function localBox(area: Box, side: number, b: Box) {
  const half = area.width / 2;
  return bounded({
    x: (b.x - area.x) / half - side,
    y: (b.y - area.y) / area.height,
    width: b.width / half,
    height: b.height / area.height,
    hidden: b.hidden,
    locked: b.locked,
  });
}

// The editor and the compositor use the same full-frame, normalized coordinates.
export function tileBoxes({ board, studio, players, observer }: Scene): Record<string, Box> {
  const area = studio.boxes.players;
  const boxes: Record<string, Box> = {};
  if (!area || (observer && studio.scene === 'Gameplay')) return boxes;
  board.teams.forEach(({ id }, side) => {
    const team = players[id];
    const half = area.width / 2;
    const { columns, rows } = arrangement(team.length, half * 16, area.height * 9);
    const width = half / columns;
    const height = area.height / rows;
    team.forEach((_, i) => {
      const row = Math.floor(i / columns);
      const padding = (columns - Math.min(columns, team.length - row * columns)) / 2;
      const key = playerKey(id, i);
      const override = studio.boxes[key];
      boxes[key] = override
        ? {
            x: area.x + half * (side + override.x),
            y: area.y + area.height * override.y,
            width: half * override.width,
            height: area.height * override.height,
            hidden: override.hidden,
            locked: override.locked,
          }
        : {
            x: area.x + side * half + (padding + (i % columns)) * width,
            y: area.y + row * height,
            width,
            height,
          };
    });
  });
  return boxes;
}

export function palette() {
  const colors = getComputedStyle(document.documentElement);
  const token = (name: string) => colors.getPropertyValue('--' + name).trim();
  return {
    base: token('media-shade'),
    ink: token('media-ink'),
    field: token('replay-stage'),
    teams: [token('chart-5'), token('chart-1')] as const,
  };
}

const numbers = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const width = 1280;
const height = 720;

export function draw(
  ctx: CanvasRenderingContext2D,
  scene: Scene,
  colors: ReturnType<typeof palette>,
) {
  const { board, players, observer, studio } = scene;
  const { boxes, totals } = studio;
  const { base, ink, field } = colors;
  const font = (weight: number, size: number) =>
    Math.min(900, weight + (studio.bold ? 200 : 0)) + ' ' + size + 'px ' + typefaces[studio.face];
  const teamColor = (id: Side) => studio.colors[id] || colors.teams[id];
  const [left, right] = board.teams as Pair<Board['teams'][number]>;

  function rect(
    color: string | CanvasGradient,
    x: number,
    y: number,
    w: number,
    h: number,
    opacity = 1,
  ) {
    ctx.fillStyle = color;
    ctx.globalAlpha = opacity;
    ctx.fillRect(x, y, w, h);
    ctx.globalAlpha = 1;
  }

  function text(
    label: string,
    x: number,
    y: number,
    size: number,
    limit: number,
    align: CanvasTextAlign = 'center',
    weight = 600,
    color = ink,
  ) {
    if (!label || size < 1 || limit < 1) return 0;
    ctx.fillStyle = color;
    ctx.font = font(weight, size);
    ctx.textAlign = align;
    let measured = ctx.measureText(label).width;
    if (measured > limit) {
      let start = 0;
      let end = label.length;
      while (start < end) {
        const n = Math.ceil((start + end) / 2);
        if (ctx.measureText(label.slice(0, n) + '…').width <= limit) start = n;
        else end = n - 1;
      }
      label = label.slice(0, start) + '…';
      measured = ctx.measureText(label).width;
    }
    ctx.fillText(label, x, y, limit);
    return measured;
  }

  // Isolate custom layers so a resized element cannot spill into another region.
  function layer(box: Box | undefined, paint: (w: number, h: number) => void) {
    if (!box || box.hidden || box.width <= 0 || box.height <= 0) return;
    const x = Math.round(box.x * width);
    const y = Math.round(box.y * height);
    const w = Math.round((box.x + box.width) * width) - x;
    const h = Math.round((box.y + box.height) * height) - y;
    ctx.save();
    ctx.translate(x, y);
    ctx.beginPath();
    ctx.rect(0, 0, w, h);
    ctx.clip();
    paint(w, h);
    ctx.restore();
  }

  function image(art: ImageBitmap, x: number, y: number, w: number, h: number, cover = false) {
    if (!art.width || !art.height) return;
    const scale = (cover ? Math.max : Math.min)(w / art.width, h / art.height);
    const dw = art.width * scale;
    const dh = art.height * scale;
    ctx.drawImage(art, x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
  }

  function header(w: number, h: number) {
    const size = Math.min(h / 72, w / 1100, 1.35);
    const middle = h / 2;
    rect(base, 0, 0, w, h, 0.65);
    if (studio.scene === 'Teams') {
      const logo = studio.logo;
      if (logo) image(logo, 24 * size, middle - 27 * size, 54 * size, 54 * size);
      const title = studio.title || 'Team lineups';
      text(title, (logo ? 94 : 24) * size, middle, 29 * size, 0.62 * w, 'left', 700);
      text(studio.round, w - 24 * size, middle, 24 * size, 0.27 * w, 'right', 550);
      return;
    }
    board.teams.forEach(({ id, name, points }, side) => {
      const color = teamColor(id);
      const direction = side ? -1 : 1;
      const edge = side ? w : 0;
      const glow = ctx.createLinearGradient(edge, 0, edge + direction * w * 0.38, 0);
      glow.addColorStop(0, color);
      glow.addColorStop(1, base);
      rect(glow, edge, 0, direction * w * 0.38, h, 0.18);
      const flag = studio.flags[id];
      const start = edge + direction * 24 * size;
      if (flag)
        image(flag, start - (side ? 50 * size : 0), middle - 22 * size, 50 * size, 44 * size);
      const inset = flag ? 66 * size : 0;
      const pitch = 26 * size;
      const nameWidth = text(
        name,
        start + direction * inset,
        middle,
        32 * size,
        w * 0.34 - inset - board.target * pitch,
        side ? 'right' : 'left',
        750,
        ink,
      );
      for (let i = 0; i < board.target; ++i) {
        const x = start + direction * (inset + nameWidth + (i + 1) * pitch);
        ctx.beginPath();
        ctx.arc(x, middle, 8 * size, 0, 2 * Math.PI);
        ctx.strokeStyle = color;
        ctx.lineWidth = 2 * size;
        ctx.stroke();
        if (i < points) {
          ctx.fillStyle = color;
          ctx.fill();
        }
      }
    });
    const logo = studio.logo;
    const summary =
      studio.scene === 'Post-game'
        ? board.phase === 'Live'
          ? 'Post-game'
          : board.phase
        : board.next;
    const title = studio.title || summary;
    const detail = [studio.round, studio.title && summary].filter(Boolean).join('   ·   ');
    const max = 0.24 * w;
    ctx.font = font(700, 24 * size);
    const titleWidth = ctx.measureText(title).width;
    ctx.font = font(500, 18 * size);
    const brandWidth = Math.min(max, Math.max(titleWidth, ctx.measureText(detail).width));
    const offset = logo ? size * 31 : 0;
    if (logo)
      image(logo, w / 2 - brandWidth / 2 - offset, middle - 26 * size, 52 * size, 52 * size);
    text(title, w / 2 + offset, middle - (detail ? 12 * size : 0), 24 * size, max, 'center', 700);
    text(detail, w / 2 + offset, middle + 15 * size, 18 * size, max, 'center', 500);
  }

  function result(w: number, h: number) {
    const last = board.lastResult;
    const scale = Math.min(w / 1000, h / 500);
    const cx = w / 2;
    const cy = h / 2;
    // Keep the result legible even over bright, undimmed branding.
    rect(base, 0, 0, w, h, 0.62);
    if (!last) {
      text('Waiting for a recorded result', cx, cy, 38 * scale, w * 0.95);
      return;
    }
    const winner = board.teams.find((team) => team.id === last.winner);
    const phase =
      board.phase === 'Live' || board.phase === 'Intermission' ? 'Map result' : 'Final result';
    const heading = last.title || 'Map ' + last.map;
    text(
      phase.toUpperCase() + (last.title ? '   /   MAP ' + last.map : ''),
      cx,
      cy - 205 * scale,
      19 * scale,
      w * 0.9,
    );
    text(heading, cx, cy - 151 * scale, 45 * scale, w * 0.94, 'center', 750);
    board.teams.forEach(({ id, name, total }, side) => {
      const accent = teamColor(id);
      const x = cx + (side ? 250 : -250) * scale;
      const left = x - 237 * scale;
      rect(field, left, cy - 83 * scale, 474 * scale, 183 * scale, 0.88);
      rect(accent, left, cy - 83 * scale, 474 * scale, 6 * scale);
      text(name, x, cy - 35 * scale, 28 * scale, 430 * scale);
      ctx.save();
      ctx.fillStyle = ink;
      ctx.font = font(750, 65 * scale);
      ctx.textAlign = 'center';
      // Scores must never be ellipsized, including twelve-digit totals.
      ctx.fillText(total, x, cy + 36 * scale, 426 * scale);
      ctx.restore();
    });
    text(
      winner ? winner.name + ' won the map' : 'Tie · replay this map',
      cx,
      cy + 155 * scale,
      32 * scale,
      w * 0.96,
      'center',
      700,
    );
    text(
      'Series   ' + left.points + '  –  ' + right.points + '     ·     Best of ' + board.best,
      cx,
      cy + 208 * scale,
      24 * scale,
      w * 0.96,
    );
  }

  function tile(
    slot: Slot,
    w: number,
    h: number,
    name: string,
    id?: Side,
    entry?: NonNullable<Studio['data']>['players'][Side][number],
  ) {
    const color = id === undefined ? ink : teamColor(id);
    const size = Math.min(1, w / 440, h / 215);
    const backdrop = !!studio.background?.width || studio.motion !== 'Still';
    rect(field, 0, 0, w, h, studio.scene !== 'Gameplay' && backdrop ? 0.46 : 0.96);
    const video = slot.feed?.video;
    if (studio.scene !== 'Gameplay') {
      const halo = ctx.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, w * 0.6);
      halo.addColorStop(0, color);
      halo.addColorStop(1, 'transparent');
      rect(halo, 0, 0, w, h, 0.25);
      if (!backdrop) {
        ctx.save();
        ctx.globalAlpha = 0.13;
        ctx.strokeStyle = color;
        ctx.lineWidth = 2 * size;
        for (const edge of [0, w]) {
          for (let i = 1; i <= 5; i++) {
            ctx.beginPath();
            ctx.arc(edge, h * 0.5, (80 + i * 24) * size, 0, Math.PI * 2);
            ctx.stroke();
          }
        }
        ctx.restore();
      }
      if (studio.logo)
        image(studio.logo, w / 2 - 54 * size, h * 0.45 - 85 * size, 108 * size, 48 * size);

      rect(ink, 0, 0, 2 * size, h, 0.14);
      text(studio.showNames ? name : 'Player', w / 2, h * 0.46, 38 * size, w * 0.88, 'center', 700);
      text('Waiting', w / 2, h * 0.46 + 40 * size, 22 * size, w * 0.88, 'center', 400);
    } else {
      const surface = slot.play?.surface;
      if (surface) {
        const scale = Math.min(w / surface.width, h / surface.height);
        const width = surface.width * scale,
          height = surface.height * scale;
        ctx.drawImage(surface, (w - width) / 2, (h - height) / 2, width, height);
      } else if (video && available(slot.feed) && video.videoWidth && video.videoHeight) {
        const scale = Math.min(w / video.videoWidth, h / video.videoHeight);
        const vw = video.videoWidth * scale,
          vh = video.videoHeight * scale;
        ctx.drawImage(video, (w - vw) / 2, (h - vh) / 2, vw, vh);
      } else {
        text(
          slot.stream || !slot.feed ? 'Waiting for player' : 'Waiting for video',
          w / 2,
          h / 2,
          24 * size,
          w * 0.85,
          'center',
          500,
        );
      }
      if (id === undefined) return;
      const stats = slot.stream ? slot.play : entry;
      const pp = studio.showPP && stats?.pp !== undefined ? stats.pp.toFixed(1) + ' pp' : '';
      const score = stats?.score === undefined ? '' : numbers.format(stats.score);
      if (score || pp || studio.showNames) {
        const shade = ctx.createLinearGradient(0, h - 64 * size, 0, h);
        shade.addColorStop(0, 'transparent');
        shade.addColorStop(1, base);
        rect(shade, 0, h - 64 * size, w, 64 * size);
        if (studio.showNames)
          text(name, 18 * size, h - 28 * size, 24 * size, w * (pp ? 0.65 : 0.9), 'left', 700);
        text(pp, w - 18 * size, h - 28 * size, 21 * size, w * 0.28, 'right');
      }
      if (score) {
        const shade = ctx.createLinearGradient(0, 0, 0, 60 * size);
        shade.addColorStop(0, base);
        shade.addColorStop(1, 'transparent');
        rect(shade, 0, 0, w, 60 * size);
        text(score, w - 17 * size, 23 * size, 23 * size, w * 0.7, 'right', 700);
      }
    }
    rect(color, 0, h - 4 * size, w, 4 * size);
  }

  function lead(w: number, h: number) {
    const size = Math.min(1.25, w / 1160, h / 90);
    const middle = h * 0.57;
    rect(base, 0, 0, w, h, 0.78);
    rect(field, 0, 0, w, 12 * size);
    rect(ink, 0, 0, w, 12 * size, 0.14);
    if (!totals) {
      text('—', w / 4, middle, 36 * size, w * 0.3);
      text('—', w * 0.75, middle, 36 * size, w * 0.3);
      return;
    }
    const a = totals[left.id],
      b = totals[right.id];
    const winner = a > b ? left : right;
    const color = teamColor(winner.id);
    const delta = Math.abs(a - b);
    // A shutout fills the winning half. Equal scores leave only the centre mark.
    if (delta) rect(color, w / 2, 0, (w / 2) * ((b - a) / Math.max(a, b)), 12 * size);
    rect(ink, w / 2 - size, 0, 2 * size, 16 * size);
    text(numbers.format(a), w * 0.25, middle, 38 * size, w * 0.33, 'center', 750);
    text(numbers.format(b), w * 0.75, middle, 38 * size, w * 0.33, 'center', 750);
    const diff = delta ? '+' + numbers.format(delta) : 'Tie';
    text(diff, w / 2, middle + (delta ? 11 * size : 0), 23 * size, w * 0.15, 'center', 700);
    if (delta) text(winner.name, w / 2, middle - 15 * size, 18 * size, w * 0.15, 'center', 500);
  }

  function song(w: number, h: number) {
    const size = Math.min(w / 550, h / 72, 1.3);
    const pad = 24 * size;
    const stacked = h > 100 && w < 950;
    const art = studio.cover;
    rect(field, 0, 0, w, h, 0.55);
    if (art) {
      const artWidth = Math.min(w * 0.32, h * 2);
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, artWidth, h);
      ctx.clip();
      image(art, 0, 0, artWidth, h, true);
      ctx.restore();
      const fade = ctx.createLinearGradient(0, 0, artWidth, 0);
      fade.addColorStop(0, base);
      fade.addColorStop(1, field);
      rect(fade, 0, 0, artWidth, h, 0.48);
    }
    const start = pad + (art ? Math.min(w * 0.32, h * 2) : 0);
    const room = w - start - pad;
    const title = studio.song || 'Waiting for beatmap';
    const stats = studio.stats;
    if (stacked) {
      text(title, start, h * 0.5 - (stats ? 18 * size : 0), 24 * size, room, 'left', 700);
      text(stats, start, h * 0.5 + 18 * size, 18 * size, room, 'left', 500);
    } else {
      const used = text(stats, w - pad, h / 2, 21 * size, room * 0.46, 'right', 500);
      text(title, start, h / 2, 26 * size, room - used - pad, 'left', 650);
    }
  }

  function chat(w: number, h: number) {
    const size = Math.min(w / 560, h / 160, 1.2);
    const pad = 22 * size;
    rect(base, 0, 0, w, h, 0.84);
    text('Lobby chat', pad, 26 * size, 21 * size, w - 2 * pad, 'left', 700);
    const count = Math.floor((h - 56 * size) / (29 * size));
    const lines = studio.chat.length ? studio.chat : ['Waiting for messages'];
    lines.slice(-count).forEach((line, i) => {
      text(line, pad, (62 + i * 29) * size, 20 * size, w - 2 * pad, 'left', 450);
    });
  }

  function rosters(w: number, h: number) {
    const half = w / 2;
    const size = Math.min(w / 1280, h / 648);
    // The team identity travels with the roster, flag and seed after a swap.
    rect(base, 0, 0, w, h, studio.background?.width ? 0.56 : 0.32);
    board.teams.forEach(({ id, name }, side) => {
      const color = teamColor(id);
      const centre = half * (side + 0.5);
      const badge = studio.flags[id];
      const seed = studio.seeds[id].trim();
      const lineup = players[id];
      const panelWidth = half * 0.77;
      const edge = centre - panelWidth / 2;
      const banner = h * (studio.flags.some((flag) => flag?.width) ? 0.41 : 0.32);
      const wash = ctx.createLinearGradient(0, 0, 0, h);
      wash.addColorStop(0, 'transparent');
      wash.addColorStop(0.4, color);
      wash.addColorStop(1, 'transparent');
      rect(wash, side * half, 0, half, h, 0.19);
      if (badge) image(badge, centre - 94 * size, banner - 222 * size, 188 * size, 102 * size);
      text(name, centre, banner - (seed ? 76 : 59) * size, 55 * size, panelWidth, 'center', 750);
      if (seed)
        text('Seed ' + seed, centre, banner - 28 * size, 24 * size, panelWidth, 'center', 500);
      rect(color, edge, banner, panelWidth, 5 * size);
      const step = Math.min(72 * size, (h - banner - 44 * size) / Math.max(1, lineup.length));
      lineup.forEach((slot, index) => {
        const top = banner + 10 * size + index * step;
        const mid = top + step / 2;
        const font = Math.min(31 * size, step * 0.57);
        const label = (studio.showNames && slot.name.trim()) || 'Player ' + (index + 1);
        rect(base, edge, top, panelWidth, step - 3 * size, 0.66);
        rect(color, edge, top, step, step - 3 * size, 0.15);
        text(
          String(index + 1).padStart(2, '0'),
          edge + step / 2,
          mid,
          font * 0.73,
          step * 0.9,
          'center',
          700,
        );
        text(label, edge + step + 20 * size, mid, font, panelWidth - step - 40 * size, 'left', 600);
      });
    });
    rect(ink, half - size, h * 0.18, 2 * size, h * 0.64, 0.22);
    rect(field, half - 45 * size, h / 2 - 33 * size, 90 * size, 66 * size, 0.93);
    text('VS', half, h / 2, 36 * size, 72 * size, 'center', 800);
  }

  function pool(w: number, h: number) {
    if (!studio.pool.length) {
      text('Waiting for mappool', w / 2, h / 2, 26, w * 0.9);
      return;
    }
    // Each mod starts a fresh row, with any short final row centred.
    const columns = studio.pool.length > 24 ? 4 : studio.pool.length > 14 ? 3 : 2;
    const rows: Studio['pool'][] = [];
    for (const group of groups) {
      const maps = studio.pool.filter((card) => card.group === group);
      for (let i = 0; i < maps.length; i += columns) rows.push(maps.slice(i, i + columns));
    }
    const gap = Math.min((h / (rows.length + 1)) * 0.1, 10, w * 0.02);
    const cardWidth = (w - gap) / columns - gap;
    const cardHeight = (h - gap) / rows.length - gap;
    const size = Math.min(cardWidth / 460, cardHeight / 62, 1.12);
    const counts = new Map<string, number>();
    rows.forEach((row, j) =>
      row.forEach((map, i) => {
        const number = (counts.get(map.group) ?? 0) + 1;
        counts.set(map.group, number);
        const x = gap + ((columns - row.length) / 2 + i) * (cardWidth + gap);
        const y = gap + j * (cardHeight + gap);
        const banned = map.state.startsWith('Ban');
        const picked = map.state.startsWith('Pick');
        const dimmed = banned || map.state === 'Played';
        const color = banned || picked ? teamColor(map.state.endsWith('1') ? 0 : 1) : ink;
        const middle = y + cardHeight / 2;
        const label = map.group + (map.group === 'TB' && number === 1 ? '' : number);
        ctx.save();
        ctx.beginPath();
        ctx.rect(x, y, cardWidth, cardHeight);
        ctx.clip();
        if (map.cover) image(map.cover, x, y, cardWidth, cardHeight, true);
        rect(base, x, y, cardWidth, cardHeight, map.cover?.width ? 0.72 : 0.92);
        rect(color, x, y, cardWidth, cardHeight, picked ? 0.24 : 0.08);
        rect(color, x, y, 5 * size, cardHeight);
        text(label, x + 38 * size, middle, 21 * size, 62 * size, 'center', 750);
        const status =
          map.state === 'Available'
            ? ''
            : map.state.replace(
                / [12]$/,
                (n) => ' · ' + board.teams.find((t) => t.id === Number(n) - 1)?.name,
              );
        const body = cardWidth - 88 * size;
        text(
          map.title,
          x + 76 * size,
          middle - (map.stats || status ? 13 * size : 0),
          22 * size,
          body,
          'left',
          650,
        );
        text(
          map.stats,
          x + 76 * size,
          middle + 14 * size,
          17 * size,
          body - (status ? 155 * size : 0),
          'left',
          450,
        );
        if (dimmed) rect(field, x, y, cardWidth, cardHeight, 0.42);
        if (status) {
          rect(base, x + cardWidth - 156 * size, middle + size, 144 * size, 27 * size, 0.88);
          rect(color, x + cardWidth - 156 * size, middle + size, 4 * size, 27 * size);
          text(
            status,
            x + cardWidth - 84 * size,
            middle + 14 * size,
            17 * size,
            134 * size,
            'center',
            700,
          );
        }
        ctx.restore();
      }),
    );
  }

  ctx.save();
  ctx.setTransform(ctx.canvas.width / width, 0, 0, ctx.canvas.height / height, 0, 0);
  ctx.textBaseline = 'middle';
  rect(base, 0, 0, width, height);
  if (studio.background) {
    image(studio.background, 0, 0, width, height, true);
    rect(base, 0, 0, width, height, studio.dim);
  } else {
    const wash = ctx.createLinearGradient(0, 0, width, height);
    wash.addColorStop(0, teamColor(left.id));
    wash.addColorStop(0.48, field);
    wash.addColorStop(1, teamColor(right.id));
    rect(wash, 0, 0, width, height, 0.21);
  }
  for (const g of studio.gradients) gradientLayer(ctx, g);
  scenery(ctx, studio.motion, teamColor(left.id), teamColor(right.id), ink);
  layer(boxes.header, header);
  if (studio.scene === 'Post-game') {
    layer(boxes.result, result);
    ctx.restore();
    return;
  }
  layer(boxes.pool, pool);
  layer(boxes.rosters, rosters);
  if (studio.scene === 'Gameplay' || studio.scene === 'Lobby') {
    if (observer && studio.scene === 'Gameplay') {
      layer(boxes.players, (w, h) => tile(observer, w, h, ''));
    } else if (boxes.players && !boxes.players.hidden) {
      const positions = tileBoxes(scene);
      for (const team of board.teams) {
        players[team.id].forEach((slot, i) => {
          const entries = players.some((team) => team.some((p) => p.stream))
            ? undefined
            : studio.data?.players[team.id];
          const name = slot.name.trim().slice(0, 40);
          const entry = name
            ? entries?.find((player) => player.name.trim().toLowerCase() === name.toLowerCase())
            : entries?.[i];
          const label = name || entry?.name || team.name + ' ' + (i + 1);
          layer(positions[playerKey(team.id, i)], (w, h) =>
            tile(slot, w, h, label, team.id, entry),
          );
        });
      }
    }
  }
  layer(boxes.lead, lead);
  layer(boxes.song, song);
  layer(boxes.headline, (w, h) => {
    const scale = Math.min(w / 900, h / 285);
    const centre = w / 2;
    const middle = h / 2;
    const detail = studio.subtitle || studio.round;
    ctx.save();
    ctx.shadowColor = 'rgba(0,0,0,0.65)';
    ctx.shadowBlur = 10 * scale;
    if (studio.logo)
      image(studio.logo, centre - 110 * scale, middle - 139 * scale, 220 * scale, 70 * scale);
    else text(studio.title, centre, middle - 86 * scale, 28 * scale, w * 0.9, 'center', 600);
    text(studio.headline || 'Welcome', centre, middle, 76 * scale, w * 0.96, 'center', 800);
    text(detail, centre, middle + 85 * scale, 30 * scale, w * 0.94, 'center', 500);
    ctx.restore();
  });
  layer(boxes.chat, chat);
  ctx.restore();
}
