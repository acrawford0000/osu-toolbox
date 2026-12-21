<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  let {
    name,
    detail,
    active,
    disabled = false,
    select,
    secondary,
    leading,
    tools,
    selectedSecond = false,
    action = 'Select',
  }: {
    name: string;
    detail: string;
    active?: boolean;
    disabled?: boolean;
    select: () => void;
    secondary?: () => void;
    leading?: Snippet;
    tools?: Snippet;
    selectedSecond?: boolean;
    action?: string;
  } = $props();
</script>

<div class="skin-row" class:paired={!!secondary} role="group" aria-label={name + ' · ' + detail}>
  <div class="identity">
    {#if leading}<div class="control">{@render leading()}</div>{/if}
    <Button
      variant="row"
      size="auto"
      class="min-w-0 flex-1 py-1.5 hover:bg-transparent"
      aria-label={name + ' · ' + detail}
      aria-pressed={active}
      {disabled}
      title={action + ' ' + name + ' · ' + detail}
      onclick={select}
    >
      {#if !leading || active}<Icon name={active ? 'Check' : 'Palette'} />{/if}
      <span class="min-w-0 wrap-anywhere">
        <strong>{name}</strong><span class="text-muted-foreground">{' · '}{detail}</span>
      </span>
    </Button>
  </div>
  {#if secondary}
    <div class="control">
      <Button
        variant={selectedSecond ? 'default' : 'secondary'}
        size="sm"
        {disabled}
        title={'Use ' + name + ' · ' + detail + ' as Skin 2'}
        onclick={secondary}
      >
        {#if selectedSecond}<Icon name="Check" />{/if}Skin 2
      </Button>
    </div>
  {/if}
  {#if tools}<div class="tools control">{@render tools()}</div>{/if}
</div>

<style>
  .skin-row {
    position: relative;
    display: grid;
    align-items: center;
    gap: 0.25rem 0.75rem;
    grid-template-columns: minmax(0, 1fr) auto;
    border-bottom: 1px solid var(--border);
    padding: 0.25rem 0.375rem;
    transition: background-color 120ms;
    min-width: 0;
  }
  .paired {
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  }
  .skin-row:hover,
  .skin-row:focus-within {
    background: var(--accent);
  }
  .identity {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 0;
  }
  /* Extend the primary button into the empty space, leaving all other
     actions as independent keyboard and pointer targets above it. */
  .identity > :global(button)::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .control {
    position: relative;
    z-index: 1;
    min-width: 0;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    justify-self: end;
    justify-content: flex-end;
    gap: 0.375rem;
    align-items: center;
  }
  .tools:empty {
    display: none;
  }
  @media (max-width: 900px) {
    .paired {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .tools {
      grid-column: 1/-1;
    }
  }
</style>
