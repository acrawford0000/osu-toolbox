<script lang="ts">
  import { defaultShortcuts, type HomeApp } from '../home';
  import { Button } from './ui/button';
  import Dialog from './Dialog.svelte';
  import Select from './Select.svelte';

  let {
    apps,
    shortcuts,
    onshortcuts,
  }: {
    apps: HomeApp[];
    shortcuts: string[];
    onshortcuts: (ids: string[]) => void;
  } = $props();

  let open = $state(false);
  let draft = $state<string[]>([]);
  let options = $derived(
    apps
      .map((app) => ({ value: app.id, label: app.title }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  );
  let optional = $derived([{ value: '', label: 'No shortcut' }, ...options]);

  function edit(value: boolean) {
    if (value) draft = (shortcuts.length ? shortcuts : defaultShortcuts).slice();
    open = value;
  }

  function assign(index: number, id: string) {
    const previous = draft.indexOf(id);
    if (id && previous >= 0) draft[previous] = draft[index] ?? '';
    draft[index] = id;
  }
</script>

<Dialog
  bind:open={() => open, edit}
  trigger="Edit shortcuts"
  variant="outline"
  icon="SlidersHorizontal"
  title="Edit shortcuts"
  description="Choose one to four apps. Selecting an app already in use swaps its position. Saving removes gaps."
  confirm="Save shortcuts"
  onconfirm={() => onshortcuts(draft.filter(Boolean))}
>
  {#each [0, 1, 2, 3] as index (index)}
    <Select
      label={'Shortcut ' + (index + 1)}
      options={draft[index] && draft.filter(Boolean).length === 1 ? options : optional}
      bind:value={() => draft[index] ?? '', (id) => assign(index, id)}
    />
  {/each}
  <Button variant="secondary" onclick={() => (draft = defaultShortcuts.slice())}>
    Reset to defaults
  </Button>
</Dialog>
