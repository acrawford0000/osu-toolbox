import { applyReplicaFlag } from './flags';
import { decodeVisual } from './preview-skin';
import type { GridCell, GridClock, GridSetup, GridUpdate } from './grid-sync';
import type { Skin } from './model';
type Tile = Omit<GridCell, 'skin' | 'play'> & NonNullable<GridCell['play']> & { skin?: Skin };
// One decoder per distinct visual in this window. Keep references stable across
// clock corrections, reordering and gain changes. Never decode sounds here.
export class GridReceiver {
  clock = $state.raw<GridClock>();
  setup = $state.raw<GridSetup>();
  tiles = $state.raw<(Tile | null)[]>([]);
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
    this.materials = active;
    this.tiles = next;
  }
}
