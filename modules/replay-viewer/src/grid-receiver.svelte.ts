import { applyReplicaFlag } from './flags';
import { decodeVisual } from './preview-skin';
import type { GridCell, GridClock, GridSetup, GridUpdate } from './grid-sync';
import type { AnalysisCursor, Skin } from './model';
type Tile = Omit<GridCell, 'skin' | 'play'> & NonNullable<GridCell['play']> & { skin?: Skin };
// One decoder per distinct visual in this window. Keep references stable across
// clock corrections, reordering and gain changes. Never decode sounds here.
export class GridReceiver {
  clock = $state.raw<GridClock>();
  setup = $state.raw<GridSetup>();
  cursors = $state.raw<AnalysisCursor[]>();
  tiles = $state.raw<(Tile | null)[]>([]);
  // A grid follows the host until a local control overrides that setting.
  overrides = $state<
    Partial<
      Pick<
        GridClock,
        'quality' | 'dim' | 'cursorSize' | 'trails' | 'flyingNotes' | 'acceleration' | 'unlimited'
      >
    > & {
      order?: string;
      layout?: string;
    }
  >({});
  get background() {
    return this.tiles.find((t) => t?.background)?.background ?? '';
  }
  get replay() {
    return this.tiles.find((t) => t?.replay.mode === 0 || t?.replay.mode === 2)?.replay;
  }
  get quality() {
    return this.overrides.quality ?? this.clock!.quality;
  }
  set quality(value: GridClock['quality']) {
    this.overrides.quality = value;
  }
  get dim() {
    return this.overrides.dim ?? this.clock!.dim;
  }
  set dim(value: GridClock['dim']) {
    this.overrides.dim = value;
  }
  get cursorSize() {
    return this.overrides.cursorSize ?? this.clock!.cursorSize;
  }
  set cursorSize(value: GridClock['cursorSize']) {
    this.overrides.cursorSize = value;
  }
  get hasTaiko() {
    return this.tiles.some((t) => t?.replay.mode === 1);
  }
  get flyingNotes() {
    return this.overrides.flyingNotes ?? this.clock?.flyingNotes ?? true;
  }
  set flyingNotes(value: boolean) {
    this.overrides.flyingNotes = value;
  }
  get trails() {
    return this.overrides.trails ?? this.clock!.trails;
  }
  set trails(value: GridClock['trails']) {
    this.overrides.trails = value;
  }
  readonly supportsUnlimited = true;
  get unlimited() {
    return this.overrides.unlimited ?? !!this.clock?.unlimited;
  }
  set unlimited(value: boolean) {
    this.overrides.unlimited = value;
  }
  get acceleration() {
    return this.overrides.acceleration ?? this.clock!.acceleration;
  }
  set acceleration(value: GridClock['acceleration']) {
    this.overrides.acceleration = value;
  }
  private materials = new Map<string, Promise<Skin>>();
  receive(data: GridUpdate) {
    this.clock = data.clock;
    const setup = data.setup;
    if (!setup) return;
    this.setup = setup;
    const active = new Map<string, Promise<Skin>>();
    const next = setup.cells.map((cell): Tile | null => {
      if (!cell) return null;
      const { skin: visual, play, ...rest } = cell;
      const old = this.tiles.find((x) => x?.id === cell.id);
      const game = play ?? old;
      if (!game) return null;
      applyReplicaFlag(game.replay, cell.flag);
      const { material } = cell;
      const ready = this.tiles.find((t) => t?.material === material)?.skin;
      const pending =
        active.get(material) ?? this.materials.get(material) ?? (visual && decodeVisual(visual));
      if (pending && !active.has(material)) {
        active.set(material, pending);
        if (!ready)
          void pending.then((s) => {
            if (this.materials.get(material) !== pending) return;
            this.tiles = this.tiles.map((t) => (t?.material === material ? { ...t, skin: s } : t));
          });
      }
      return { ...rest, replay: game.replay, map: game.map, skin: ready };
    });
    const prior = this.cursors;
    this.cursors = setup.analysis?.flatMap((cursor) => {
      const frames =
        cursor.frames ??
        next.find((t) => t?.id === cursor.id)?.replay.frames ??
        prior?.find((t) => t.id === cursor.id)?.frames;
      return frames ? [{ ...cursor, frames }] : [];
    });
    this.materials = active;
    this.tiles = next;
  }
}
