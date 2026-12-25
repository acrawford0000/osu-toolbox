<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    label,
    heading,
    children,
    footer,
    sideLabel,
    sideHeading,
    side,
    sideFooter,
    resetKey,
    inset = false,
    compact = false,
  }: {
    label: string;
    heading: Snippet;
    children: Snippet;
    footer?: Snippet;
    sideLabel: string;
    sideHeading: Snippet;
    side: Snippet;
    sideFooter?: Snippet;
    resetKey?: string;
    inset?: boolean;
    compact?: boolean;
  } = $props();
</script>

<div class="@container grid min-w-0 grid-cols-1 gap-5">
  <div
    class={[
      'grid min-w-0 grid-cols-1 gap-5 @min-[56rem]:grid-cols-[minmax(0,1.74fr)_minmax(21rem,1fr)]',
      inset
        ? '@min-[56rem]:h-[max(30rem,calc(100dvh-16rem))]'
        : !compact && '@min-[56rem]:h-[max(32rem,calc(100dvh-6.5rem))]',
    ]}
  >
    {#snippet column(name: string, title: Snippet, rows: Snippet, bar?: Snippet, key?: string)}
      <section
        aria-label={name}
        class="grid min-h-0 min-w-0 grid-cols-1 grid-rows-[auto_minmax(0,1fr)_auto] gap-3"
      >
        <div class="flex min-h-10 min-w-0 flex-wrap items-center justify-between gap-2.5">
          {@render title()}
        </div>
        {#key key}
          <div
            class="grid min-h-0 min-w-0 auto-rows-max grid-cols-1 content-start gap-2.5 overflow-y-auto @min-[56rem]:overscroll-contain rounded-xl [scrollbar-width:thin] max-h-[65dvh] @min-[56rem]:max-h-none"
          >
            {@render rows()}
          </div>
        {/key}
        {#if bar}
          <div class="grid min-h-8 min-w-0 grid-cols-1 content-center">{@render bar()}</div>
        {/if}
      </section>
    {/snippet}
    {@render column(label, heading, children, footer, resetKey)}
    {@render column(sideLabel, sideHeading, side, sideFooter)}
  </div>
</div>
