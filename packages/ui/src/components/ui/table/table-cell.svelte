<script lang="ts">
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLTdAttributes } from 'svelte/elements';

  let {
    ref = $bindable(null),
    class: className,
    wrap = false,
    numeric = false,
    children,
    ...restProps
  }: WithElementRef<HTMLTdAttributes> & { wrap?: boolean; numeric?: boolean } = $props();
</script>

<td
  bind:this={ref}
  data-slot="table-cell"
  class={cn(
    'p-2 align-middle whitespace-nowrap [&:has([role=checkbox])]:pr-0',
    wrap && 'min-w-32 max-w-80 whitespace-normal wrap-anywhere',
    numeric && 'tabular-nums',
    className,
  )}
  {...restProps}
>
  {@render children?.()}
</td>
