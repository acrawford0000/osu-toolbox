<script lang="ts">
  let {
    label,
    value = $bindable(),
    max = 1,
    min = 0,
    step = 0.01,
    sample,
    commitColor = false,
    unit = 'percent',
    editable = true,
    compactColor = false,
    trend,
  }: {
    label: string;
    value: number | string;
    max?: number;
    min?: number;
    step?: number;
    sample?: () => Promise<string | undefined>;
    commitColor?: boolean;
    unit?: 'percent' | 'time' | 'frame';
    editable?: boolean;
    compactColor?: boolean;
    trend?: readonly (number | null)[];
  } = $props();
  const range = $derived.by(() => {
    if (!trend?.length) return;
    const numbers = trend.filter((n): n is number => n !== null && Number.isFinite(n));
    return numbers.length ? { low: Math.min(...numbers), high: Math.max(...numbers) } : undefined;
  });
  import RangeValue from './RangeValue.svelte';
  import { Button } from './ui/button';
  const id = $props.id();
  let sampling = $state(false);
  let error = $state('');
  type Dropper = new () => { open(): Promise<{ sRGBHex: string }> };
  const dropper = (window as Window & { EyeDropper?: Dropper }).EyeDropper;
  async function pick() {
    error = '';
    sampling = true;
    try {
      const color = dropper ? (await new dropper().open()).sRGBHex : await sample?.();
      if (color && /^#[0-9a-f]{6}$/i.test(color)) value = color;
    } catch (e) {
      if (!(e instanceof DOMException && e.name === 'AbortError'))
        error = 'Desktop sampler unavailable. Use the color swatch instead.';
    } finally {
      sampling = false;
    }
  }
</script>

{#if compactColor && typeof value === 'string'}
  <label class="flex min-w-0 items-center gap-2 text-sm font-medium" title={label}>
    <input
      type="color"
      aria-label={label}
      class="size-7 shrink-0 cursor-pointer rounded-md border border-input bg-field p-0.5"
      {value}
      oninput={(e) => {
        if (!commitColor) value = e.currentTarget.value;
      }}
      onchange={(e) => {
        if (commitColor) value = e.currentTarget.value;
      }}
    />
    <span class="truncate">{label}</span>
  </label>
{:else}
  <div class="grid min-w-0 gap-1.5 text-sm font-medium">
    <span class="flex flex-wrap items-center justify-between gap-2">
      <label for={id} class="min-w-0 truncate">{label}</label>
      {#if editable && typeof value === 'number'}
        <RangeValue {label} {unit} {value} {min} {max} {step} set={(n) => (value = n)} />
      {:else}<span class="text-xs text-muted-foreground tabular-nums">
          {typeof value === 'string' ? value : Math.round(value * 100) + '%'}
        </span>{/if}
    </span>
    {#if trend && range && typeof value === 'number'}
      <div aria-hidden="true" class="flex h-16 items-end gap-px rounded-md bg-field px-1">
        {#each trend as reading, i (i)}
          {@const selected = Math.round((value - min) / step) === i}
          {@const ratio =
            range.high === range.low
              ? 0.5
              : ((reading ?? range.low) - range.low) / (range.high - range.low)}
          <span class={['flex h-full min-w-0 flex-1 items-end', selected && 'bg-primary/20']}>
            {#if reading !== null}
              <span
                class={['w-full rounded-t-sm', selected ? 'bg-primary' : 'bg-muted-foreground/60']}
                style:height={5 + ratio * 92 + '%'}
              ></span>
            {/if}
          </span>
        {/each}
      </div>
    {/if}
    {#if typeof value === 'string'}
      <input
        {id}
        type="color"
        aria-label={label}
        class="h-9 w-full cursor-pointer rounded-lg border border-input bg-field p-1"
        {value}
        oninput={(e) => {
          if (!commitColor) value = e.currentTarget.value;
        }}
        onchange={(e) => {
          if (commitColor) value = e.currentTarget.value;
        }}
      />
    {:else}
      <input
        {id}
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
    {#if typeof value === 'string' && (dropper || sample)}
      <Button
        size="sm"
        variant="outline"
        disabled={sampling}
        aria-label={'Sample ' + label + ' from desktop'}
        onclick={pick}
      >
        {sampling ? 'Picking…' : 'Pick from desktop'}
      </Button>
      {#if error}<span role="status" class="text-sm text-destructive">{error}</span>{/if}
    {/if}
  </div>
{/if}
