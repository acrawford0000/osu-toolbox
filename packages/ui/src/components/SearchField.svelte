<script lang="ts">
  import Field from './Field.svelte';
  let {
    label,
    placeholder,
    value = $bindable(''),
    compact = false,
    disabled = false,
    quick = false,
    ref = $bindable(null),
  }: {
    label: string;
    placeholder?: string;
    value?: string;
    compact?: boolean;
    disabled?: boolean;
    quick?: boolean;
    ref?: HTMLInputElement | null;
  } = $props();

  function focusSearch(e: KeyboardEvent) {
    if (
      !quick ||
      disabled ||
      e.key !== '/' ||
      e.defaultPrevented ||
      e.isComposing ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      !ref?.getClientRects().length
    )
      return;
    if (
      e.target instanceof Element &&
      e.target.closest('input,select,textarea,[contenteditable],[role="textbox"]')
    )
      return;
    const dialog = document.querySelector('[role="dialog"][data-state="open"]');
    if (dialog && !dialog.contains(ref)) return;
    e.preventDefault();
    ref.focus();
    ref.select();
  }
</script>

<svelte:window onkeydown={focusSearch} />
<Field
  {label}
  {placeholder}
  {compact}
  {disabled}
  clearable
  bind:value
  bind:ref
  type="search"
  shortcut={quick ? '/' : undefined}
/>
