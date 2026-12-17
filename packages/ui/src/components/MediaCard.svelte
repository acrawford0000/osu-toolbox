<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  let {
    label,
    selected = false,
    onclick,
    children,
    footer,
    id,
    compact = false,
    disabled = false,
  }: {
    label: string;
    selected?: boolean;
    onclick: () => void;
    children: Snippet;
    footer?: Snippet;
    id?: string;
    compact?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<article
  class={[
    'flex flex-col overflow-hidden rounded-xl border bg-card text-card-foreground transition-colors hover:border-primary/70',
    selected && 'border-primary ring-1 ring-primary',
  ]}
>
  <div class="relative grow">
    {@render children()}
    <Button
      {id}
      {disabled}
      variant="ghost"
      aria-label={label}
      aria-pressed={selected}
      {onclick}
      class="absolute inset-0 size-full rounded-none hover:bg-transparent focus-visible:-outline-offset-4"
    />
  </div>
  {#if footer}<div
      class={[
        'border-t px-3.5 flex items-center justify-between gap-1.5 text-xs',
        compact ? 'py-2.5' : 'py-3',
      ]}
    >
      {@render footer()}
    </div>{/if}
</article>
