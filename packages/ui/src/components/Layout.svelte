<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    kind = 'stack',
    children,
  }: { kind?: 'stack' | 'row' | 'grid' | 'filters' | 'between'; children: Snippet } = $props();
</script>

<div
  class={[
    'min-w-0',
    kind === 'stack' && 'grid grid-cols-1 gap-4',
    kind === 'between' && 'flex flex-wrap items-center justify-between gap-3',
    kind === 'filters' &&
      'grid grid-cols-1 gap-3 min-[29rem]:grid-cols-2 md:grid-cols-3 lg:grid-cols-6',
    kind === 'row' && 'flex flex-wrap items-center gap-2.5',
    kind === 'grid' && 'grid gap-5 md:grid-cols-2',
  ]}
>
  {@render children()}
</div>
