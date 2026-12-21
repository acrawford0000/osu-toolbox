<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Button, Field, Layout, Modal, Note, Select } from '@osu-toolbox/ui';
  import { modes, message } from '@osu-toolbox/module-replay-viewer/studio';
  import type { Studio } from './studio.svelte';
  import { applyLayout, captureLayout, layers } from './layout';
  import {
    listLayouts,
    readStoredLayout,
    removeLayout,
    storeLayout,
    type LayoutPreset,
  } from './storage';

  let { s }: { s: Studio } = $props();
  const scenes = {
    hud: 'Gameplay HUD',
    playfield: 'Playfield',
    'song-select': 'Song select',
    results: 'Results (reference)',
  };
  const allModes = $derived(s.scene === 'song-select' || s.scene === 'results');
  const mode = $derived(allModes ? 0 : s.mode);
  const scope = $derived(
    scenes[s.scene] + ' · ' + (allModes ? 'All modes' : 'Global and ' + modes[mode]),
  );

  let items = $state.raw<LayoutPreset[]>([]);
  let selected = $state('');
  let name = $state('');
  let confirm = $state<'remove' | 'overwrite'>();
  let busy = $state(false);
  let error = $state('');
  let disposed = false;
  const current = $derived(items.find((item) => item.id === selected));
  const match = $derived(
    items.find((item) => item.name.toLowerCase() === name.trim().normalize().toLowerCase()),
  );
  const review = $derived(s.layoutReview);
  onDestroy(() => {
    disposed = true;
    s.layoutDialogOpen = false;
    s.layoutProposal = undefined;
  });
  async function run(work: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await work();
    } catch (cause) {
      error = message(cause);
    } finally {
      busy = false;
    }
  }
  async function refresh() {
    const list = await listLayouts();
    items = list
      .filter((item) => item.mode === mode && item.scene === s.scene)
      .sort((a, b) => a.name.localeCompare(b.name));
    selected = items[0]?.id ?? '';
  }
  function show() {
    s.layoutDialogOpen = true;
    name = '';
    confirm = undefined;
    void run(refresh);
  }
  async function save() {
    if (match && confirm !== 'overwrite') {
      confirm = 'overwrite';
      return;
    }
    const label = name.trim().normalize();
    await storeLayout(label, mode, s.scene, captureLayout(s.draft!.files, mode, s.scene), match);
    if (disposed) return;
    s.layoutDialogOpen = false;
    s.notice = 'Saved layout “' + label + '”. Open another lazer skin in this scene to reuse it.';
  }
  async function remove() {
    if (!current) return;
    await removeLayout(current);
    confirm = undefined;
    await refresh();
  }
  async function preview() {
    if (!current || !s.draft) return;
    const source = current,
      base = s.draft,
      scene = s.scene,
      ruleset = s.mode;
    const files = await readStoredLayout(source);
    if (
      disposed ||
      !s.layoutDialogOpen ||
      base !== s.draft ||
      scene !== s.scene ||
      ruleset !== s.mode
    )
      return;
    const next = applyLayout(base.files, files, ruleset, scene);
    if (!layers(next, ruleset, scene).length) throw Error('This layout has no visible layers.');
    s.view = 'play';
    s.layoutProposal = { base, mode: ruleset, scene, files: next, label: source.name };
    s.notice = '';
    s.layoutDialogOpen = false;
  }
</script>

{#if review}
  <Layout kind="row">
    <strong>Preview only · {review.label}</strong>
    <Note>
      Replaces {scope} in {review.base.name}. Global layers affect all modes. Other scenes stay
      unchanged.
    </Note>
    <Button
      size="sm"
      variant="outline"
      onclick={() => {
        s.layoutProposal = undefined;
        s.view = 'edit';
      }}
    >
      Cancel preview
    </Button>
    <Button
      size="sm"
      disabled={s.busy || s.preparing || s.p.skin.proposed !== review.label || !!s.previewError}
      onclick={() => {
        if (!review || review.base !== s.draft) return;
        const { label, files } = review;
        s.edit(files);
        s.layerId = '';
        s.view = 'edit';
        s.notice = 'Applied layout “' + label + '”. Undo restores the previous layout.';
      }}
    >
      Apply layout
    </Button>
  </Layout>
{:else}
  <Button size="sm" variant="outline" disabled={s.busy} onclick={show}>Saved layouts</Button>
{/if}
<Modal title="Saved layouts" description={scope} bind:open={s.layoutDialogOpen}>
  <Layout kind="inset">
    {#if error}<Note live>{error}</Note>{/if}
    {#if confirm}
      <strong>
        {confirm === 'remove' ? 'Delete' : 'Overwrite'} “{confirm === 'remove'
          ? current?.name
          : match?.name}”?
      </strong>
      <Note>
        {confirm === 'remove'
          ? 'Existing skins keep their layers. This removes the saved layout from Studio.'
          : 'The current layout will replace the saved version. Skins using it stay unchanged.'}
      </Note>
      <Layout kind="actions">
        <Button disabled={busy} variant="outline" onclick={() => (confirm = undefined)}>
          Cancel
        </Button>
        <Button
          disabled={busy}
          variant="destructive"
          onclick={() => run(confirm === 'remove' ? remove : save)}
        >
          {confirm === 'remove' ? 'Confirm delete' : 'Confirm overwrite'}
        </Button>
      </Layout>
    {:else}
      {#if items.length}
        <Select
          label="Layout to preview"
          options={items.map((item) => ({ label: item.name, value: item.id }))}
          bind:value={selected}
          disabled={busy}
        />
        <Layout kind="row">
          <Button disabled={busy || !current} onclick={() => run(preview)}>Preview layout</Button>
          <Button variant="ghost" disabled={busy || !current} onclick={() => (confirm = 'remove')}>
            Delete layout
          </Button>
        </Layout>
      {:else if !busy}
        <Note>
          No saved layouts for this scene yet. Save one here to reuse in another lazer skin.
        </Note>
      {/if}
      <strong>Save current layout</strong>
      <Note>
        Includes anchors, positions, colors, fonts and linked images. Player names and flags stay
        dynamic.
      </Note>
      <Field label="Layout name" placeholder="Recording HUD" bind:value={name} disabled={busy} />
      <Layout kind="actions">
        <Button variant="outline" disabled={busy} onclick={() => (s.layoutDialogOpen = false)}>
          Done
        </Button>
        <Button disabled={busy || !name.trim()} onclick={() => run(save)}>Save layout</Button>
      </Layout>
    {/if}
  </Layout>
</Modal>
