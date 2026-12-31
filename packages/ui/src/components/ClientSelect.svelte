<script lang="ts">
  import Select from './Select.svelte';
  let {
    value = $bindable(''),
    compact = false,
    disabled = false,
    label = 'Game client',
  }: {
    value?: string;
    compact?: boolean;
    disabled?: boolean;
    label?: string;
  } = $props();
</script>

<Select
  {label}
  {compact}
  {disabled}
  options={[
    { value: '', label: 'All clients' },
    { value: 'stable', label: 'osu!stable' },
    { value: 'lazer', label: 'osu!lazer' },
  ]}
  bind:value
/>
