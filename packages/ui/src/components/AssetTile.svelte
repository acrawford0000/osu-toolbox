<script lang="ts">
  import Icon from './Icon.svelte';
  let {
    label,
    detail,
    src,
    active = false,
    large = false,
    alternate = false,
    kind = 'image',
    onclick,
  }: {
    label: string;
    detail?: string;
    src?: string;
    active?: boolean;
    large?: boolean;
    alternate?: boolean;
    kind?: 'sound' | 'hud' | 'image';
    onclick: () => void;
  } = $props();
</script>

<button
  class="min-w-0 grid overflow-hidden rounded-lg border bg-field text-left hover:border-primary aria-pressed:border-primary aria-pressed:bg-accent focus-visible:outline-ring"
  aria-pressed={active}
  {onclick}
>
  <span
    class={[
      'grid place-items-center overflow-hidden text-muted-foreground',
      large ? 'h-52' : 'h-20',
      alternate ? 'bg-foreground' : 'bg-muted/40',
    ]}
  >
    {#if src}<img
        loading="lazy"
        alt=""
        class={['max-w-full object-contain', large ? 'max-h-48' : 'max-h-16']}
        {src}
      />{:else}<Icon
        name={kind === 'sound' ? 'Volume2' : kind === 'hud' ? 'Layers' : 'Palette'}
        size={24}
      />{/if}
  </span>
  <span class="grid min-w-0 gap-0.5 px-2.5 py-2 text-sm font-medium">
    <span class="truncate" title={label}>{label}</span>
    {#if detail}<span class="text-xs text-muted-foreground truncate" title={detail}>
        {detail}
      </span>{/if}
  </span>
</button>
