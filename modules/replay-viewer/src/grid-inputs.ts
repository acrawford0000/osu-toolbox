type Taiko = { order?: string; layout?: string };
type Point = { x: number; y: number };
const prefix = 'replay.grid.inputs.';

function read(key: string) {
  try {
    return JSON.parse(localStorage.getItem(prefix + key) ?? 'null');
  } catch {
    return null;
  }
}

function choice(value: unknown, options: string[]) {
  return typeof value === 'string' && options.includes(value) ? value : undefined;
}
function taiko(value: unknown): Taiko {
  const orders = ['original', 'ddkk', 'kddk'];
  const input = value as Taiko | null;
  const order = choice(input?.order, orders);
  const layout = choice(input?.layout, [...orders, 'drums', 'line']);
  return { ...(order && { order }), ...(layout && { layout }) };
}
export function gridInputs() {
  const positions: Point[] = [];
  const saved = read('positions');
  for (let i = 0; i < 4; i++) {
    const point = saved?.[i];
    const valid = (n: number) => Number.isFinite(n) && n >= 0 && n <= 1;
    positions.push(
      valid(point?.x) && valid(point?.y)
        ? point
        : { x: i % 2 ? 0.99 : 0.01, y: i < 2 ? 0.01 : 0.99 },
    );
  }
  const hidden = read('hidden');
  const byPlayer: Record<string, Taiko> = {};
  for (const [id, value] of Object.entries(read('byPlayer') ?? {})) {
    if (/^[A-Z]+$/.test(id)) byPlayer[id] = taiko(value);
  }
  return {
    positions,
    byPlayer,
    defaults: taiko(read('defaults')),
    dock: choice(read('dock'), ['bottom', 'left', 'right', 'edges', 'float']),
    keys: read('keys') !== false,
    timeline: read('timeline') === true,
    color: choice(read('color'), ['player', 'mode', 'theme']) ?? 'player',
    hidden: Array.isArray(hidden)
      ? hidden.filter((id): id is string => typeof id === 'string')
      : [],
  };
}

// Other open grids keep their own live settings. Only publish changed choices.
export function gridInputWriter() {
  const previous = new Map<string, string>();
  return (settings: ReturnType<typeof gridInputs>) => {
    for (const [key, value] of Object.entries(settings)) {
      const json = JSON.stringify(value ?? null);
      if (previous.has(key) && previous.get(key) !== json) {
        try {
          localStorage.setItem(prefix + key, json);
        } catch {
          // Storage may be disabled in the preview.
        }
      }
      previous.set(key, json);
    }
  };
}
