<script lang="ts">
  import { Layout, Select } from '@osu-toolbox/ui';
  let {
    player = '',
    order = $bindable(),
    layout = $bindable(),
  }: { player?: string; order: string; layout: string } = $props();
</script>

<strong>{player || 'Taiko inputs'}</strong>
<Layout kind="duo">
  <Select
    label={player ? player + ' · Timeline order' : 'Timeline order'}
    options={[
      { label: 'Don L · Rim L · Don R · Rim R', value: 'original' },
      { label: 'DDKK · Don L, Don R, Rim L, Rim R', value: 'ddkk' },
      { label: 'KDDK · Rim L, Don L, Don R, Rim R', value: 'kddk' },
    ]}
    bind:value={order}
  />
  <Select
    label={player ? player + ' · Recorded input layout' : 'Recorded input layout'}
    options={[
      { label: 'Classic', value: 'original' },
      { label: 'Drums · rims above dons', value: 'drums' },
      { label: 'Follow timeline', value: 'line' },
      { label: 'DDKK', value: 'ddkk' },
      { label: 'KDDK', value: 'kddk' },
    ]}
    bind:value={layout}
  />
</Layout>
