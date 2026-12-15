<script lang="ts">
  import type { Snippet } from 'svelte';
  let { kind = 'stack', children }: { kind?: 'stack' | 'row' | 'grid'; children: Snippet } =
    $props();
</script>

<div
  class={[
    'min-w-0',
    kind === 'stack' && 'grid gap-4',
    kind === 'row' && 'flex flex-wrap items-center gap-2.5',
    kind === 'grid' && 'grid gap-5 md:grid-cols-2',
  ]}
>
  {@render children()}
</div>
