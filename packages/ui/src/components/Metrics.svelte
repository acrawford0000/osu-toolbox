<script lang="ts">
  let { items }: { items: ReadonlyArray<{ label: string; value: string; note?: string }> } =
    $props();
</script>

<dl
  class="grid grid-cols-1 min-[20rem]:grid-cols-2 gap-px overflow-hidden rounded-xl border bg-border md:grid-cols-4"
>
  {#each items as item (item.label)}
    <div class="flex flex-col gap-1 bg-card px-4 py-3 sm:px-5">
      <dt class="text-sm text-muted-foreground">{item.label}</dt>
      <dd class="text-2xl font-semibold tracking-tight tabular-nums wrap-anywhere">{item.value}</dd>
      {#if item.note}<dd class="text-xs text-muted-foreground">{item.note}</dd>{/if}
    </div>
  {/each}
</dl>
