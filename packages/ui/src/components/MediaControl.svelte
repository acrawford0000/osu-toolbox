<script lang="ts">
  let {
    label,
    value = $bindable(),
    max = 1,
    min = 0,
    step = 0.01,
  }: {
    label: string;
    value: number | string;
    max?: number;
    min?: number;
    step?: number;
  } = $props();
</script>

<label class="grid min-w-0 gap-1.5 text-sm font-medium">
  <span class="flex flex-wrap items-center justify-between gap-2">
    <span class="min-w-0 truncate">{label}</span>
    <span class="text-xs text-muted-foreground tabular-nums">
      {typeof value === 'string' ? value : Math.round(value * 100) + '%'}
    </span>
  </span>
  {#if typeof value === 'string'}
    <input
      type="color"
      aria-label={label}
      class="h-9 w-full cursor-pointer rounded-lg border border-input bg-field p-1"
      {value}
      oninput={(e) => (value = e.currentTarget.value)}
    />
  {:else}
    <input
      type="range"
      aria-label={label}
      class="w-full cursor-pointer accent-primary"
      {min}
      {max}
      {step}
      {value}
      oninput={(e) => (value = e.currentTarget.valueAsNumber)}
    />
  {/if}
</label>
