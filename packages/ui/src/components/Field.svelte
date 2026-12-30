<script lang="ts">
  import { Input } from './ui/input';
  import { cn } from '../utils';
  import Icon from './Icon.svelte';
  import { Button } from './ui/button';
  let {
    label,
    ref = $bindable(null),
    value = $bindable(''),
    placeholder,
    disabled,
    error,
    type = 'text',
    compact = false,
    shortcut,
    clearable = false,
    onblur,
  }: {
    label: string;
    ref?: HTMLInputElement | null;
    value?: string;
    placeholder?: string;
    disabled?: boolean;
    error?: string;
    type?: 'text' | 'search' | 'password' | 'date';
    compact?: boolean;
    shortcut?: string;
    clearable?: boolean;
    onblur?: () => void;
  } = $props();
  const id = $props.id();
</script>

<div class="grid gap-2 min-w-0">
  <label for={id} class={compact ? 'sr-only' : 'text-sm font-medium wrap-anywhere'}>{label}</label>
  <div class="relative min-w-0">
    {#if type === 'search'}
      <span
        class="absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground pointer-events-none"
      >
        <Icon name="Search" />
      </span>
    {/if}
    <Input
      bind:ref
      {id}
      {type}
      class={cn(
        type === 'search' && (compact ? 'pl-10' : 'pl-9'),
        compact && 'h-10',
        (shortcut || clearable) && 'pr-10',
        clearable && '[&::-webkit-search-cancel-button]:hidden',
      )}
      autocomplete={type === 'password' ? 'off' : undefined}
      spellcheck={type === 'password' ? false : undefined}
      aria-keyshortcuts={shortcut}
      {placeholder}
      {onblur}
      bind:value
      {disabled}
      aria-invalid={error ? true : undefined}
      aria-describedby={error ? id + '-error' : undefined}
    />
    {#if clearable && value}
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        class="absolute right-1 top-1/2 -translate-y-1/2"
        aria-label={'Clear ' + label.toLowerCase()}
        {disabled}
        onclick={() => {
          value = '';
          ref?.focus();
        }}
      >
        <Icon name="X" />
      </Button>
    {:else if shortcut}
      <kbd
        aria-hidden="true"
        class="pointer-events-none absolute right-3 top-1/2 grid size-5 -translate-y-1/2 place-items-center rounded-sm border bg-card font-sans text-xs text-muted-foreground"
      >
        {shortcut}
      </kbd>
    {/if}
  </div>
  {#if error}<span id={id + '-error'} class="text-sm text-destructive">{error}</span>{/if}
</div>
