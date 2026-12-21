<script lang="ts">
  import { Button } from './ui/button';
  let {
    items,
    paired = false,
    compact = false,
  }: {
    items: { label: string; active: boolean; color?: string }[];
    paired?: boolean;
    compact?: boolean;
  } = $props();
  function dark(color: string) {
    if (!/^#[a-f\d]{6}$/i.test(color)) return false;
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
    return r! * 0.299 + g! * 0.587 + b! * 0.114 > 142;
  }
</script>

<div class={paired ? 'grid grid-cols-2 gap-1.5' : 'flex flex-wrap gap-1.5'}>
  {#each items as key (key.label)}
    <Button
      tabindex={-1}
      aria-disabled="true"
      aria-pressed={key.active}
      size={compact && key.label.length <= 2 ? 'icon-sm' : 'sm'}
      variant={key.active ? 'default' : 'secondary'}
      class={[
        'pointer-events-none transition-none',
        paired && 'w-full',
        !paired && key.label.length > 2 && 'px-2',
      ]}
      style={key.active && key.color
        ? 'background-color:' +
          key.color +
          ';color:' +
          (dark(key.color) ? 'var(--media-shade)' : 'var(--media-ink)')
        : undefined}
    >
      {key.label}
    </Button>
  {/each}
</div>
