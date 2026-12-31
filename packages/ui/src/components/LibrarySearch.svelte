<script lang="ts">
  import type { Snippet } from 'svelte';
  import ClientSelect from './ClientSelect.svelte';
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
    client = $bindable(),
    copies = false,
    collection = $bindable(''),
    all = 'All collections',
    quick = false,
    compact = false,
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
    client?: string;
    copies?: boolean;
    all?: string;
    quick?: boolean;
    compact?: boolean;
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
    ...collectionChoices(collections ?? [])
      .filter((c) => !client || c.client === client)
      .map((c) => ({
        value: c.id,
        label: c.label + ' · ' + c.count.toLocaleString(),
      })),
  ]);
</script>

{#snippet query()}
  <SearchField {compact} {label} {placeholder} {disabled} {quick} bind:ref bind:value />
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
{:else if client !== undefined}
  <div class="@container grid min-w-0">
    <div
      class="grid min-w-0 items-end gap-3 @min-[23rem]:grid-cols-[minmax(9rem,0.7fr)_minmax(0,1fr)] @min-[39rem]:grid-cols-[minmax(0,1fr)_10rem_minmax(0,1fr)] @max-[39rem]:[&>:first-child]:col-span-full"
    >
      {@render query()}
      <ClientSelect
        label="Collection client"
        {disabled}
        bind:value={
          () => client ?? '',
          (next) => {
            client = next;
            if (
              collection &&
              next &&
              !collections?.some((c) => c.id === collection && c.client === next)
            )
              collection = '';
          }
        }
      />
      {@render collectionPicker()}
    </div>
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
