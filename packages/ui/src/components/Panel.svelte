<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';
  let {
    title,
    compact = false,
    joined = false,
    icon,
    children,
    action,
  }: {
    compact?: boolean;
    joined?: boolean;
    title: string;
    icon?: IconName;
    children: Snippet;
    action?: Snippet;
  } = $props();
</script>

<section
  class={[
    'flex min-w-0 flex-col',
    joined ? 'not-first:border-t' : 'rounded-xl border bg-card',
    compact ? 'gap-2 p-3 sm:px-5' : 'gap-5 p-5 sm:p-6',
  ]}
>
  <div class="flex flex-wrap items-center justify-between gap-3">
    <h2 class="flex items-center gap-2.5 text-base font-semibold tracking-tight">
      {#if icon}<span class="text-primary"><Icon name={icon} size={18} /></span>{/if}
      {title}
    </h2>
    {@render action?.()}
  </div>
  {@render children()}
</section>
