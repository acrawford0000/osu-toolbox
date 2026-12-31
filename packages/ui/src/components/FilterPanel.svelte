<script lang="ts">
  import type { Snippet } from 'svelte';
  import { on } from 'svelte/events';
  import { Button, type ButtonVariant, type ButtonSize } from './ui/button';
  import Icon from './Icon.svelte';

  let {
    toolbar,
    children,
    open = $bindable(false),
    label = 'Filters',
    expandedLabel = label,
    active = false,
    variant = 'outline',
    size = 'default',
    onopen,
  }: {
    toolbar: Snippet<[toggle: Snippet]>;
    children: Snippet<[close: () => void]>;
    open?: boolean;
    label?: string;
    expandedLabel?: string;
    active?: boolean;
    variant?: ButtonVariant;
    size?: ButtonSize;
    onopen?: () => void;
  } = $props();
  const id = $props.id();
  let trigger = $state<HTMLButtonElement | HTMLAnchorElement | null>(null);

  function close() {
    open = false;
    trigger?.focus();
  }

  function escape(node: HTMLElement) {
    return on(node, 'keydown', (event) => {
      if (event.key !== 'Escape' || !open || event.defaultPrevented || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      close();
    });
  }
</script>

{#snippet toggle()}
  <Button
    bind:ref={trigger}
    {size}
    variant={open ? 'secondary' : variant}
    aria-expanded={open}
    aria-describedby={active ? id + '-status' : undefined}
    aria-controls={open ? id : undefined}
    onclick={() => {
      open = !open;
      if (open) onopen?.();
    }}
  >
    <Icon name="SlidersHorizontal" />{open ? expandedLabel : label}
    {#if active && !open}<Icon name="CircleDot" />{/if}
    {#if active}<span hidden id={id + '-status'}>Filters applied</span>{/if}
  </Button>
{/snippet}

<div class="@container grid min-w-0 grid-cols-1 gap-3" {@attach escape}>
  {@render toolbar(toggle)}
  {#if open}
    <section
      {id}
      aria-label={label}
      class="grid min-w-0 grid-cols-1 gap-3 rounded-xl border bg-card p-4"
    >
      {@render children(close)}
    </section>
  {/if}
</div>
