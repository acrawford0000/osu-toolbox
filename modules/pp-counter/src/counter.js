// @ts-check
import bundled from '../../../assets/counters/index.json' with { type: 'json' };
// Standalone ES module. The same file is copied to the operator's tosu static folder.
// No Toolbox imports, external resources, account access or stored gameplay packets.
export const designs = [
  {
    id: 'orbit',
    name: 'Orbit',
    width: 326,
    height: 134,
    description: 'PP, accuracy gauge and combo.',
  },
  {
    id: 'needle',
    name: 'Needle',
    width: 347,
    height: 70,
    description: 'A low-profile strip with current PP, accuracy and combo.',
  },
  {
    id: 'ribbon',
    name: 'Ribbon',
    width: 346,
    height: 95,
    description: 'A gold PP ribbon with a bar showing accuracy.',
  },
  {
    id: 'delta',
    name: 'Delta',
    width: 340,
    height: 105,
    description: 'A peaked counter with accuracy and combo below PP.',
  },
  {
    id: 'split',
    name: 'Split',
    width: 341,
    height: 92,
    description: 'Separate panels for PP and play statistics.',
  },
  {
    id: 'mono',
    name: 'Mono',
    width: 340,
    height: 100,
    description: 'Large, high-contrast PP only.',
  },
];
export const recipes = [...bundled.items];
/** @param {typeof recipes} items */
export function register(items) {
  for (const item of items) {
    if (!recipes.some((r) => r.id === item.id)) recipes.push(item);
    if (item.style === 'jkps' || designs.some((d) => d.id === item.id)) continue;
    designs.push({
      id: item.id,
      name: item.name,
      width: 360,
      height: 108,
      description:
        item.style === 'classic'
          ? 'A retro desktop monitor with recessed readouts.'
          : item.style === 'sakura'
            ? 'Cherry blossoms on a plum backdrop.'
            : 'Falling triangles and a luminous accent strip.',
    });
  }
}
register(bundled.items);
/** @param {string} id */
export function animated(id) {
  return recipes.some((r) => r.id === id && r.style === 'triangles');
}
/** @param {()=>void} render */
export function animate(render) {
  let frame = 0,
    last = 0;
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  /** @param {number} time */
  function update(time) {
    if (time - last >= 32) {
      render();
      last = time;
    }
    frame = requestAnimationFrame(update);
  }
  function reset() {
    cancelAnimationFrame(frame);
    render();
    if (!motion.matches) frame = requestAnimationFrame(update);
  }
  reset();
  motion.addEventListener('change', reset);
  return () => {
    cancelAnimationFrame(frame);
    motion.removeEventListener('change', reset);
  };
}
export const sample = { pp: 248, accuracy: 98.62, combo: 742 };

/** @param {unknown} value @param {number} max */
function metric(value, max) {
  return typeof value === 'number' && value >= 0 && value <= max ? value : null;
}

/** Project only live fields, never forward names, chat, paths or raw error text.
 * @param {string} text */
export function project(text) {
  if (typeof text !== 'string' || text.length > 1024 * 1024) return null;
  try {
    const raw = JSON.parse(text);
    if (raw?.client !== 'stable' && raw?.client !== 'lazer') return null;
    const client = raw.client;
    if (raw.state?.number !== 2 || raw.game?.paused === true) return { client, values: null };
    const play = raw.play;
    return {
      client,
      values: {
        pp: metric(play?.pp?.current, 1e6),
        accuracy: metric(play?.accuracy, 100),
        combo: metric(play?.combo?.current, 1e6),
      },
    };
  } catch {
    return null;
  }
}

/** @param {(data:ReturnType<typeof project>)=>void} emit
 * @param {string} [endpoint] @param {()=>Promise<boolean>} [ready] */
