<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    children,
    detail,
    bar,
    pagination,
    label = 'Details',
  }: {
    children: Snippet;
    detail?: Snippet;
    bar?: Snippet;
    pagination?: Snippet;
    label?: string;
  } = $props();
</script>

<div
  class={[
    'min-w-0 grid items-start gap-4',
    detail ? 'min-[60rem]:grid-cols-[minmax(0,1fr)_clamp(328px,26vw,392px)]' : 'grid-cols-1',
  ]}
>
  <div class="min-w-0 grid grid-cols-1 gap-3">
    <div
      class={[
        'grid grid-cols-1 gap-3.5 sm:grid-cols-2',
        detail
          ? 'min-[91.875rem]:grid-cols-3'
          : 'min-[58.125rem]:grid-cols-3 min-[82rem]:grid-cols-4',
      ]}
    >
      {@render children()}
    </div>
    {@render pagination?.()}
  </div>
  {#if detail}
    <aside
      aria-label={label}
      tabindex="-1"
      data-slot="inspector"
      class="focus-visible:outline-ring min-w-0 max-[60rem]:row-start-1 overflow-hidden rounded-xl border bg-sidebar text-sidebar-foreground min-[60rem]:sticky min-[60rem]:top-3"
    >
      {@render detail()}
    </aside>
  {/if}
</div>
{#if bar}<aside
    aria-label={label}
    data-slot="selection-bar"
    class="rounded-xl bg-sidebar text-sidebar-foreground border p-4 lg:px-5 lg:py-5"
  >
    {@render bar()}
  </aside>{/if}
