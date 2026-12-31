<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Field, Layout, Modal, Note, SearchPicker } from '@osu-toolbox/ui';
  import { message } from '@osu-toolbox/module-replay-viewer/studio';
  import { addCounterGroup, type CounterGroup } from './layout';
  import { list, type Summary } from './storage';
  import type { Studio } from './studio.svelte';

  let { s, group, close }: { s: Studio; group: CounterGroup; close: () => void } = $props();
  let copies = $state.raw<Summary[]>([]);
  let target = $state('');
  let name = $state('');
  let loading = $state(true);
  let problem = $state('');
  let closed = false;
  const selected = $derived(copies.find((copy) => copy.id === target));
  const switching = $derived(s.draft && s.draft.id !== target);
  const options = $derived([
    ...copies.map((copy) => ({
      value: copy.id,
      label: copy.name,
      detail:
        (copy.id === s.draft?.id ? 'Current · ' : '') +
        new Date(copy.modified).toLocaleString() +
        ' · ' +
        copy.id.slice(0, 8),
    })),
    { value: '', label: 'New lazer skin' },
  ]);

  onMount(() => {
    name = group.name + ' HUD';
    void prepare();
    return () => {
      closed = true;
    };
  });

  function ensureEditable() {
    if (s.layoutProposal || s.proposal || s.layoutDialogOpen)
      throw Error('Apply or cancel the current preview before adding a counter.');
  }

  async function prepare() {
    try {
      ensureEditable();
      await s.flush();
      copies = (await list()).filter((copy) => copy.client === 'lazer');
      target = copies.find((copy) => copy.id === s.draft?.id)?.id ?? copies[0]?.id ?? '';
      loading = false;
    } catch (error) {
      problem = message(error);
    }
  }

  async function insert() {
    const copy = selected;
    const base = s.draft;
    ensureEditable();
    const source = base ? await s.reviewSave() : undefined;
    if (closed || base !== s.draft) throw Error('The working copy changed. Choose it again.');
    if (!target) {
      await s.create(name, 'lazer');
      if (base === s.draft) throw Error('Open the new working copy and try again.');
    } else {
      if (!copy) throw Error('Choose an available lazer working copy.');
      const stale = 'This skin changed. Close the dialog and review the latest copy.';
      if (source?.id !== copy.id) {
        // Reject an outdated choice before switching away from the active Undo stack.
        const latest = source ? s.summaries : await list();
        if (!latest.some((item) => item.id === copy.id && item.revision === copy.revision))
          throw Error(stale);
        if (closed) return;
        await s.resume(copy.id);
      }
      const current = source?.id === copy.id ? source : await s.reviewSave();
      if (copy.id !== current.id || copy.revision !== current.revision) throw Error(stale);
    }
    ensureEditable();
    if (closed || s.draft?.client !== 'lazer' || (target && target !== s.draft.id))
      throw Error('Choose the lazer working copy again.');
    const next = addCounterGroup(s.draft.files, group);
    s.scene = 'hud';
    s.view = 'edit';
    s.page = 'workspace';
    s.choosingComparison = false;
    s.edit(next.files);
    s.layerId = next.id;
    try {
      await s.flush();
      s.notice = 'Added ' + group.name + ' to the global HUD. Move the group or edit its layers.';
    } finally {
      // A recovery failure leaves the edit available for retry or Undo in Workspace.
      close();
    }
  }

  async function confirm() {
    if (s.busy || loading) return;
    problem = '';
    await s.run(insert);
    problem = s.problem;
  }
</script>

<Modal
  title="Add PP counter"
  description="Choose a lazer working copy to receive the selected counter."
  bind:open={
    () => true,
    (open) => {
      if (!open && !s.busy) close();
    }
  }
>
  <Layout kind="inset">
    <strong>{group.name} · Gameplay HUD · All modes</strong>
    {#if !loading}
      {#if s.draft?.client === 'stable'}
        <Note>osu!stable has fixed HUD positions. Choose or create a lazer skin in Studio.</Note>
      {/if}
      <SearchPicker
        label="Lazer working copy"
        searchLabel="Find a lazer working copy"
        {options}
        disabled={s.busy}
        bind:value={target}
      />
      {#if !target}
        <Field label="Skin name" bind:value={name} disabled={s.busy} />
      {/if}
      {#if switching}
        <Note>
          Switching skins keeps “{s.draft?.name}” in recovery and clears its Undo history.
        </Note>
      {/if}
      <Note>
        Inherited or existing counters can show duplicate values. Undo removes the new group in one
        step.
      </Note>
      {#each group.losses as loss (loss)}
        <Note>{loss}</Note>
      {/each}
    {:else if !problem}
      <Note live>Checking working copies…</Note>
    {/if}
    {#if problem}<Note live>{problem}</Note>{/if}
    <Layout kind="actions">
      <Button variant="ghost" disabled={s.busy} onclick={close}>Cancel</Button>
      <Button disabled={s.busy || loading || (!target && !name.trim())} onclick={confirm}>
        Add to skin
      </Button>
    </Layout>
  </Layout>
</Modal>
