<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    children,
    tone = 'normal',
    size = 'normal',
    truncate = false,
    title,
  }: {
    children: Snippet;
    tone?: 'normal' | 'muted' | 'accent' | 'positive' | 'negative';
    size?: 'normal' | 'small' | 'large' | 'headline' | 'tiny';
    truncate?: boolean;
    title?: string;
  } = $props();
</script>

<span
  {title}
  class={[
    'tabular-nums',
    truncate ? 'block truncate min-w-0 max-w-48' : 'wrap-anywhere',
    tone === 'muted' && 'text-muted-foreground',
    tone === 'accent' && 'text-primary font-semibold',
    tone === 'positive' && 'text-success font-medium',
    tone === 'negative' && 'text-destructive font-medium',
    size === 'headline' && 'text-[25px] leading-7 tracking-tight font-semibold',
    size === 'large' && 'text-[17px] font-semibold tracking-tight',
    size === 'small' && 'text-[13px] leading-5',
    size === 'tiny' && 'text-xs',
  ]}
>
  {@render children()}
</span>
