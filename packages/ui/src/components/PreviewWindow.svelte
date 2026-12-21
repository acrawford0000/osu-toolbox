<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title,
    toolbar,
    pickers,
    children,
    sidebar,
    readout,
    controls,
    status,
    fixed = false,
    embedded = false,
  }: {
    title: string;
    toolbar?: Snippet;
    pickers: Snippet;
    children: Snippet;
    sidebar?: Snippet;
    readout?: Snippet;
    controls: Snippet;
    status?: string;
    fixed?: boolean;
    embedded?: boolean;
  } = $props();
</script>

<div class={['preview-window', embedded && 'embedded']}>
  {#if toolbar}
    <strong class="truncate text-base" {title}>{title}</strong>
    {@render toolbar()}
  {:else}
    <div class="pickers">
      <strong class="truncate text-sm" {title}>{title}</strong>
      {@render pickers()}
    </div>
  {/if}
  {#if status}<p role="status" class="truncate text-xs text-muted-foreground" title={status}>
      {status}
    </p>{/if}
  <div class={['body', sidebar && 'with-sidebar']}>
    <div class={['surface', fixed && 'fixedStage']}>
      {@render children()}
    </div>
    {#if sidebar}
      <aside>{@render sidebar()}</aside>
    {/if}
    {#if readout}
      <div class="readout">{@render readout()}</div>
    {/if}
  </div>
  {#if toolbar}
    <div class="pickers settings">{@render pickers()}</div>
  {/if}
  {@render controls()}
</div>

<style>
  .preview-window {
    height: 100dvh;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    padding: 0.625rem 0.875rem;
    overflow: auto;
    container-type: inline-size;
  }
  .embedded {
    height: 24rem;
  }
  .pickers {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .pickers > :global(*) {
    flex: 1 1 0;
    min-width: 0;
  }
  .pickers > :global(label) {
    flex: 0 0 auto;
  }
  .pickers > :global(button) {
    flex: none;
  }
  .pickers > strong {
    max-width: 44%;
  }
  .settings {
    flex-wrap: wrap;
  }
  .settings > :global(*) {
    flex: 1 1 12rem;
  }
  .settings > :global(div) > :global(div) {
    flex: 1;
  }
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(5rem, 1fr) auto;
    flex: 1 0 auto;
  }
  .body:has(.readout) {
    row-gap: 0.375rem;
  }
  .body:has(.fixedStage) {
    grid-template-rows: minmax(11rem, 1fr) auto;
  }
  .with-sidebar {
    grid-template-columns: minmax(0, 1fr) clamp(18rem, 22%, 20rem);
    column-gap: 0.75rem;
  }
  aside {
    grid-area: 1 / 2 / 3 / 3;
    contain: size;
    padding: 0.875rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--card);
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .readout {
    max-height: clamp(4rem, 22dvh, 12rem);
    display: grid;
    grid-column: 1;
    gap: 0.375rem;
    padding-inline: 0.125rem;
    overflow: auto;
    scrollbar-gutter: stable;
  }
  .surface {
    display: grid;
    place-items: center;
    container-type: size;
    --preview-height: 100cqh;
  }
  .fixedStage {
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 0.25rem;
    --preview-height: max(3rem, 100cqh - 3rem);
  }
  @container (width < 42rem) {
    .with-sidebar {
      grid-template-columns: minmax(0, 1fr);
    }
    aside {
      grid-area: auto;
      contain: none;
      max-height: 40dvh;
    }
    .pickers > strong {
      display: none;
    }
    .pickers > :global(label) {
      font-size: 0.75rem;
    }
    .fixedStage {
      --preview-height: max(3rem, 100cqh - 6rem);
    }
  }
</style>
