<script lang="ts">
  import { tick } from 'svelte';
  import { Button, Field, LabelValue, Layout, Modal, Note, SearchPicker } from '@osu-toolbox/ui';
  import type { ListEdit, Recording, RecordingList, RecordingLists } from './desktop';

  let {
    snapshot,
    current,
    unavailable,
    rows,
    marks,
    search,
    disabled,
    loading,
    failure,
    notice,
    select,
    save,
    reload,
  }: {
    snapshot?: RecordingLists;
    current?: RecordingList;
    unavailable: string[];
    rows: Recording[];
    marks: ReadonlySet<string>;
    search: HTMLInputElement | null;
    disabled: boolean;
    loading: boolean;
    failure: string;
    notice: string;
    select: (keys: ReadonlySet<string>) => void;
    save: (edit: ListEdit) => Promise<boolean>;
    reload: () => Promise<void>;
  } = $props();

  let destination = $state('');
  let name = $state('');
  let opener: HTMLElement | null = null;
  let action = $state<'create' | 'rename' | 'delete' | 'remove' | 'cleanup'>('create');
  let open = $state(false);
  let include = $state(false);
  let target = $state('');
  const trimmed = $derived(name.trim());
  const naming = $derived(action === 'create' || action === 'rename');
  const options = $derived(
    (snapshot?.lists ?? [])
      .filter((list) => list.id !== current?.id)
      .map((list) => ({ value: list.id, label: list.name, detail: String(list.keys.length) })),
  );
  const chosen = $derived(options.find((option) => option.value === destination));
  const elsewhere = $derived(marks.size - rows.filter((row) => marks.has(row.key)).length);
  const conflict = $derived(action !== 'create' && (!current || target !== current.id));
  const count = $derived(
    action === 'cleanup'
      ? unavailable.length
      : action === 'delete'
        ? (current?.keys.length ?? 0)
        : marks.size,
  );
  const namesake = $derived(
    snapshot?.lists.some(
      (list) =>
        list.name.toLowerCase() === trimmed.toLowerCase() &&
        (action === 'create' || list.id !== current?.id),
    ),
  );
  const problem = $derived(
    namesake
      ? 'Choose a different list name.'
      : Array.from(trimmed).length > 64 || /[\x00-\x1f\x7f-\x9f]/.test(trimmed)
        ? 'Use up to 64 printable characters.'
        : '',
  );
  const title = $derived(
    {
      create: 'New list',
      rename: 'Rename list',
      delete: 'Delete list',
      remove: 'Remove from list',
      cleanup: 'Remove unavailable recordings',
    }[action],
  );
  const full = $derived((snapshot?.lists.length ?? 0) >= 256);
  const remaining = $derived(
    50000 - (snapshot?.lists.reduce((sum, list) => sum + list.keys.length, 0) ?? 0),
  );
  const exceeded = $derived.by(() => {
    if (marks.size <= remaining) return false;
    const existing = new Set(snapshot?.lists.find((list) => list.id === chosen?.value)?.keys);
    return [...marks].filter((key) => !existing.has(key)).length > remaining;
  });

  export function editing() {
    return open;
  }
  export function dismiss() {
    open = false;
  }
  export function create(withSelection = false) {
    include = withSelection;
    show('create');
  }
  function show(next: typeof action) {
    action = next;
    name = next === 'rename' ? (current?.name ?? '') : '';
    target = current?.id ?? '';
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    open = true;
  }
  function close(next: boolean) {
    if (!loading) open = next;
  }
  function selectPage() {
    select(new Set([...marks, ...rows.map((row) => row.key)]));
  }

  async function add() {
    if (!chosen) return create(true);
    if (await save({ kind: 'add', id: chosen.value, keys: [...marks] })) {
      await tick();
      search?.focus();
    }
  }
  const blocked = $derived(
    loading ||
      !snapshot ||
      conflict ||
      (naming && (!trimmed || !!problem)) ||
      (action === 'create' &&
        (full || (include && (disabled || !marks.size || marks.size > remaining)))) ||
      ((action === 'remove' || action === 'cleanup') && (disabled || !count)),
  );
  async function confirm() {
    if (blocked) return;
    let edit: ListEdit;
    if (action === 'create')
      edit = { kind: 'create', name: trimmed, keys: include ? [...marks] : [] };
    else if (action === 'rename') edit = { kind: 'rename', id: target, name: trimmed };
    else if (action === 'delete') edit = { kind: 'delete', id: target };
    else
      edit = { kind: 'remove', id: target, keys: action === 'cleanup' ? unavailable : [...marks] };
    if (await save(edit)) {
      if (action === 'create') destination = snapshot?.lists.at(-1)?.id ?? '';
      open = false;
    }
  }
</script>

