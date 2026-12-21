<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    tiles,
    surface,
    toolbar,
    controls,
    empty,
    readout,
    side = 'bottom',
    dim = 0,
    embedded = false,
  }: {
    tiles: ({ label: string; background?: string } | null)[];
    surface: (index: number, canvas: HTMLCanvasElement) => void | (() => void);
    toolbar?: Snippet;
    controls?: Snippet;
    empty?: Snippet<[number]>;
    readout?: Snippet;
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
    <div class="fit">
      <div class="matrix" class:duet={tiles.length === 2} role="group" aria-label="Game views">
        {#each tiles as tile, i (i)}
          <div
            class="cell"
            style:background-image={tile?.background?.startsWith('blob:')
              ? 'url("' + tile.background + '")'
              : undefined}
          >
            {#if tile}
              <div class="shade" style:opacity={dim}></div>
              <canvas aria-label={tile.label} {@attach attachTile(i)}></canvas>
            {:else}
              {@render empty?.(i)}
            {/if}
          </div>
        {/each}
      </div>
    </div>
    {#if readout}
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
    --ratio: 1.77777778;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    width: min(100cqw, calc(100cqh * var(--ratio)));
    aspect-ratio: 16/9;
    gap: 0;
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
