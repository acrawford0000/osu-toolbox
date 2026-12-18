<script lang="ts">
  import type { Snippet } from 'svelte';
  let { children }: { children: Snippet } = $props();
</script>

<div
  class="flex min-h-[calc(100dvh-10rem)] min-w-0 flex-col gap-3 min-[75rem]:min-h-[calc(100dvh-6.25rem)]"
>
  {@render children()}
</div>