export function follow(emit, endpoint = 'ws://127.0.0.1:24050/websocket/v2', ready) {
  /** @type {WebSocket | undefined} */
  let socket;
  let stopped = false,
    last = 0,
    next = 0,
    retry = 1000;
  function clear() {
    last = 0;
    emit(null);
  }
  let checking = false,
    verifiedUntil = 0;
  async function open() {
    if (stopped || checking || Date.now() < next) return;
    if (ready && (!socket || Date.now() >= verifiedUntil)) {
      checking = true;
      const verified = await ready().catch(() => false);
      checking = false;
      if (stopped) return;
      if (!verified) {
        socket?.close();
        socket = undefined;
        next = Date.now() + 3000;
        clear();
        return;
      }
      verifiedUntil = Date.now() + 5000;
    }
    if (socket || Date.now() < next) return;
    try {
      const ws = new WebSocket(endpoint);
      socket = ws;
      const connectAt = Date.now();
      ws.onmessage = (event) => {
        if (stopped || ws !== socket) return;
        const data = project(event.data);
        if (!data) {
          clear();
          return;
        }
        retry = 1000;
        last = Date.now();
        emit(data);
      };
      ws.onclose = () => {
        if (stopped || ws !== socket) return;
        socket = undefined;
        clear();
        next = Date.now() + retry;
        retry = Math.min(retry * 2, 10000);
      };
      ws.onerror = () => ws.close();
      ws.onopen = () => {
        if (stopped || Date.now() - connectAt > 15000) ws.close();
      };
    } catch {
      next = Date.now() + 5000;
      clear();
    }
  }
  open();
  const timer = window.setInterval(() => {
    if (last && Date.now() - last > 2000) clear();
    open();
  }, 500);
  return () => {
    stopped = true;
    window.clearInterval(timer);
    socket?.close();
  };
}

/** @param {CanvasRenderingContext2D} ctx @param {string} id
 * @param {{pp:number|null,accuracy:number|null,combo:number|null}|null} values */
