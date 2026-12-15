<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, children }: { label: string; children: Snippet } = $props();
  const id = $props.id();
</script>

<div role="group" aria-labelledby={id} class="grid min-w-0 grid-cols-1 gap-0.75">
  <span
    {id}
    class="mb-1.5 px-3 text-[11px] leading-4 font-semibold uppercase tracking-widest text-muted-foreground"
  >
    {label}
  </span>
  {@render children()}
</div>