{#snippet retry()}
  <Layout kind="row">
    <Note live>{failure}</Note>
    <Button size="sm" variant="outline" disabled={loading} onclick={reload}>Reload lists</Button>
  </Layout>
{/snippet}

{#if current}
  <Layout kind="row">
    <LabelValue size="large">
      <strong>{current.name}</strong> · {current.keys.length} saved
    </LabelValue>
    <Button size="sm" variant="secondary" disabled={loading} onclick={() => show('rename')}>
      Rename list
    </Button>
    <Button size="sm" variant="ghost" disabled={loading} onclick={() => show('delete')}>
      Delete list
    </Button>
  </Layout>
  {#if unavailable.length}
    <Layout kind="row">
      <Note live>
        {unavailable.length} unavailable. Reconnect the installation and refresh exports, or scan scores
        in Score Explorer. Matching recordings return automatically.
      </Note>
      <Button
        size="sm"
        variant="outline"
        disabled={loading || disabled}
        onclick={() => show('cleanup')}
      >
        Remove unavailable…
      </Button>
    </Layout>
  {/if}
{/if}
{#if snapshot && rows.length}
  <Layout kind="row">
    <Button size="sm" variant="outline" disabled={disabled || loading} onclick={selectPage}>
      Select page
    </Button>
    {#if marks.size}
      <Button
        size="sm"
        variant="ghost"
        disabled={loading}
        onclick={() => {
          select(new Set());
          search?.focus();
        }}
      >
        Clear selection
      </Button>
      <Note live>
        {marks.size} selected{elsewhere ? ' · ' + elsewhere + ' on other pages' : ''}
      </Note>
      {#if options.length}
        <SearchPicker
          compact
          label="Destination list"
          searchLabel="Find list"
          options={[{ value: '', label: 'New list…' }, ...options]}
          disabled={loading}
          bind:value={() => chosen?.value ?? '', (value) => (destination = value)}
        />
      {/if}
      <Button
        size="sm"
        disabled={disabled || loading || exceeded || (!chosen && full)}
        onclick={add}
      >
        Add to list
      </Button>
      {#if current}
        <Button
          size="sm"
          variant="outline"
          disabled={disabled || loading}
          onclick={() => show('remove')}
        >
          Remove from list
        </Button>
      {/if}
      {#if exceeded}<Note live>
          Only {remaining} of 50,000 list entries left. Select fewer recordings or free space.
        </Note>{/if}
      {#if !chosen && full}<Note live>
          Choose an existing list or delete a list first. You can save 256 lists.
        </Note>{/if}
    {/if}
  </Layout>
{/if}
{#if failure && !open}{@render retry()}{/if}
{#if notice}<Note live>{notice}</Note>{/if}
<Modal
  bind:open={() => open, close}
  {title}
  description="Organize references in Toolbox. Recordings and favorites stay unchanged."
  returnFocus={() =>
    opener?.isConnected && !opener.matches(':disabled') && opener !== document.body
      ? opener
      : search}
>
  <Layout kind="inset">
    {#if conflict}
      <Note live>This list no longer exists. Close and choose another list.</Note>
    {:else if naming}
      <form
        onsubmit={(event) => {
          event.preventDefault();
          void confirm();
        }}
      >
        <Field
          label="List name"
          bind:value={name}
          disabled={loading}
          error={problem || undefined}
        />
      </form>
      {#if action === 'create' && full}<Note live>
          Delete a list first. You can save 256 lists.
        </Note>
      {:else if action === 'create' && include}<Note>
          Add {count} selected recordings to this new list{elsewhere
            ? ' including ' + elsewhere + ' on other pages'
            : ''}.
        </Note>
      {:else if action === 'create'}<Note>Create an empty list in Toolbox.</Note>{/if}
    {:else}
      <LabelValue><strong>{current?.name}</strong></LabelValue>
      <Note>
        {#if action === 'delete'}Delete this list and its {count} entries?
        {:else if action === 'cleanup'}Remove {count} unavailable entries? Offline recordings will no
          longer return to this list automatically.
        {:else}Remove {count} selected recordings from this list{elsewhere
            ? ' including ' + elsewhere + ' on other pages'
            : ''}?{/if}
        Recording files, favorites and other lists stay unchanged.
      </Note>
    {/if}
    {#if failure}{@render retry()}{/if}
    <Layout kind="actions">
      <Button variant="outline" disabled={loading} onclick={() => close(false)}>Cancel</Button>
      <Button variant={naming ? 'default' : 'destructive'} disabled={blocked} onclick={confirm}>
        {loading
          ? 'Please wait…'
          : action === 'create'
            ? include
              ? 'Create and add'
              : 'Create list'
            : action === 'rename'
              ? 'Save name'
              : action === 'delete'
                ? 'Delete list'
                : 'Remove entries'}
      </Button>
    </Layout>
  </Layout>
</Modal>
