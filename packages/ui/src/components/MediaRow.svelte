<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  import MediaCover from './MediaCover.svelte';
  let {
    leading,
    selected = false,
    compact = false,
    spacedMetrics = false,
    src,
    heading,
    byline,
    status,
    tag,
    open,
    metrics,
    actions,
    footer,
    children,
  }: {
    leading?: Snippet;
    selected?: boolean;
    compact?: boolean;
    spacedMetrics?: boolean | 'wide' | 'aligned' | 'scores';
    src?: string;
    heading: string;
    byline?: string;
    status?: string;
    tag?: string;
    open?: { label: string; onclick: () => void };
    metrics?: Snippet;
    actions?: Snippet;
    footer?: Snippet;
    children?: Snippet;
  } = $props();
  const aligned = $derived(compact && spacedMetrics === 'aligned');
  const scores = $derived(compact && spacedMetrics === 'scores');
</script>

<article
  class={[
    '@container min-w-0 rounded-[0.875rem] border bg-card text-card-foreground transition-colors focus-within:border-primary/70 hover:border-primary/60',
    scores && 'my-0.5',
    selected && 'border-primary/70 bg-accent',
  ]}
>
  <div
    class={[
      'grid min-w-0 items-center gap-x-3 gap-y-2.5',
      leading
        ? 'grid-cols-[minmax(0,1fr)_auto] p-2.5 @min-[38rem]:grid-cols-[minmax(0,1fr)_auto_auto]'
        : aligned
          ? 'grid-cols-1 p-3.5 @min-[42rem]:grid-cols-[minmax(0,1fr)_auto] @min-[60rem]:grid-cols-[minmax(0,1fr)_23rem_auto]'
          : compact
            ? 'grid-cols-1 px-3.5 py-3.5 @min-[34rem]:grid-cols-[minmax(0,1fr)_auto]'
            : 'grid-cols-[minmax(0,1fr)_auto] p-2.5',
      compact &&
        !leading &&
        !aligned &&
        (scores
          ? '@min-[72rem]:grid-cols-[minmax(0,1fr)_43rem_8.5rem]'
          : spacedMetrics === 'wide'
            ? '@min-[72rem]:grid-cols-[minmax(0,1fr)_auto_auto]'
            : '@min-[60rem]:grid-cols-[minmax(0,1fr)_auto_auto]'),
      !compact &&
        metrics &&
        '@min-[40rem]:grid-cols-[minmax(0,1fr)_auto_auto] @min-[44rem]:gap-x-5',
    ]}
  >
    <div
      class={[
        'relative flex min-w-0 items-center gap-3',
        leading && 'col-span-full @min-[38rem]:col-span-1',
        compact &&
          !leading &&
          (scores
            ? 'col-span-full @min-[34rem]:col-span-1'
            : spacedMetrics === 'wide'
              ? 'col-span-full @min-[72rem]:col-span-1'
              : 'col-span-full @min-[60rem]:col-span-1'),
        !compact && metrics && 'col-span-full @min-[40rem]:col-span-1',
      ]}
    >
      {@render leading?.()}
      <div
        class={[
          leading
            ? 'h-11 w-16 shrink-0'
            : compact
              ? 'h-[3.25rem] w-[4.5rem]'
              : 'h-14 w-[4.5rem] shrink-0 @min-[24rem]:h-[4.25rem] @min-[24rem]:w-[6.875rem]',
          !compact && metrics && '@min-[40rem]:h-20 @min-[40rem]:w-[7.75rem]',
        ]}
      >
        <MediaCover size="tile" {src} {heading} byline={byline ?? ''} />
      </div>
      <div class="grid min-w-0 flex-1 grid-cols-1 gap-1 text-xs leading-4">
        <div class="flex min-w-0 items-center gap-1.5">
          <strong
            class={[
              'min-w-0 truncate font-semibold tracking-tight',
              compact ? 'text-base' : metrics ? 'text-base @min-[40rem]:text-[17px]' : 'text-sm',
            ]}
            title={heading}
          >
            {heading}
          </strong>
          {#if tag}
            <span
              class="max-w-[40%] shrink-0 truncate rounded-md bg-secondary px-1.5 py-0.5 text-[11px] font-semibold leading-4 text-secondary-foreground"
              title={tag}
            >
              {tag}
            </span>
          {/if}
        </div>
        {#if byline || status}
          <span
            class={['text-muted-foreground', scores ? 'line-clamp-2 wrap-anywhere' : 'truncate']}
            title={status || byline}
            aria-live={status !== undefined ? 'polite' : undefined}
          >
            {status || byline}
          </span>
        {/if}
        {@render children?.()}
      </div>
      {#if open}
        <Button
          variant="ghost"
          aria-label={open.label}
          aria-haspopup="dialog"
          onclick={open.onclick}
          class="absolute -inset-1 h-auto w-auto rounded-lg p-0 hover:bg-transparent focus-visible:outline-2 focus-visible:outline-ring"
        />
      {/if}
    </div>
    {#if metrics}
      <div
        class={[
          'min-w-0 gap-x-2 gap-y-1 tabular-nums @min-[44rem]:gap-x-4',
          aligned ? 'grid auto-cols-fr grid-flow-col' : 'flex flex-wrap items-center',
          scores &&
            '@min-[34rem]:@max-[72rem]:row-start-2 @max-[72rem]:col-span-full @max-[72rem]:border-t @max-[72rem]:pt-3 @min-[43rem]:grid @min-[43rem]:grid-cols-[minmax(11rem,1fr)_minmax(15rem,1.16fr)_5rem_5.8rem] @min-[72rem]:grid-cols-[13rem_minmax(0,1fr)_5rem_5.8rem] @min-[43rem]:[&>div:nth-child(-n+2)]:border-r @min-[43rem]:[&>div:nth-child(-n+2)]:pr-2',
          spacedMetrics && !aligned && !scores && '@min-[70rem]:[&>div]:pr-3',
          compact &&
            !aligned &&
            !scores &&
            '@min-[70rem]:divide-x @min-[70rem]:[&>div]:min-w-[5.25rem]',
        ]}
      >
        {@render metrics()}
      </div>
    {/if}
    {#if actions}<div
        class={[
          'flex items-center justify-end',
          scores && '@min-[72rem]:[&>*]:w-full',
          aligned
            ? 'gap-2 @max-[22rem]:flex-col @max-[22rem]:items-stretch'
            : compact
              ? 'flex-wrap gap-2'
              : 'gap-1',
        ]}
      >
        {@render actions()}
      </div>{/if}
  </div>
  {#if footer}
    <div
      class="flex min-w-0 flex-wrap items-center justify-between gap-2 border-t bg-background/15 px-3 py-2.5"
    >
      {@render footer()}
    </div>
  {/if}
</article>
