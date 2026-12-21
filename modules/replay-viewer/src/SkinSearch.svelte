<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Icon, Layout, SearchField, Select } from '@osu-toolbox/ui';
  import type { SkinFilters } from './library.svelte';
  let {
    filters,
    disabled,
    refresh,
    placeholder = 'Skin name or author…',
  }: {
    filters: SkinFilters;
    disabled: boolean;
    refresh: () => void;
    placeholder?: string;
  } = $props();
  let input = $state<HTMLInputElement | null>(null);
  onMount(() => {
    input?.focus();
  });
</script>

<Layout kind="search">
  <SearchField
    label="Search skins"
    bind:ref={input}
    {placeholder}
    quick
    bind:value={
      () => filters.query,
      (v) => {
        filters.query = v;
        filters.page = 0;
      }
    }
  />
  <Layout kind="field-action">
    <Select
      label="Game client"
      options={[
        { label: 'Both clients', value: '' },
        { label: 'osu!stable', value: 'stable' },
        { label: 'osu!lazer', value: 'lazer' },
      ]}
      bind:value={
        () => filters.source,
        (v) => {
          filters.source = v;
          filters.page = 0;
        }
      }
    />
    <Button variant="outline" {disabled} onclick={refresh}><Icon name="RefreshCw" />Refresh</Button>
  </Layout>
</Layout>
