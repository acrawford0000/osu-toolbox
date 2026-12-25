<script lang="ts">
  let {
    label,
    value,
    set,
    min = 0,
    max = 1,
    step = 0.01,
    unit = 'percent',
    disabled = false,
  }: {
    label: string;
    value: number;
    set: (next: number) => void;
    min?: number;
    max?: number;
    step?: number;
    unit?: 'percent' | 'time' | 'seconds' | 'frame';
    disabled?: boolean;
  } = $props();

  const percent = $derived(unit === 'percent');
  const clock = $derived(unit === 'time' || unit === 'seconds');
  const factor = $derived(percent ? 100 : 1);
  const scale = (n: number) => Number((n * factor).toFixed(4));
  function format(ms: number) {
    const n = Math.max(0, unit === 'seconds' ? Math.floor(ms) : Math.round(ms));
    return (
      String(Math.floor(n / 60000)).padStart(2, '0') +
      ':' +
      String(Math.floor(n / 1000) % 60).padStart(2, '0') +
      (unit === 'seconds' ? '' : '.' + String(n % 1000).padStart(3, '0'))
    );
  }
  const text = $derived(clock ? format(value) : String(scale(value)));
  // Keep a draft while typing so clock ticks and asynchronous IPC replies cannot replace it.
  let draft = $state<string>();
  let original = 0;
  let edited = false;
  function read(input: HTMLInputElement) {
    if (!clock) return input.valueAsNumber / factor;
    const match = /^(?:(\d+):)?(\d+(?:[.,]\d{1,3})?)$/.exec(input.value.trim());
    if (!match) return NaN;
    const seconds = Number(match[2]!.replace(',', '.'));
    if (match[1] !== undefined && seconds >= 60) return NaN;
    return (Number(match[1] ?? 0) * 60 + seconds) * 1000;
  }
  function update(n: number) {
    const next = min + Math.round((n - min) / step) * step;
    const bounded = Math.max(min, Math.min(max, Number(next.toFixed(8))));
    if (bounded !== value) set(bounded);
  }
</script>

<span class="inline-flex shrink-0 items-center gap-0.5 text-xs tabular-nums">
  <input
    type={clock ? 'text' : 'number'}
    aria-label={label + (clock ? ' time' : percent ? ' percentage' : ' number')}
    title={unit === 'seconds'
      ? 'Type minutes:seconds or seconds'
      : clock
        ? 'Type minutes:seconds.milliseconds or seconds'
        : label}
    class={[
      'h-7 min-w-0 rounded-md border border-input bg-field px-1 text-center text-foreground focus-visible:outline-2 focus-visible:outline-ring',
      unit === 'seconds' ? 'w-[8ch]' : clock ? 'w-[11ch]' : 'w-[6.5ch]',
    ]}
    min={clock ? undefined : scale(min)}
    max={clock ? undefined : scale(max)}
    step={clock ? undefined : scale(step)}
    value={draft ?? text}
    {disabled}
    onfocus={(e) => {
      original = value;
      edited = false;
      draft = text;
      e.currentTarget.select();
    }}
    oninput={(e) => {
      edited = true;
      draft = e.currentTarget.value;
      const n = read(e.currentTarget);
      if (percent && n >= min && n <= max) update(n);
    }}
    onkeydown={(e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (edited && percent) set(original);
        edited = false;
        e.currentTarget.blur();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        e.currentTarget.blur();
      }
    }}
    onblur={(e) => {
      const n = read(e.currentTarget);
      if (edited && Number.isFinite(n)) update(n);
      draft = undefined;
      edited = false;
      e.currentTarget.value = text;
    }}
  />{#if percent}%{/if}
</span>

<style>
  input[type='number'] {
    appearance: textfield;
  }
  input::-webkit-inner-spin-button,
  input::-webkit-outer-spin-button {
    appearance: none;
    margin: 0;
  }
</style>
