<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    kind = 'stack',
    children,
  }: {
    kind?:
      | 'mixer'
      | 'editor'
      | 'editor-wide'
      | 'strip'
      | 'sticky-actions'
      | 'tiles'
      | 'scroll'
      | 'duo'
      | 'small-grid'
      | 'compact'
      | 'stack'
      | 'row'
      | 'actions'
      | 'grid'
      | 'filters'
      | 'list-row'
      | 'between'
      | 'atlas-controls'
      | 'toolbar'
      | 'filter-grid'
      | 'filter-limits'
      | 'filter-pair'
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
      | 'stackable-field-action'
      | 'field-action'
      | 'options'
      | 'heading';
    children: Snippet;
  } = $props();
</script>

<div
  class={[
    'min-w-0',
    kind === 'mixer' &&
      'grid grid-cols-1 min-[1100px]:grid-cols-[minmax(20rem,1fr)_minmax(0,2fr)] gap-3 items-start',
    kind === 'editor' &&
      'grid grid-cols-1 min-[1240px]:grid-cols-[minmax(11rem,0.75fr)_minmax(26rem,3.6fr)_minmax(13rem,1fr)] gap-3 items-start max-[1239px]:[&>:nth-child(2)]:row-start-1',
    kind === 'editor-wide' &&
      'grid grid-cols-1 min-[1240px]:grid-cols-[minmax(11rem,0.75fr)_minmax(0,4.6fr)] gap-3 items-start max-[1239px]:[&>:nth-child(2)]:row-start-1',
    kind === 'list-row' &&
      'flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-b border-border px-2 py-1.5 wrap-anywhere transition-colors hover:bg-accent/50 focus-within:bg-accent/50',
    kind === 'sticky-actions' &&
      'sticky top-0 z-30 flex flex-wrap items-center justify-end gap-2 border-b bg-background py-2',
    kind === 'strip' && 'flex flex-wrap gap-2 rounded-xl bg-card border items-center px-3 py-2',
    kind === 'tiles' && 'grid gap-2 grid-cols-[repeat(auto-fill,minmax(min(9rem,100%),1fr))]',
    kind === 'scroll' &&
      'grid gap-1 max-h-[55dvh] overflow-y-auto overflow-x-hidden pr-1 content-start',
    kind === 'duo' && 'grid grid-cols-1 lg:grid-cols-2 gap-3',
    kind === 'small-grid' && 'grid grid-cols-2 gap-2 items-end',
    kind === 'compact' && 'grid gap-2 rounded-xl border p-3 bg-card content-start',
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
    (kind === 'pair' || kind === 'stackable-field-action') &&
      'grid grid-cols-1 min-[24rem]:grid-cols-[minmax(0,1fr)_auto] gap-2',
    kind === 'pair' && 'items-center',
    kind === 'stackable-field-action' && 'items-end',
    kind === 'options' &&
      'grid grid-cols-1 min-[22rem]:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)] items-center gap-2',
    kind === 'heading' && 'grid gap-2.5 px-4 py-2',
    kind === 'atlas-controls' &&
      'grid grid-cols-1 gap-3 min-[28rem]:grid-cols-2 md:grid-cols-[minmax(12rem,1fr)_minmax(9rem,12.5rem)_minmax(9rem,12.5rem)_auto] max-md:[&>:first-child]:col-span-full max-md:[&>:last-child]:col-span-full',
    kind === 'filter-limits' &&
      'grid grid-cols-1 @min-[36rem]:grid-cols-2 @min-[76rem]:grid-cols-4 gap-3 items-stretch',
    kind === 'filter-pair' &&
      'grid grid-cols-1 @min-[21rem]:grid-cols-2 items-end gap-2 rounded-lg border bg-background/30 p-2.5',
    kind === 'filter-grid' &&
      'grid grid-cols-[repeat(auto-fit,minmax(min(100%,10.25rem),1fr))] gap-3 items-start',
    kind === 'toolbar' &&
      'grid grid-cols-1 gap-2.5 @min-[21rem]:grid-cols-2 @min-[45rem]:grid-cols-[repeat(3,minmax(0,1fr))_auto_12.5rem] @min-[61rem]:grid-cols-[minmax(10rem,1fr)_minmax(8rem,0.36fr)_10rem_11rem_auto_12.5rem] @max-[61rem]:[&>:first-child]:col-span-full @max-[45rem]:[&>:last-child]:col-span-full',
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
