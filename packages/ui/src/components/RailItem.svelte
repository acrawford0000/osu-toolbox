<script lang="ts" module>
  import { createContext } from 'svelte';

  export const [getCloseDrawer, setCloseDrawer, hasCloseDrawer] = createContext<() => void>();
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    icon,
    current = false,
    onclick,
    count,
    children,
  }: {
    icon: IconName;
    current?: boolean;
    onclick: () => void;
    count?: string;
    children: Snippet;
  } = $props();
  const closeDrawer = hasCloseDrawer() ? getCloseDrawer() : undefined;
</script>

<Button
  variant="ghost"
  data-rail-item=""
  aria-current={current ? 'page' : undefined}
  class="h-auto min-h-10.5 w-full justify-start gap-2.5 whitespace-normal px-3 py-2 text-left tracking-tight aria-[current]:bg-sidebar-accent aria-[current]:font-semibold aria-[current]:text-sidebar-accent-foreground"
  onclick={() => {
    closeDrawer?.();
    onclick();
  }}
>
  <span class={!current ? 'text-muted-foreground' : undefined}><Icon name={icon} /></span>
  <span class="min-w-0 wrap-anywhere">{@render children()}</span>
  {#if count}
    <span class={['ml-auto text-xs tabular-nums', !current && 'text-muted-foreground']}>
      {count}
    </span>
  {/if}
</Button>
