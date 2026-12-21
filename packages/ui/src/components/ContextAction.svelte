<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';
  import { Button } from './ui/button';
  let {
    label,
    action,
    children,
    scope,
  }: { scope?: string; label: string; action?: () => void; children: Snippet } = $props();
  let point = $state<{ x: number; y: number }>();
  let menu = $state<HTMLDivElement>();
  let back: HTMLElement | undefined;
  async function show(event: MouseEvent | KeyboardEvent) {
    if (!action) return;
    event.preventDefault();
    back = event.target instanceof HTMLElement ? event.target : undefined;
    const rect = back?.getBoundingClientRect();
    const x = event instanceof MouseEvent && event.clientX ? event.clientX : (rect?.left ?? 0);
    const y = event instanceof MouseEvent && event.clientY ? event.clientY : (rect?.bottom ?? 0);
    point = {
      x: Math.max(4, Math.min(x, innerWidth - 196)),
      y: Math.max(4, Math.min(y, innerHeight - 94)),
    };
    await tick();
    menu?.querySelector('button')?.focus();
  }
  function close() {
    if (point) {
      point = undefined;
      back?.focus({ preventScroll: true });
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (!menu?.contains(e.target as Node)) point = undefined;
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') close();
  }}
  onscroll={() => (point = undefined)}
/>
{#if action}
  <div
    class="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-1 rounded-lg"
    class:bg-accent={!!point}
  >
    <div
      role="presentation"
      class="min-w-0"
      oncontextmenu={show}
      onkeydown={(e) => {
        if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) void show(e);
      }}
    >
      {@render children()}
    </div>
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label={'More actions for ' + (scope ?? label)}
      aria-expanded={!!point}
      onclick={show}
    >
      •••
    </Button>
  </div>
  {#if point}<div
      bind:this={menu}
      class="fixed z-50 rounded-lg p-1 bg-popover shadow-lg border text-popover-foreground"
      style:left={point.x + 'px'}
      style:top={point.y + 'px'}
      onfocusout={() => (point = undefined)}
    >
      {#if scope}<p class="max-w-44 truncate px-3 py-1 text-xs text-muted-foreground">
          {scope}
        </p>{/if}
      <Button
        variant="ghost"
        onclick={() => {
          close();
          action?.();
        }}
      >
        {label}
      </Button>
    </div>{/if}
{:else}{@render children()}{/if}
