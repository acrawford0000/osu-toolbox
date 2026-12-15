<script lang="ts">
  import { Checkbox as Control } from 'bits-ui';
  import Icon from './Icon.svelte';
  let {
    label,
    description,
    checked = $bindable(false),
    disabled = false,
  }: { label: string; description?: string; checked?: boolean; disabled?: boolean } = $props();
  const id = $props.id();
</script>

<div class="flex gap-2.5 items-start">
  <Control.Root
    {id}
    {disabled}
    bind:checked
    aria-describedby={description ? id + '-help' : undefined}
    class="mt-0.5 flex size-4.5 shrink-0 items-center justify-center rounded-[5px] border border-input bg-field text-primary-foreground transition-colors focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:ring-ring focus-visible:ring-offset-background disabled:opacity-50 data-[state=checked]:border-primary data-[state=checked]:bg-primary"
  >
    {#if checked}<Icon name="Check" size={14} />{/if}
  </Control.Root>
  <div class="grid gap-1">
    <label for={id} class="cursor-pointer text-sm font-medium leading-5">{label}</label>
    {#if description}<span id={id + '-help'} class="text-[13px] leading-5 text-muted-foreground">
        {description}
      </span>{/if}
  </div>
</div>
