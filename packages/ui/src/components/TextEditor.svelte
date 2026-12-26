<script lang="ts">
  let {
    label,
    value = $bindable(''),
    disabled = false,
    ref = $bindable(),
    file,
  }: {
    label: string;
    value?: string;
    disabled?: boolean;
    ref?: HTMLTextAreaElement;
    file?: { accept: string; select: (file: File) => void };
  } = $props();
  let picker = $state<HTMLInputElement>();
  export function openFile() {
    if (!disabled) picker?.click();
  }
</script>

{#if file}
  <input
    hidden
    type="file"
    bind:this={picker}
    accept={file.accept}
    onchange={(event) => {
      const input = event.currentTarget;
      const selected = input.files?.[0];
      input.value = '';
      if (selected) file?.select(selected);
    }}
  />
{/if}

<label class="grid gap-2 text-sm font-medium">
  {label}
  <textarea
    bind:this={ref}
    class="resize-y rounded-lg border border-input bg-field p-4 min-h-80 h-[52dvh] font-mono text-sm leading-6 whitespace-pre focus-visible:outline-ring"
    bind:value
    spellcheck="false"
    autocomplete="off"
    autocapitalize="off"
    {disabled}></textarea>
</label>
