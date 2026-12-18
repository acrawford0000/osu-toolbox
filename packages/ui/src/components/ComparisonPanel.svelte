<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    label,
    controls,
    summary,
    pagination,
    children,
    pageKey,
    busy = false,
    stickyPager = true,
  }: {
    label: string;
    controls?: Snippet;
    summary?: Snippet;
    pagination?: Snippet;
    children: Snippet;
    pageKey?: string | number;
    busy?: boolean;
    stickyPager?: boolean;
  } = $props();

  // Move just the results on a new page. Keep the filter and pager controls mounted.
  function startPage(_key: typeof pageKey) {
    return (region: HTMLElement) => region.scrollTo(0, 0);
  }
</script>

<!-- Reserve room for the app heading and, on smaller screens, the compact navigation bar. -->
<div
  class="@container/panel flex min-w-0 flex-col gap-3 md:max-h-[max(22rem,calc(100dvh-10rem))] min-[75rem]:max-h-[max(22rem,calc(100dvh-6.5rem))]"
>
  {#if controls}
    <div
      class="grid shrink-0 grid-cols-1 items-end gap-2.5 @[19rem]/panel:grid-cols-2 @[48rem]/panel:grid-cols-[minmax(0,1.8fr)_repeat(2,minmax(0,1fr))_10rem] @max-[48rem]/panel:[&>:first-child]:col-span-full @max-[48rem]/panel:[&>:last-child]:col-span-full"
    >
      {@render controls()}
    </div>
  {/if}
  {#if summary}
    <div class="min-w-0 shrink-0 wrap-anywhere">
      {@render summary()}
    </div>
  {/if}
  <div class="flex min-h-0 min-w-0 flex-col gap-3">
    <section
      aria-label={label}
      aria-busy={busy}
      {@attach startPage(pageKey)}
      class="grid min-w-0 grid-cols-1 content-start gap-2.5 overflow-y-auto max-md:max-h-[65dvh] md:min-h-36 md:overscroll-contain [scrollbar-width:thin]"
    >
      {@render children()}
    </section>
    {#if pagination}
      <div
        class={[
          'bottom-0 z-10 shrink-0 bg-background max-md:py-2',
          stickyPager && 'md:[@media(min-height:28rem)]:sticky',
        ]}
      >
        {@render pagination()}
      </div>
    {/if}
  </div>
</div>