export function draw(ctx, id, values) {
  const pp = values?.pp == null ? '—' : String(Math.round(values.pp));
  const acc = values?.accuracy == null ? '—' : values.accuracy.toFixed(2) + '%';
  const combo = values?.combo == null ? '—' : Math.round(values.combo) + '×';
  const pct = (values?.accuracy ?? 0) / 100;
  const ink = '#10111bf5',
    pink = '#ffabd0',
    pale = '#c9cada',
    gold = '#f7d481';
  /** @param {number} x @param {number} y @param {number} w @param {number} h @param {number} r @param {string} fill */
  function box(x, y, w, h, r, fill) {
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
    ctx.fill();
  }
  /** @param {number} x @param {number} y @param {number} size @param {string} s @param {number} max @param {string} [color] */
  function label(x, y, size, s, max, color = 'white') {
    ctx.fillStyle = color;
    ctx.font = 'bold ' + size + 'px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.fillText(s, x, y, max);
  }
  /** @param {number[]} points @param {string} color */
  function shape(points, color) {
    ctx.beginPath();
    for (let i = 0; i < points.length; i += 2) ctx.lineTo(points[i] ?? 0, points[i + 1] ?? 0);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
  }
  const recipe = recipes.find((r) => r.id === id && r.style !== 'jkps');
  if (recipe) {
    ctx.save();
    const { color, text } = recipe;
    const now =
      typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
        ? 0
        : performance.now() / 1000;
    if (recipe.style === 'classic') {
      box(0, 0, 360, 108, 0, '#0a0a0a');
      box(0, 0, 358, 106, 0, '#ffffff');
      box(2, 2, 356, 104, 0, '#c0c0c0');
      box(5, 5, 350, 23, 0, color);
      for (let i = 0; i < 3; i++)
        box(11 + i * 4, 20 - i * 4, 3, 5 + i * 4, 0, ['#71f197', '#ffff79', '#ff897a'][i] ?? text);
      ctx.fillStyle = text;
      ctx.font = 'bold 14px Tahoma, Arial';
      ctx.textAlign = 'left';
      ctx.fillText('Performance Monitor', 30, 22);
      for (let i = 0; i < 3; i++) {
        const x = 292 + 20 * i;
        box(x, 9, 18, 16, 0, '#121212');
        box(x, 9, 17, 15, 0, 'white');
        box(x + 1, 10, 15, 13, 0, '#c0c0c0');
        label(x + 9, 21, 12, ['_', '□', '×'][i] ?? '', 14, 'black');
      }
      for (const [i, value] of [pp, acc, combo].entries()) {
        const x = 8 + 116 * i;
        box(x, 34, 112, 64, 0, 'white');
        box(x, 34, 111, 63, 0, '#787878');
        box(x + 2, 36, 109, 61, 0, '#e7e7e7');
        label(x + 56, 54, 12, ['PP', 'ACCURACY', 'COMBO'][i] ?? '', 103, color);
        label(x + 56, 85, i === 0 ? 30 : 23, value, 101, '#131313');
      }
    } else {
      box(0, 0, 360, 108, 15, color);
      ctx.clip();
      if (recipe.style === 'sakura') {
        const wash = ctx.createLinearGradient(0, 0, 350, 110);
        wash.addColorStop(0, text + '56');
        wash.addColorStop(0.6, '#240d2220');
        wash.addColorStop(1, text + '32');
        ctx.fillStyle = wash;
        ctx.fillRect(0, 0, 360, 108);
        ctx.strokeStyle = '#381928';
        ctx.lineWidth = 3;
        ctx.beginPath();
        ctx.moveTo(0, 68);
        ctx.quadraticCurveTo(13, 18, 114, 0);
        ctx.moveTo(302, 108);
        ctx.quadraticCurveTo(338, 78, 360, 21);
        ctx.stroke();
        for (const [x, y, r] of /** @type {[number,number,number][]} */ ([
          [8, 45, 10],
          [23, 26, 15],
          [51, 14, 10],
          [83, 4, 6],
          [351, 50, 12],
          [341, 75, 15],
          [321, 98, 11],
          [351, 103, 8],
        ])) {
          ctx.save();
          ctx.translate(x, y);
          ctx.rotate(x);
          for (let i = 0; i < 5; i++) {
            ctx.rotate((2 * Math.PI) / 5);
            ctx.fillStyle = i % 2 ? '#fff0eb' : text;
            ctx.beginPath();
            ctx.moveTo(0, 0);
            ctx.bezierCurveTo(-r, -r * 0.42, -r * 0.34, -r * 1.22, 0, -r * 0.8);
            ctx.bezierCurveTo(r * 0.34, -r * 1.22, r, -r * 0.42, 0, 0);
            ctx.fill();
          }
          box(-r * 0.18, -r * 0.18, r * 0.36, r * 0.36, 3, '#ffb55e');
          ctx.restore();
        }
        for (let i = 0; i < 19; i++) {
          ctx.save();
          ctx.translate(32 + ((i * 73) % 295), (i * 67) % 106);
          ctx.rotate(i * 1.5);
          ctx.fillStyle = text + '65';
          ctx.beginPath();
          ctx.ellipse(0, 0, 3.8, 1.6, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
      } else {
        const g = ctx.createLinearGradient(0, 0, 340, 105);
        g.addColorStop(0, text + '80');
        g.addColorStop(0.6, '#00000012');
        g.addColorStop(1, '#683cbe87');
        ctx.fillStyle = g;
        ctx.fillRect(0, 0, 360, 108);
        for (let i = 0; i < 36; i++) {
          const size = 5 + ((i * 17) % 23);
          ctx.save();
          ctx.translate((i * 139) % 373, ((i * 47 + now * (12 + (i % 6) * 3)) % 170) - 30);
          ctx.rotate(i * 3.4 + now * (i % 2 ? 0.24 : -0.17));
          ctx.globalAlpha = 0.1 + (i % 5) * 0.065;
          shape(
            [0, -size, size * 0.866, size * 0.5, -size * 0.866, size * 0.5],
            i % 3 ? text : '#f2deff',
          );
          ctx.restore();
        }
        box(0, 0, 360, 108, 0, '#130d202e');
        box(0, 103, 360, 5, 0, text);
      }
      for (const [i, value] of [pp, acc, combo].entries()) {
        const x = [80, 191, 284][i] ?? 0;
        ctx.shadowColor = '#16071d';
        ctx.shadowBlur = 4;
        label(x, 43, 12, ['LIVE PP', 'ACCURACY', 'COMBO'][i] ?? '', 81, text);
        label(x, 76, i === 0 ? 34 : 21, value, i === 0 ? 91 : 84);
        ctx.shadowBlur = 0;
      }
    }
    ctx.restore();
    return;
  }
  switch (id) {
    case 'orbit':
      box(51, 15, 273, 104, 21, ink);
      box(1, 1, 132, 132, 66, '#171625');
      ctx.lineWidth = 7;
      ctx.lineCap = 'round';
      for (const part of [1, pct]) {
        ctx.beginPath();
        ctx.arc(67, 67, 58, 2.13, 2.13 + 5.18 * part);
        ctx.strokeStyle = part === 1 && pct !== 1 ? '#373345' : pink;
        ctx.stroke();
      }
      label(67, 73, 41, pp, 96);
      label(67, 96, 19, 'PP', 53, pink);
      label(199, 61, 27, acc, 101);
      label(198, 95, 26, combo, 99);
      label(284, 59, 14, 'ACC', 40, pale);
      label(276, 94, 14, 'COMBO', 56, pale);
      break;
    case 'needle':
      box(0, 0, 347, 70, 14, ink);
      box(13, 14, 4, 42, 2, '#80f1d7');
      for (const x of [139, 258]) box(x, 16, 2, 38, 0, '#404251');
      label(62, 47, 34, pp, 72);
      label(113, 46, 19, 'pp', 30, '#80f1d7');
      label(199, 44, 24, acc, 105);
      label(302, 44, 24, combo, 77);
      break;
    case 'ribbon':
      shape([16, 0, 345, 0, 330, 62, 0, 62], gold);
      shape([110, 0, 345, 0, 330, 62, 97, 62], ink);
      label(56, 44, 36, pp, 78, ink);
      label(128, 42, 24, 'PP', 33, gold);
      label(209, 42, 23, acc, 101);
      label(294, 42, 20, combo, 66);
      box(11, 73, 315, 5, 1, '#3d3558');
      box(11, 73, 315 * pct, 5, 1, gold);
      break;
    case 'delta':
      shape([0, 42, 170, 0, 340, 42, 340, 99, 0, 99], '#b9b2ff');
      shape([0, 47, 170, 5, 340, 47, 340, 99, 0, 99], '#151728');
      label(170, 58, 42, pp + ' pp', 260);
      label(170, 87, 20, acc + '   •   ' + combo, 295, '#c8c1ff');
      break;
    case 'split':
      box(0, 0, 127, 92, 16, '#d7ebff');
      box(136, 0, 205, 92, 16, ink);
      label(64, 49, 40, pp, 115, '#182443');
      label(64, 75, 19, 'PP', 50, '#394967');
      label(188, 33, 15, 'ACC', 76, '#9acbff');
      label(285, 33, 15, 'COMBO', 76, '#9acbff');
      label(188, 66, 23, acc, 96);
      label(289, 66, 23, combo, 90);
      break;
    case 'mono':
      ctx.save();
      ctx.shadowBlur = 6;
      ctx.shadowColor = ink;
      label(170, 74, 68, pp + ' pp', 325);
      ctx.restore();
  }
}

/** @param {HTMLCanvasElement} canvas @param {string} id @param {string} [endpoint] @param {()=>Promise<boolean>} [ready] */
export function play(canvas, id, endpoint, ready) {
  const ctx = canvas.getContext('2d');
  if (!ctx) throw Error('Canvas unavailable');
  /** @param {ReturnType<typeof project>} data */
  function paint(data) {
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    draw(ctx, id, data?.values ?? null);
    canvas.setAttribute(
      'aria-label',
      data?.values?.pp != null ? Math.round(data.values.pp) + ' pp' : 'Waiting for live PP',
    );
  }
  paint(null);
  /** @type {ReturnType<typeof project>} */
  let latest = null;
  const stop = follow(
    (data) => {
      latest = data;
      paint(data);
    },
    endpoint,
    ready,
  );
  const end = animated(id) ? animate(() => paint(latest)) : undefined;
  return () => {
    stop();
    end?.();
  };
}
