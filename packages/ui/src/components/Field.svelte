<script lang="ts">
  import { Input } from './ui/input';
  import Icon from './Icon.svelte';
  let {
    label,
    ref = $bindable(null),
    value = $bindable(''),
    placeholder,
    disabled,
    error,
    type = 'text',
  }: {
    label: string;
    ref?: HTMLInputElement | null;
    value?: string;
    placeholder?: string;
    disabled?: boolean;
    error?: string;
    type?: 'text' | 'search';
  } = $props();
  const id = $props.id();
</script>

<div class="grid gap-2 min-w-0">
  <label for={id} class="text-sm font-medium">{label}</label>
  <div class="relative">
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
      class={type === 'search' ? 'pl-9' : undefined}
      {placeholder}
      bind:value
      {disabled}
      aria-invalid={error ? true : undefined}
      aria-describedby={error ? id + '-error' : undefined}
    />
  </div>
  {#if error}<span id={id + '-error'} class="text-sm text-destructive">{error}</span>{/if}
</div>
