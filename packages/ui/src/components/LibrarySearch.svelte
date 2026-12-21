<script lang="ts">
  import type { Snippet } from 'svelte';
  import { collectionChoices, type CollectionInfo } from '../music';
  import Layout from './Layout.svelte';
  import SearchField from './SearchField.svelte';
  import Select from './Select.svelte';

  let {
    label,
    placeholder,
    value = $bindable(''),
    ref = $bindable(null),
    collections,
    collection = $bindable(''),
    all = 'All collections',
    quick = false,
    disabled = false,
    controls,
  }: {
    label: string;
    placeholder?: string;
    value?: string;
    ref?: HTMLInputElement | null;
    collection?: string;
    collections?: CollectionInfo[];
    all?: string;
    quick?: boolean;
    disabled?: boolean;
    controls?: Snippet;
  } = $props();
  let options = $derived([
    { value: '', label: all },
    ...(collection && !collections?.some((c) => c.id === collection)
      ? [
          {
            value: collection,
            label: collections ? 'Collection unavailable' : 'Loading collection…',
          },
        ]
      : []),
    ...collectionChoices(collections ?? []).map((c) => ({
      value: c.id,
      label: c.label + ' · ' + c.count.toLocaleString(),
    })),
  ]);
</script>

{#snippet query()}
  <SearchField {label} {placeholder} {disabled} {quick} bind:ref bind:value />
{/snippet}
{#if collections || collection || controls}
  <Layout kind={controls ? 'atlas-controls' : 'search'}>
    {@render query()}
    {@render controls?.()}
    <Select label="Collection" {options} {disabled} bind:value={collection} />
  </Layout>
{:else}
  {@render query()}
{/if}
