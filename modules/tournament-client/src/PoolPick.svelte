<script lang="ts">
  import { Select, Note } from '@osu-toolbox/ui';
  import { groups, type MapCard } from './studio';
  import { slots } from './pool';
  let { pool, onpick }: { pool: MapCard[]; onpick: (id: string, mode: string) => void } = $props();
  const available = $derived(slots(pool).filter((item) => item.card.beatmapId));
  // Assign slots in pool order before grouping. Two entries can share an ID
  // and still have different rulesets or draft states.
  const choices = $derived(
    groups
      .map((label) => ({
        label,
        options: available
          .filter(({ card }) => card.group === label)
          .map(({ slot, card }) => ({
            value: card.id,
            label: slot + ' · ' + card.title + ' · ' + card.state,
          })),
      }))
      .filter((group) => group.options.length),
  );
  function pick(value: string) {
    const card = available.find((x) => x.card.id === value)?.card;
    if (card?.beatmapId)
      onpick(String(card.beatmapId), card.rulesetId === undefined ? '' : String(card.rulesetId));
  }
</script>

{#if available.length}
  <Select
    label="Choose from mappool"
    groups={[
      { label: 'Mappool', options: [{ value: '', label: 'Fill from a slot…' }] },
      ...choices,
    ]}
    bind:value={() => '', pick}
  />
  <Note>Review the difficulty and game mode before sending. Your stream stays unchanged.</Note>
{/if}
