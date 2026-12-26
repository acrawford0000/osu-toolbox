<script lang="ts">
  import { Select } from '@osu-toolbox/ui';
  let {
    mode = $bindable(''),
    order = $bindable(''),
    known,
  }: {
    mode: string;
    order: string;
    known: boolean;
  } = $props();
  const modes = [
    { value: '', label: 'All rulesets' },
    ...['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'].map((value) => ({ value, label: value })),
  ];
  const orders = [
    { value: '', label: 'Catalog order' },
    { value: 'newest', label: 'Newest earned' },
    { value: 'oldest', label: 'Oldest earned' },
  ];
</script>

<Select compact label="Ruleset" options={modes} bind:value={mode} />
<Select compact label="Sort medals" options={orders} disabled={!known} bind:value={order} />
