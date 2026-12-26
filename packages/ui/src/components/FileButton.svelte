<script lang="ts">
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  let {
    label,
    accept,
    select,
    disabled = false,
  }: { label: string; accept: string; select: (file: File) => void; disabled?: boolean } = $props();
  let picker = $state<HTMLInputElement>();
</script>

<input
  hidden
  type="file"
  {accept}
  {disabled}
  bind:this={picker}
  onchange={(event) => {
    const input = event.currentTarget;
    const file = input.files?.[0];
    input.value = '';
    if (file) select(file);
  }}
/>
<Button {disabled} variant="outline" size="sm" onclick={() => picker?.click()}>
  <Icon name="FolderOpen" />{label}
</Button>
