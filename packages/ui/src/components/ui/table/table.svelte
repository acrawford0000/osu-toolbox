<script lang="ts">
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLTableAttributes } from 'svelte/elements';

  let viewportWidth = $state(0);
  let tableWidth = $state(0);

  let {
    ref = $bindable(null),
    class: className,
    children,
    ...restProps
  }: WithElementRef<HTMLTableAttributes> = $props();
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
    class={cn('w-full caption-bottom text-sm', className)}
    {...restProps}
  >
    {@render children?.()}
  </table>
</div>
