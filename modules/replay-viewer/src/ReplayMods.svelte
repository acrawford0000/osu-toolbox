<script lang="ts">
  import { Badge, Button, Layout, LabelValue } from '@osu-toolbox/ui';
  import type { Player } from './player.svelte';
  import { modText } from './review';

  let { p }: { p: Player } = $props();
  const primary = $derived(p.replay ? modText(p.replay).split(' ') : []);
  const secondary = $derived(
    p.comparisonView === 'split' && p.visibleSecond ? modText(p.visibleSecond).split(' ') : [],
  );
  const mods = $derived([...new Set([...primary, ...secondary])]);
</script>

<Layout kind="line">
  <LabelValue size="small" tone="muted">Mods</LabelValue>
  <Layout kind="row">
    {#each mods as mod (mod)}
      {@const prefix =
        !secondary.length || (primary.includes(mod) && secondary.includes(mod))
          ? ''
          : primary.includes(mod)
            ? 'A · '
            : p.secondId + ' · '}
      {#if mod === 'HD' || mod === 'FL'}
        {@const label = mod === 'HD' ? 'Hidden' : 'Flashlight'}
        {@const active = mod === 'HD' ? p.showHidden : p.showFlashlight}
        <Button
          size="sm"
          variant={active ? 'default' : 'outline'}
          aria-pressed={active}
          aria-label={prefix + label + ' visuals'}
          title={(active ? 'Hide ' : 'Show ') + label + ' during playback'}
          onclick={() => {
            if (mod === 'HD') p.showHidden = !p.showHidden;
            else p.showFlashlight = !p.showFlashlight;
          }}
        >
          {prefix}{mod}{active ? '' : ' off'}
        </Button>
      {:else}
        <Badge variant="secondary">{prefix}{mod}</Badge>
      {/if}
    {/each}
  </Layout>
</Layout>
