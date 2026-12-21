<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title,
    pickers,
    children,
    controls,
    status,
    fixed = false,
    embedded = false,
  }: {
    title: string;
    pickers: Snippet;
    children: Snippet;
    controls: Snippet;
    status?: string;
    fixed?: boolean;
    embedded?: boolean;
  } = $props();
</script>

<div class="preview-window" class:embedded>
  <div class="pickers">
    <strong class="truncate text-sm" {title}>{title}</strong>
    {@render pickers()}
  </div>
  {#if status}<p role="status" class="truncate text-xs text-muted-foreground" title={status}>
      {status}
    </p>{/if}
  <div class="surface" class:fixedStage={fixed}>
    {@render children()}
  </div>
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
  .pickers > strong {
    max-width: 44%;
  }
  .surface {
    flex: 1 0 5rem;
    display: grid;
    place-items: center;
    container-type: size;
    --preview-height: 100cqh;
  }
  .fixedStage {
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 0.25rem;
    --preview-height: max(3rem, 100cqh - 3rem);
    flex-basis: 11rem;
  }
  @container (width < 42rem) {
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
