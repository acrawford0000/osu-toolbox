<script lang="ts">
  import FloatingReadout from './FloatingReadout.svelte';
  import type { Snippet } from 'svelte';
  let {
    tiles,
    surface,
    speedKey,
    toolbar,
    controls,
    empty,
    readout,
    adjacent,
    floating,
    rows = 1,
    side = 'bottom',
    dim = 0,
    embedded = false,
  }: {
    tiles: ({ label: string; background?: string; speed?: number } | null)[];
    speedKey?: (index: number, event: KeyboardEvent) => void;
    surface: (index: number, canvas: HTMLCanvasElement) => void | (() => void);
    toolbar?: Snippet;
    controls?: Snippet;
    empty?: Snippet<[number]>;
    readout?: Snippet;
    adjacent?: Snippet<[number]>;
    floating?: {
      index: number;
      label: string;
      x: number;
      y: number;
      move: (x: number, y: number) => void;
    }[];
    rows?: number;
    side?: string;
    dim?: number;
    embedded?: boolean;
  } = $props();
  // Keys are physical cells. Keep the drawing surface while a skin changes.
  const attachTile = (i: number) => (node: HTMLCanvasElement) => surface(i, node);
</script>

<div class="preview-grid" class:embedded>
  {#if toolbar}<div class="chrome">{@render toolbar()}</div>{/if}
  <div class="stage" class:bottom={side === 'bottom'} class:left={side === 'left'}>
    {#if adjacent && !floating}
      <aside class="edge" aria-label="Left inputs" class:double={rows === 2}>
        <div>{@render adjacent(0)}</div>
        {#if rows === 2}<div>{@render adjacent(2)}</div>{/if}
      </aside>
    {/if}
    <div class="fit">
      <div
        class="matrix"
        class:single={tiles.length === 1}
        class:duet={tiles.length === 2}
        class:fill={tiles.length === 4 && !!floating}
        role="group"
        aria-label="Game views"
      >
        {#each tiles as tile, i (i)}
          <div
            class="cell"
            style:background-image={tile?.background?.startsWith('blob:')
              ? 'url("' + tile.background + '")'
              : undefined}
          >
            {#if tile}
              <div class="shade" style:opacity={dim}></div>
              {#if tile.speed !== undefined}
                <button
                  type="button"
                  class="speed-target"
                  aria-label={'Mania scroll speed for ' + tile.label}
                  title="Focus to change scroll speed with F3 / F4 or Ctrl − / +"
                  aria-keyshortcuts="F3 F4 Control+- Control++"
                  onclick={(e) => e.currentTarget.focus({ preventScroll: true })}
                  onkeydown={(e) => speedKey?.(i, e)}
                >
                  <canvas aria-label={tile.label} {@attach attachTile(i)}></canvas>
                  <span>Speed {tile.speed} · F3 / F4</span>
                </button>
              {:else}
                <canvas aria-label={tile.label} {@attach attachTile(i)}></canvas>
              {/if}
            {:else}
              {@render empty?.(i)}
            {/if}
          </div>
        {/each}
        {#if floating && adjacent}
          {#each floating as panel (panel.index)}
            <FloatingReadout {...panel}>{@render adjacent(panel.index)}</FloatingReadout>
          {/each}
        {/if}
      </div>
    </div>
    {#if adjacent && !floating}
      <aside class="edge" aria-label="Right inputs" class:double={rows === 2}>
        <div>{@render adjacent(1)}</div>
        {#if rows === 2}<div>{@render adjacent(3)}</div>{/if}
      </aside>
    {:else if readout}
      <aside aria-label="Grid inputs">{@render readout()}</aside>
    {/if}
  </div>
  {#if controls}<div class="chrome">{@render controls()}</div>{/if}
</div>

<style>
  .preview-grid {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 100dvh;
    overflow: auto;
    container-type: inline-size;
    color: var(--foreground);
    background: var(--background);
  }
  .preview-grid.embedded {
    height: 22rem;
  }
  .chrome {
    padding: 0.5rem 0.75rem;
    background: var(--card);
    flex: none;
    max-height: 35dvh;
    overflow: auto;
  }
  .stage {
    display: flex;
    flex: 1;
    min-height: 8rem;
    min-width: 0;
  }
  .stage.bottom {
    flex-direction: column;
  }
  .stage.left {
    flex-direction: row-reverse;
  }
  .fit {
    position: relative;
    display: grid;
    place-items: center;
    place-content: center;
    container-type: size;
    min-width: 0;
    min-height: 0;
    flex: 1;
    background: var(--media-shade);
  }
  .matrix {
    position: relative;
    --ratio: 1.77777778;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    width: min(100cqw, calc(100cqh * var(--ratio)));
    aspect-ratio: 16/9;
    gap: 0;
  }
  .matrix.fill {
    width: 100cqw;
    height: 100cqh;
    aspect-ratio: auto;
  }
  .matrix.single {
    grid-template-columns: minmax(0, 1fr);
  }
  aside.edge {
    width: clamp(8rem, 20%, 18rem);
    max-width: 26%;
    grid-template-rows: minmax(0, 1fr);
    padding: 0;
    align-content: stretch;
    gap: 0;
  }
  aside.edge.double {
    grid-template-rows: repeat(2, minmax(0, 1fr));
  }
  .edge > div {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: safe center;
    overflow: auto;
    padding: 0.5rem;
  }
  .edge > div + div {
    border-top: 1px solid var(--border);
  }
  .matrix.duet {
    --ratio: 3.55555556;
    aspect-ratio: 32/9;
  }
  .cell {
    display: grid;
    place-items: center;
    position: relative;
    overflow: hidden;
    background: center / cover no-repeat;
    min-width: 0;
    min-height: 0;
  }
  .speed-target {
    position: absolute;
    inset: 0;
    cursor: pointer;
    padding: 0;
    border: none;
    background: transparent;
  }
  .speed-target:focus {
    outline: 2px solid var(--ring);
    outline-offset: -2px;
  }
  .speed-target span {
    position: absolute;
    top: 0.35rem;
    left: 50%;
    transform: translateX(-50%);
    color: var(--foreground);
    background: var(--card);
    font-size: 0.75rem;
    padding: 0.15rem 0.5rem;
    border-radius: var(--radius);
    white-space: nowrap;
    visibility: hidden;
  }
  .speed-target:focus span {
    visibility: visible;
  }
  .shade,
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .shade {
    background: var(--media-shade);
  }
  aside {
    display: grid;
    align-content: start;
    gap: 0.5rem;
    padding: 0.5rem;
    overflow: auto;
    background: var(--card);
    min-height: 0;
    min-width: 0;
    flex: none;
    width: min(38%, 19rem);
  }
  .bottom aside {
    width: 100%;
    max-height: 40%;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
  }
  :global(html[data-window-fullscreen]) .preview-grid:not(.embedded) .chrome {
    display: none;
  }
  :global(html[data-window-fullscreen]) .preview-grid:not(.embedded) .stage {
    min-height: 0;
  }
</style>
