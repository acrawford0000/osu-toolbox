<script lang="ts">
  import Icon from './Icon.svelte';
  let {
    label,
    options,
    value = $bindable(''),
    disabled,
  }: {
    label: string;
    options: ReadonlyArray<{ value: string; label: string }>;
    value?: string;
    disabled?: boolean;
  } = $props();
  const id = $props.id();
</script>

<div class="grid gap-2 min-w-0">
  <label for={id} class="text-sm font-medium">{label}</label>
  <div class="relative min-w-0">
    <select
      {id}
      {disabled}
      bind:value
      class="h-9 w-full min-w-0 cursor-pointer appearance-none truncate rounded-lg border border-input bg-field pr-8 pl-2.5 text-base text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-default disabled:opacity-50 md:text-sm"
    >
      {#each options as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
    <span
      class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
    >
      <Icon name="ChevronDown" />
    </span>
  </div>
</div>
