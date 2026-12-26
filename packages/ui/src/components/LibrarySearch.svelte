<script lang="ts">
  import type { Snippet } from 'svelte';
  import { collectionChoices, type CollectionInfo } from '../music';
  import Layout from './Layout.svelte';
  import SearchField from './SearchField.svelte';
  import CollectionPicker from './CollectionPicker.svelte';
  import Select from './Select.svelte';

  let {
    label,
    placeholder,
    value = $bindable(''),
    ref = $bindable(null),
    collections,
    copies = false,
    collection = $bindable(''),
    all = 'All collections',
    quick = false,
    disabled = false,
    controls,
    additional,
  }: {
    label: string;
    placeholder?: string;
    value?: string;
    ref?: HTMLInputElement | null;
    collection?: string;
    collections?: CollectionInfo[];
    copies?: boolean;
    all?: string;
    quick?: boolean;
    disabled?: boolean;
    controls?: Snippet;
    additional?: Snippet<[collection: Snippet]>;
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
{#snippet collectionPicker()}
  {#if copies}<CollectionPicker {options} {disabled} bind:value={collection} />
  {:else}<Select label="Collection" {options} {disabled} bind:value={collection} />{/if}
{/snippet}
{#if additional}
  <div class="@container grid min-w-0 grid-cols-1 gap-3 rounded-[0.875rem] border bg-card p-4">
    <div
      class="grid min-w-0 grid-cols-1 items-end gap-3 @min-[26rem]:grid-cols-2 @min-[60rem]:grid-cols-[minmax(14rem,2fr)_repeat(3,minmax(8rem,1fr))_minmax(12rem,1fr)] @max-[60rem]:[&>:first-child]:col-span-full"
    >
      {@render query()}
      {@render controls?.()}
    </div>
    {@render additional(collectionPicker)}
  </div>
{:else if collections || collection || controls}
  <Layout kind={controls ? 'atlas-controls' : 'search'}>
    {@render query()}
    {@render controls?.()}
    {@render collectionPicker()}
  </Layout>
{:else}
  {@render query()}
{/if}
