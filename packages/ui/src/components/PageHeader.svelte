<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, description, actions }: { title: string; description?: string; actions?: Snippet } =
    $props();
</script>

<div class="flex flex-wrap items-center justify-between gap-4">
  <div class="grid gap-1.5">
    <h1 class="text-3xl font-semibold tracking-tight">{title}</h1>
    {#if description}<p class="text-muted-foreground text-sm leading-relaxed">{description}</p>{/if}
  </div>
  {@render actions?.()}
</div>
