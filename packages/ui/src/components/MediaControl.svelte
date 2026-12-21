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
    editable = false,
    compactColor = false,
  }: {
    label: string;
    value: number | string;
    max?: number;
    min?: number;
    step?: number;
    sample?: () => Promise<string | undefined>;
    commitColor?: boolean;
    showValue?: boolean;
    editable?: boolean;
    compactColor?: boolean;
  } = $props();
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
        <span class="flex items-center gap-1 text-xs tabular-nums">
          <input
            type="number"
            aria-label={label + ' percentage'}
            class="h-8 w-17 rounded-md border border-input bg-field px-1.5 text-right text-sm"
            min={Math.round(min * 100)}
            max={Math.round(max * 100)}
            step={Math.round(step * 100) || 1}
            value={Math.round(value * 100)}
            oninput={(e) => {
              const n = e.currentTarget.valueAsNumber / 100;
              if (Number.isFinite(n) && n >= min && n <= max) value = n;
            }}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                e.currentTarget.blur();
              }
            }}
            onblur={(e) => {
              const n = e.currentTarget.valueAsNumber;
              if (Number.isFinite(n)) value = Math.max(min, Math.min(max, Math.round(n) / 100));
              e.currentTarget.value = String(Math.round(Number(value) * 100));
            }}
          />%
        </span>
      {:else if showValue}<span class="text-xs text-muted-foreground tabular-nums">
          {typeof value === 'string' ? value : Math.round(value * 100) + '%'}
        </span>{/if}
    </span>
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
