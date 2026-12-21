<script lang="ts">
  let {
    label,
    value = $bindable(),
    max = 1,
    min = 0,
    step = 0.01,
    sample,
    commitColor = false,
    showValue = true,
  }: {
    label: string;
    value: number | string;
    max?: number;
    min?: number;
    step?: number;
    sample?: () => Promise<string | undefined>;
    commitColor?: boolean;
    showValue?: boolean;
  } = $props();
  import { Button } from './ui/button';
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

<label class="grid min-w-0 gap-1.5 text-sm font-medium">
  <span class="flex flex-wrap items-center justify-between gap-2">
    <span class="min-w-0 truncate">{label}</span>
    {#if showValue}<span class="text-xs text-muted-foreground tabular-nums">
        {typeof value === 'string' ? value : Math.round(value * 100) + '%'}
      </span>{/if}
  </span>
  {#if typeof value === 'string'}
    <input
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
