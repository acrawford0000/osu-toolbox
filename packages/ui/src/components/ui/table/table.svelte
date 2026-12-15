<script lang="ts">
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLTableAttributes } from 'svelte/elements';

  let viewportWidth = $state(0);
  let tableWidth = $state(0);

  let {
    ref = $bindable(null),
    class: className,
    children,
    density = 'normal',
    ...restProps
  }: WithElementRef<HTMLTableAttributes> & { density?: 'normal' | 'compact' | 'dense' } = $props();
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users must be able to scroll an overflowing table.) -->
<div
  bind:clientWidth={viewportWidth}
  data-slot="table-container"
  role="region"
  aria-label={restProps['aria-label'] ?? 'Table'}
  tabindex={tableWidth > viewportWidth ? 0 : undefined}
  class="relative w-full overflow-x-auto"
>
  <table
    bind:offsetWidth={tableWidth}
    bind:this={ref}
    data-slot="table"
    class={cn(
      'w-full caption-bottom text-sm',
      density === 'compact' &&
        'text-[13px] [&>tbody>tr>td]:py-1 [&>tbody>tr>td]:px-2 [&>thead>tr>th]:text-xs',
      density === 'dense' &&
        'text-xs [&>tbody>tr>td]:p-1.5 [&>thead>tr>th]:px-1.5 [&>thead>tr>th]:h-7',
      className,
    )}
    {...restProps}
  >
    {@render children?.()}
  </table>
</div>
