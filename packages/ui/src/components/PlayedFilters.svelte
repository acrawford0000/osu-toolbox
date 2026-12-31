<script lang="ts">
  import type { ComponentProps, Snippet } from 'svelte';
  import ComparisonFields from './ComparisonFields.svelte';
  import Note from './Note.svelte';
  import ToggleFilter from './ToggleFilter.svelte';

  let {
    mods,
    selection = $bindable({ values: [], strict: false }),
    query = $bindable(''),
    fields,
    model,
    ranges,
    exclusion,
    examples,
  }: ComponentProps<typeof ComparisonFields> & {
    mods: Omit<ComponentProps<typeof ToggleFilter>, 'selection'>;
    selection?: ComponentProps<typeof ToggleFilter>['selection'];
    ranges?: Snippet;
    exclusion?: Snippet;
    examples?: string;
  } = $props();
</script>

{#if exclusion}
  {@render exclusion()}
{:else}
  <ToggleFilter {...mods} bind:selection />
{/if}
{@render ranges?.()}
<Note>
  Search by played difficulty, including mods. Try ar&gt;10 or stars&gt;5. Unknown values are
  skipped.
  {examples ?? ''}
</Note>
<ComparisonFields {fields} {model} bind:query />
