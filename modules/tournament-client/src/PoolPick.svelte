<script lang="ts">
  import { Select, Note } from '@osu-toolbox/ui';
  import type { MapCard } from './studio';
  import { slots } from './pool';
  let { pool, onpick }: { pool: MapCard[]; onpick: (id: string, mode: string) => void } = $props();
  const available = $derived(slots(pool).filter((item) => item.card.beatmapId));
  function pick(value: string) {
    const card = available.find((x) => x.card.id === value)?.card;
    if (card?.beatmapId)
      onpick(String(card.beatmapId), card.rulesetId === undefined ? '' : String(card.rulesetId));
  }
</script>

{#if available.length}
  <Select
    label="Choose from mappool"
    options={[
      { value: '', label: 'Fill from a slot…' },
      ...available.map((p) => ({
        value: p.card.id,
        label: p.slot + ' · ' + p.card.title + ' · ' + p.card.state,
      })),
    ]}
    bind:value={() => '', pick}
  />
  <Note>Review the difficulty and game mode before sending. Your stream stays unchanged.</Note>
{/if}
