<script lang="ts">
  import { Icon } from '@osu-toolbox/ui';
  let {
    label,
    draw,
    compact = false,
  }: {
    label: string;
    draw?: (canvas: HTMLCanvasElement) => boolean;
    compact?: boolean;
  } = $props();
  let empty = $state(false);
  function render(canvas: HTMLCanvasElement) {
    try {
      empty = !draw?.(canvas);
    } catch {
      empty = true;
    }
  }
</script>

<canvas
  {@attach render}
  aria-label={compact ? undefined : label + ' preview'}
  aria-hidden={compact}
  width={compact ? 128 : 1100}
  height={compact ? 104 : 270}
  hidden={empty}
></canvas>
{#if empty}
  {#if compact}<Icon name="Layers" />{:else}<span>
      {draw ? 'No visible artwork at this position.' : 'Loading preview…'}
    </span>{/if}
{/if}
