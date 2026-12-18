<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    kind = 'stack',
    children,
  }: {
    kind?:
      | 'stack'
      | 'row'
      | 'actions'
      | 'grid'
      | 'filters'
      | 'between'
      | 'atlas-controls'
      | 'toolbar'
      | 'inset'
      | 'summary'
      | 'frame'
      | 'tight'
      | 'line'
      | 'split'
      | 'group'
      | 'comparison'
      | 'inspector'
      | 'details'
      | 'review'
      | 'selected'
      | 'item'
      | 'search'
      | 'center'
      | 'pair'
      | 'field-action'
      | 'options'
      | 'heading';
    children: Snippet;
  } = $props();
</script>

<div
  class={[
    'min-w-0',
    kind === 'inspector' &&
      'grid grid-cols-1 min-[1024px]:grid-cols-[minmax(0,1.45fr)_minmax(21rem,1fr)] items-start gap-4',
    kind === 'details' &&
      'grid grid-cols-1 min-[1000px]:grid-cols-[minmax(0,1.15fr)_minmax(18rem,1fr)_minmax(16rem,0.85fr)] items-center gap-5',
    kind === 'review' &&
      'flex flex-wrap items-center justify-between gap-2 bg-card border rounded-xl px-3 py-2',
    (kind === 'selected' || kind === 'item') &&
      'grid min-w-0 grid-cols-1 gap-2 border p-3 rounded-xl wrap-anywhere',
    kind === 'selected' && 'border-primary/70 bg-accent/50',
    kind === 'item' && 'bg-background/30',
    kind === 'search' && 'grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(9rem,0.4fr)] items-end',
    kind === 'field-action' && 'grid grid-cols-[minmax(0,1fr)_auto] gap-2 items-end',
    kind === 'pair' &&
      'grid grid-cols-1 min-[24rem]:grid-cols-[minmax(0,1fr)_auto] gap-2 items-center',
    kind === 'options' &&
      'grid grid-cols-1 min-[22rem]:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)] items-center gap-2',
    kind === 'heading' && 'grid gap-2.5 px-4 py-2',
    kind === 'atlas-controls' &&
      'grid grid-cols-1 gap-3 min-[28rem]:grid-cols-2 md:grid-cols-[minmax(12rem,1fr)_minmax(9rem,12.5rem)_minmax(9rem,12.5rem)_auto] max-md:[&>:first-child]:col-span-full max-md:[&>:last-child]:col-span-full',
    kind === 'toolbar' &&
      'grid grid-cols-1 gap-2.5 min-[23rem]:grid-cols-2 lg:grid-cols-[minmax(10rem,1fr)_minmax(8rem,0.36fr)_10rem_11rem_auto_12.5rem] max-lg:[&>:first-child]:col-span-full max-lg:[&>:last-child]:col-span-full',
    kind === 'inset' && 'grid gap-3.5 p-4 grid-cols-1',
    kind === 'summary' && 'grid gap-2 px-3.5 py-3.5 text-[13px]',
    kind === 'frame' && 'rounded-xl border bg-card overflow-hidden',
    kind === 'tight' && 'grid grid-cols-1 gap-0.5',
    kind === 'line' && 'flex items-center min-w-0 gap-1.5',
    kind === 'split' && 'flex flex-wrap justify-between items-baseline gap-x-1.5 gap-y-0.5',
    kind === 'group' && 'inline-flex items-center rounded-lg border bg-field p-0.5 gap-0.5',
    kind === 'comparison' &&
      'grid items-center gap-5 grid-cols-[minmax(11rem,0.9fr)_minmax(33rem,2.5fr)_minmax(11rem,0.8fr)] mx-auto max-w-6xl px-3 py-2 whitespace-normal',
    kind === 'center' && 'flex items-center justify-center gap-2 flex-wrap',
    kind === 'stack' && 'grid grid-cols-1 gap-4',
    kind === 'between' && 'flex flex-wrap items-center justify-between gap-3',
    kind === 'filters' &&
      'grid grid-cols-1 gap-3 min-[29rem]:grid-cols-2 md:grid-cols-3 lg:grid-cols-6',
    (kind === 'row' || kind === 'actions') && 'flex flex-wrap items-center gap-2.5',
    kind === 'actions' && 'ml-auto justify-end',
    kind === 'grid' && 'grid gap-5 md:grid-cols-2',
  ]}
>
  {@render children()}
</div>
