<script lang="ts">
  import Field from './Field.svelte';
  import Layout from './Layout.svelte';

  let {
    fields,
    model,
    query = $bindable(''),
  }: {
    fields: readonly (readonly [key: string, label: string])[];
    model: {
      read: (query: string, key: string) => string;
      replace: (query: string, key: string, value: string) => string;
      valid: (value: string) => boolean;
    };
    query?: string;
  } = $props();

  // Drafts belong only to the focused input. Leaving it restores the last
  // valid comparison, even if resetting an already empty query.
  let draft = $derived({ key: '', value: '', search: query });
  function edit(key: string, value: string) {
    const search = model.valid(value) ? model.replace(query, key, value) : query;
    if (search !== query) query = search;
    draft = { key, value, search };
  }
</script>

<Layout kind="filter-grid">
  {#each fields as [key, label] (key)}
    {@const text =
      draft.key === key && draft.search === query ? draft.value : model.read(query, key)}
    <Field
      {label}
      placeholder="Any"
      onblur={() => (draft = { key: '', value: '', search: query })}
      error={model.valid(text) ? undefined : 'Enter a number or comparison, like >=8.5.'}
      bind:value={() => text, (value) => edit(key, value)}
    />
  {/each}
</Layout>
