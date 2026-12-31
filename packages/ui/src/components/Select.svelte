<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';
  let {
    label,
    options,
    value = $bindable(''),
    disabled,
    ref = $bindable(null),
    compact = false,
    icon,
    groups,
  }: {
    label: string;
    options?: ReadonlyArray<{ value: string; label: string }>;
    groups?: ReadonlyArray<{
      label: string;
      options: ReadonlyArray<{ value: string; label: string }>;
    }>;
    value?: string;
    disabled?: boolean;
    ref?: HTMLSelectElement | null;
    compact?: boolean;
    icon?: IconName;
  } = $props();
  const id = $props.id();
</script>

<div class="grid gap-2 min-w-0">
  <label for={id} class={compact ? 'sr-only' : 'text-sm font-medium'}>{label}</label>
  <div class="relative min-w-0">
    {#if icon}
      <span
        class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground"
      >
        <Icon name={icon} />
      </span>
    {/if}
    <select
      bind:this={ref}
      {id}
      {disabled}
      bind:value
      class={[
        'w-full min-w-0 cursor-pointer appearance-none truncate rounded-lg border border-input bg-field pr-8 text-base text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-default disabled:opacity-50 md:text-sm',
        compact ? 'h-10 font-medium text-sm md:text-[13px]' : 'h-9',
        icon ? 'pl-9' : 'pl-2.5',
      ]}
    >
      {#each groups ?? [] as group (group.label)}
        <optgroup label={group.label}>
          {#each group.options as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </optgroup>
      {/each}
      {#each options ?? [] as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
    <span
      class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
    >
      <Icon name="ChevronDown" size={compact ? 14 : 16} />
    </span>
  </div>
</div>
