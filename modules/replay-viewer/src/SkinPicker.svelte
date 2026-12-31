<script lang="ts">
  import { ClientSelect, SearchPicker } from '@osu-toolbox/ui';
  import type { SkinChoice } from './linked.svelte';

  let {
    label,
    searchLabel,
    options,
    search,
    value = $bindable(''),
    disabled,
    compact,
  }: {
    label: string;
    searchLabel: string;
    options: readonly SkinChoice[];
    search: { query: string; source: string };
    value?: string;
    disabled?: boolean;
    compact?: boolean;
  } = $props();
</script>

<SearchPicker
  {label}
  {searchLabel}
  {options}
  {compact}
  {disabled}
  placeholder="Skin name or author…"
  scope={search.source}
  bind:query={search.query}
  bind:value
>
  {#snippet filters(resetPage)}
    <ClientSelect
      bind:value={
        () => search.source,
        (v) => {
          search.source = v;
          resetPage();
        }
      }
    />
  {/snippet}
</SearchPicker>
