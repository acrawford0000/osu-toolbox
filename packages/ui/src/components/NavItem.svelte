<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';
  let {
    current,
    icon,
    href,
    children,
  }: { current: boolean; icon: IconName; href: string; children: Snippet } = $props();
</script>

<a
  {href}
  aria-current={current ? 'page' : undefined}
  class="inline-flex items-center gap-2 whitespace-nowrap border-b-2 border-transparent py-3 font-medium text-muted-foreground hover:text-foreground aria-[current]:border-primary aria-[current]:text-primary focus-visible:outline-offset-[-3px]"
>
  <span class="hidden sm:inline"><Icon name={icon} /></span>{@render children()}
</a>
