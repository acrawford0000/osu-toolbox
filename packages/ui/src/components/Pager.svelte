<script lang="ts">
  import { tick } from 'svelte';
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import Select from './Select.svelte';
  let {
    page,
    size,
    total,
    change,
    noun = 'items',
    pageSize,
  }: {
    page: number;
    size: number;
    total: number;
    change: (index: number) => Promise<void>;
    noun?: string;
    pageSize?: { choices: readonly number[]; change: (size: number) => void; label?: string };
  } = $props();
  let sizes = $derived(
    pageSize?.choices.map((count) => ({ value: String(count), label: count + ' per page' })),
  );
  let pages = $derived(Math.ceil(total / size));
  // Reserve the first and last pages, four nearby pages and both ellipses.
  let condensed = $derived(pages > 6);
  let start = $derived(condensed ? Math.max(1, Math.min(page - 1, pages - 5)) : 0);
  let numbers = $derived(Array.from({ length: condensed ? 4 : pages }, (_, i) => start + i));
  let range = $derived(`${total ? page * size + 1 : 0}–${Math.min((page + 1) * size, total)}`);
  let summary = $derived('of ' + total.toLocaleString() + ' ' + noun);
  let next = $state<HTMLButtonElement | null>(null);
  let previous = $state<HTMLButtonElement | null>(null);
  async function go(index: number) {
    const active = document.activeElement;
    await change(index);
    await tick();
    if (active === next && next?.disabled) previous?.focus();
    if (active === previous && previous?.disabled) next?.focus();
  }
</script>

{#snippet pageButton(index: number, label?: string)}
  <Button
    variant="ghost"
    size="icon-sm"
    class="aria-[current=page]:bg-accent aria-[current=page]:text-primary aria-[current=page]:border-primary/50"
    aria-label={label}
    aria-current={page === index ? 'page' : undefined}
    onclick={() => go(index)}
  >
    {index + 1}
  </Button>
{/snippet}

<div
  class={[
    'flex flex-wrap items-center text-muted-foreground text-[13px]',
    pageSize ? 'justify-end gap-x-3 gap-y-2' : 'justify-between gap-1',
  ]}
>
  <span class={['grid tabular-nums', pageSize && 'mr-auto']}>
    {#if pages > 1}
      <span aria-hidden="true" class="invisible col-start-1 row-start-1">
        {total}–{total}
        {summary}
      </span>
    {/if}
    <span aria-live="polite" class="col-start-1 row-start-1">{range} {summary}</span>
  </span>
  {#if pageSize}
    <Select
      compact
      label={pageSize.label ?? 'Results per page'}
      options={sizes}
      bind:value={() => String(size), (value) => pageSize?.change(Number(value))}
    />
  {/if}
  {#if pages > 1}
    <nav aria-label="Pagination" class="flex items-center flex-wrap gap-px">
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Previous page"
        bind:ref={previous}
        disabled={page === 0}
        onclick={() => go(page - 1)}
      >
        <Icon name="ChevronLeft" />
      </Button>
      {#if condensed}
        {@render pageButton(0, 'First page')}
        <span aria-hidden="true" class="w-3 text-center">{start > 1 ? '…' : ''}</span>
      {/if}
      {#each numbers as number (number)}
        {@render pageButton(number)}
      {/each}
      {#if condensed}
        <span aria-hidden="true" class="w-3 text-center">{start + 4 < pages - 1 ? '…' : ''}</span>
        {@render pageButton(pages - 1, 'Last page')}
      {/if}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Next page"
        bind:ref={next}
        disabled={page >= pages - 1}
        onclick={() => go(page + 1)}
      >
        <Icon name="ChevronRight" />
      </Button>
    </nav>
  {/if}
</div>
