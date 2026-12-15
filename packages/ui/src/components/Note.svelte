<script lang="ts">
  import type { Snippet } from 'svelte';
  let { children, live = false }: { children: Snippet; live?: boolean } = $props();
</script>

<p class="text-sm leading-relaxed text-muted-foreground" role={live ? 'status' : undefined}>
  {@render children()}
</p>
