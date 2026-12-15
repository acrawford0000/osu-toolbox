<script lang="ts">
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    ref = $bindable(null),
    class: className,
    children,
    ...restProps
  }: WithElementRef<HTMLAttributes<HTMLTableRowElement>> = $props();
</script>

<tr
  bind:this={ref}
  data-slot="table-row"
  class={cn(
    'hover:bg-muted/50 data-[state=selected]:bg-accent data-[state=selected]:shadow-[inset_3px_0_var(--primary)] data-[state=detail]:bg-sidebar border-b transition-colors has-aria-expanded:bg-muted/50',
    className,
  )}
  {...restProps}
>
  {@render children?.()}
</tr>
