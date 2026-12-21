<script lang="ts">
  let {
    label,
    value = $bindable(''),
    disabled = false,
  }: { label: string; value?: string; disabled?: boolean } = $props();
</script>

<label class="grid gap-2 text-sm font-medium">
  {label}
  <textarea
    class="resize-y rounded-lg border border-input bg-field p-4 min-h-80 h-[52dvh] font-mono text-sm leading-6 whitespace-pre focus-visible:outline-ring"
    bind:value
    spellcheck="false"
    autocomplete="off"
    autocapitalize="off"
    {disabled}></textarea>
</label>
