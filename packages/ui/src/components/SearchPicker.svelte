<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { Popover } from 'bits-ui';
  import { matchWords } from '../search';
  import { Button } from './ui/button';
  import SearchField from './SearchField.svelte';
  import Icon from './Icon.svelte';

  let {
    query = $bindable(),
    scope = '',
    filters,
    label,
    searchLabel,
    placeholder,
    options,
    value = $bindable(''),
    compact,
    disabled,
  }: {
    query?: string;
    scope?: string;
    filters?: Snippet<[resetPage: () => void]>;
    label: string;
    searchLabel: string;
    placeholder?: string;
    options: readonly { label: string; value: string; detail?: string; scope?: string }[];
    value?: string;
    compact?: boolean;
    disabled?: boolean;
  } = $props();

  const id = $props.id();
  let open = $state(false);
  let input = $state<HTMLInputElement | null>(null);
  let local = $state('');
  const text = $derived(query ?? local);
  let limit = $state(48);
  const current = $derived(options.find((o) => o.value === value));
  const results = $derived.by(() => {
    const match = matchWords(text);
    return !scope && !text.trim()
      ? options
      : options.filter(
          (o) => (!scope || o.scope === scope) && match(o.label + ' ' + (o.detail ?? '')),
        );
  });

  function choose(next: string) {
    if (disabled) return;
    value = next;
    open = false;
  }

  async function showMore(event: MouseEvent & { currentTarget: HTMLElement }) {
    const list = event.currentTarget.parentElement;
    const firstNew = limit;
    limit += 48;
    await tick();
    list?.querySelectorAll<HTMLElement>('[data-choice]')[firstNew]?.focus();
  }

  function keys(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    if (event.isComposing || event.defaultPrevented) return;
    if (event.target instanceof Element && event.target.closest('select')) return;
    if (event.target === input && event.key === 'Enter') {
      event.preventDefault();
      if (results[0]) choose(results[0].value);
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>('[data-choice]'));
    const index = items.indexOf(event.target as HTMLElement);
    if (event.key === 'ArrowUp' && index === 0) input?.focus();
    else
      items[
        event.key === 'ArrowDown' ? index + 1 : index < 0 ? items.length - 1 : index - 1
      ]?.focus();
  }
</script>

<div class="grid gap-2 min-w-0">
  <span class={compact ? 'sr-only' : 'text-sm font-medium'}>{label}</span>
  <Popover.Root
    bind:open
    onOpenChange={(visible) => {
      if (visible) {
        local = '';
        limit = 48;
      }
    }}
  >
    <Popover.Trigger {disabled}>
      {#snippet child({ props })}
        <Button
          {...props}
          variant="outline"
          aria-label={label}
          aria-describedby={id}
          class={[
            'w-full min-w-0 justify-start gap-2 bg-field px-2.5 font-normal',
            compact && 'h-10 text-[13px]',
          ]}
        >
          <Icon name="Search" />
          <span {id} class="truncate">{current?.label ?? 'Choose…'}</span>
          <span class="ml-auto"><Icon name="ChevronDown" size={14} /></span>
        </Button>
      {/snippet}
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content
        aria-label={label}
        align="start"
        sideOffset={5}
        collisionPadding={10}
        onOpenAutoFocus={(e) => {
          if (input) {
            e.preventDefault();
            input.focus();
            input.select();
          }
        }}
        onkeydown={keys}
        class="search-picker z-50 grid min-h-0 grid-rows-[auto_minmax(0,1fr)] gap-2 overflow-hidden rounded-xl border bg-card p-3 text-card-foreground shadow-xl"
      >
        <div class="grid gap-2">
          <SearchField
            label={searchLabel}
            {placeholder}
            compact={!filters}
            bind:ref={input}
            bind:value={
              () => text,
              (v) => {
                if (query === undefined) local = v;
                else query = v;
                limit = 48;
              }
            }
          />
          {@render filters?.(() => (limit = 48))}
        </div>
        {#key [text, scope].join('\0')}
          <div class="grid min-h-0 gap-1 overflow-y-auto overscroll-contain p-1">
            {#each results.slice(0, limit) as option (option.value)}
              <Button
                variant="row"
                class="scroll-my-1.5 focus-visible:outline-offset-1"
                data-choice
                aria-pressed={option.value === value}
                onclick={() => choose(option.value)}
              >
                <Icon name={option.value === value ? 'Check' : 'ChevronRight'} />
                <span>
                  {option.label}{#if option.detail}
                    <span class="text-muted-foreground"> · {option.detail}</span>{/if}
                </span>
              </Button>
            {:else}
              <p role="status" class="p-2 text-sm text-muted-foreground">
                No matches. Try a different search.
              </p>
            {/each}
            {#if limit < results.length}
              <Button variant="ghost" data-choice onclick={showMore}>
                Show more ({results.length - limit} left)
              </Button>
            {/if}
          </div>
        {/key}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
</div>

<style>
  :global(.search-picker) {
    width: min(100vw - 1.25rem, max(22rem, min(34rem, var(--bits-popover-anchor-width))));
    max-height: min(28rem, var(--bits-popover-content-available-height));
  }
</style>
