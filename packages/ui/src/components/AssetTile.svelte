<script lang="ts">
  import type { Snippet } from 'svelte';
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
    frames,
    fps,
    play = false,
    compact = false,
    info,
    oninspect,
    preview,
  }: {
    label: string;
    detail?: string;
    src?: string;
    active?: boolean;
    large?: boolean;
    alternate?: boolean;
    kind?: 'sound' | 'hud' | 'image';
    onclick: () => void;
    frames?: string[];
    fps?: number;
    play?: boolean;
    compact?: boolean;
    info?: string;
    oninspect?: () => void;
    preview?: Snippet;
  } = $props();
  let visible = $state(false);
  let size = $state('');
  let index = $state(0);
  function observe(el: HTMLElement) {
    const io = new IntersectionObserver(([entry]) => {
      visible = !!entry?.isIntersecting;
    });
    io.observe(el);
    return () => io.disconnect();
  }
  $effect(() => {
    const count = frames?.length ?? 0;
    if (!visible || !play || count < 2) return;
    const rate = Math.min(120, fps || count);
    const start = performance.now();
    const tick = setInterval(
      () => {
        if (!document.hidden)
          index = Math.floor(((performance.now() - start) * rate) / 1000) % count;
      },
      Math.max(16, 1000 / rate),
    );
    return () => clearInterval(tick);
  });
  let tooltip = $derived([info ?? label, src ? size : '', detail].filter(Boolean).join(' · '));
</script>

<button
  {@attach observe}
  title={tooltip}
  oncontextmenu={oninspect
    ? (e) => {
        e.preventDefault();
        oninspect?.();
      }
    : undefined}
  onkeydown={(e) => {
    if (oninspect && (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) {
      e.preventDefault();
      oninspect();
    }
  }}
  class={[
    'min-w-0 grid overflow-hidden rounded-lg border bg-field text-left hover:border-primary aria-pressed:border-primary aria-pressed:bg-accent focus-visible:outline-ring',
    compact && 'grid-cols-[4rem_minmax(0,1fr)] items-center',
  ]}
  aria-pressed={active}
  aria-label={preview && large ? [label, detail].filter(Boolean).join(' · ') : undefined}
  {onclick}
>
  <span
    class={[
      'grid place-items-center overflow-hidden text-muted-foreground',
      large ? 'h-52' : compact ? 'h-14' : 'h-20',
      preview
        ? ['asset-preview', alternate ? 'asset-preview-light' : 'asset-preview-dark']
        : alternate
          ? 'bg-foreground'
          : 'bg-muted/40',
    ]}
  >
    {#if preview}{@render preview()}{:else if src}<img
        loading="lazy"
        alt=""
        class={[
          'max-w-full object-contain',
          large ? 'max-h-48' : compact ? 'max-h-12' : 'max-h-16',
        ]}
        src={play ? (frames?.[index] ?? src) : src}
        onload={(e) => {
          const el = e.currentTarget;
          if (el instanceof HTMLImageElement)
            size = el.naturalWidth + ' × ' + el.naturalHeight + ' px';
        }}
      />{:else}<Icon
        name={kind === 'sound' ? 'Volume2' : kind === 'hud' ? 'Layers' : 'Palette'}
        size={24}
      />{/if}
  </span>
  <span class="grid min-w-0 gap-0.5 px-2.5 py-2 text-sm font-medium">
    <span class="truncate" title={tooltip}>{label}</span>
    {#if detail}<span class="text-xs text-muted-foreground truncate" title={tooltip}>
        {detail}
      </span>{/if}
  </span>
</button>

<style>
  .asset-preview-light {
    color: var(--replay-stage);
    background: var(--replay-text);
  }
  .asset-preview-dark {
    color: var(--replay-text);
    background: var(--replay-stage);
  }
  .asset-preview :global(canvas) {
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    object-fit: contain;
  }
  .asset-preview {
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
</style>
