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
  let numbers = $derived(
    Array.from(
      { length: Math.min(4, pages) },
      (_, i) => Math.max(0, Math.min(page - 1, pages - 4)) + i,
    ),
  );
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

<div
  class={[
    'flex flex-wrap items-center text-muted-foreground text-[13px]',
    pageSize ? 'justify-end gap-x-3 gap-y-2' : 'justify-between gap-1',
  ]}
>
  <span aria-live="polite" class={{ 'mr-auto': !!pageSize }}>
    {total ? page * size + 1 : 0}–{Math.min((page + 1) * size, total)} of {total.toLocaleString()}
    {noun}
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
    <nav aria-label="Pagination" class="flex items-center flex-wrap gap-0.5">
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
      {#if numbers[0]}<Button
          variant="ghost"
          size="icon-sm"
          aria-label="First page"
          onclick={() => go(0)}
        >
          1
        </Button>{#if numbers[0] > 1}…{/if}{/if}
      {#each numbers as number (number)}
        <Button
          variant="ghost"
          size="icon-sm"
          class="aria-[current=page]:bg-accent aria-[current=page]:text-primary aria-[current=page]:border-primary/50"
          aria-current={page === number ? 'page' : undefined}
          onclick={() => go(number)}
        >
          {number + 1}
        </Button>
      {/each}
      {#if !numbers.includes(pages - 1)}{#if !numbers.includes(pages - 2)}…{/if}<Button
          variant="ghost"
          size="icon-sm"
          aria-label="Last page"
          onclick={() => go(pages - 1)}
        >
          {pages}
        </Button>{/if}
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
