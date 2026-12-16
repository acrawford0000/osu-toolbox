<script lang="ts">
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLThAttributes } from 'svelte/elements';

  let {
    ref = $bindable(null),
    class: className,
    children,
    pinned = false,
    ...restProps
  }: WithElementRef<HTMLThAttributes> & { pinned?: boolean } = $props();
</script>

<th
  bind:this={ref}
  data-slot="table-head"
  class={cn(
    'text-foreground h-10 px-2 text-left align-middle font-medium whitespace-nowrap [&:has([role=checkbox])]:pr-0',
    pinned &&
      'sticky left-0 z-10 bg-card min-w-30 max-w-36 sm:max-w-60 sm:min-w-44 whitespace-normal wrap-anywhere',
    className,
  )}
  {...restProps}
>
  {@render children?.()}
</th>
