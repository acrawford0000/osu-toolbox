<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Button, FileButton, LabelValue, Layout, Modal, Note } from '@osu-toolbox/ui';
  import type { Pair } from './match';
  import { exportLayout, readLayout, type LayoutFile } from './layout-file';
  import type { Studio } from './studio';

  let {
    view,
    scope,
    group,
    counts,
    blocked,
    add,
  }: {
    view: Studio;
    scope: string;
    group: string;
    counts: Pair<number>;
    blocked: boolean;
    add: (layout: LayoutFile) => void;
  } = $props();

  let trigger = $state<HTMLButtonElement | null>(null);
  let open = $state(false);
  let url = $state('');
  let candidate = $state.raw<LayoutFile>();
  let reading = $state(false);
  let error = $state('');
  let saveError = $state('');
  let context = $state('');
  let generation = 0;
  const current = $derived(scope + ':' + counts.join(':'));
  const unavailable = $derived(blocked || current !== context);
  const mismatch = $derived(candidate?.counts && candidate.counts.some((n, i) => n !== counts[i]));

  function reset() {
    generation++;
    reading = false;
    candidate = undefined;
    error = saveError = '';
    if (url) URL.revokeObjectURL(url);
    url = '';
  }
  onDestroy(reset);
  function show(value: boolean) {
    reset();
    open = value;
    if (!value) return;
    context = current;
    try {
      url = URL.createObjectURL(exportLayout(view.scene, counts, view.boxes, view));
    } catch {
      saveError = 'Could not export this layout. Check its layers and the 128 KiB size limit.';
    }
  }
  async function select(file: File) {
    if (unavailable || reading) return;
    const request = ++generation;
    reading = true;
    candidate = undefined;
    error = '';
    try {
      const result = await readLayout(file);
      if (request === generation && !unavailable) candidate = result;
    } catch (reason) {
      if (request === generation)
        error = reason instanceof Error ? reason.message : 'Could not read this layout.';
    } finally {
      if (request === generation) reading = false;
    }
  }
  function confirm() {
    if (!candidate || unavailable || mismatch || reading) return;
    add(candidate);
    show(false);
  }
</script>

<Button variant="outline" size="sm" bind:ref={trigger} onclick={() => show(true)}>
  Layout files
</Button>
<Modal
  title="Layout files"
  description="Share one scene layout or add a new scene to private preview."
  bind:open={() => open, show}
  returnFocus={() => trigger}
>
  <Layout kind="inset">
    <Layout kind="compact">
      <LabelValue>Export {view.scene} layout · {group}</LabelValue>
      <Note>
        Shares the current scene’s layers, positions, locks, font, colors, gradients and motion.
        Excludes names, text, media, scores, chat messages and pool data.
      </Note>
      {#if saveError}<Note live>{saveError}</Note>
      {:else if url}
        <Layout kind="row">
          <Button
            size="sm"
            variant="outline"
            href={url}
            download={'Toolbox ' + view.scene + ' layout.json'}
          >
            Download layout (JSON)
          </Button>
        </Layout>
      {/if}
    </Layout>
    <Layout kind="compact">
      <LabelValue>Import as a new scene</LabelValue>
      <Note>
        Choose a Toolbox layout up to 128 KiB. Review it here before adding it to {group}. Other
        scenes and your device save stay unchanged.
      </Note>
      <Layout kind="row">
        <FileButton
          label="Choose layout file"
          accept=".json,application/json"
          disabled={unavailable || reading}
          {select}
        />
      </Layout>
      {#if unavailable}
        <Note live>
          Stop capture, disconnect scores and return to the scoreboard before importing. Reopen
          Layout files after changing layouts.
        </Note>
      {:else if reading}
        <Note live>Checking layout…</Note>
      {:else if error}
        <Note live>{error}</Note>
      {:else if candidate}
        <Note live>
          {candidate.kind} · {Object.keys(candidate.boxes).length} layers · {candidate.style.face} · {candidate
            .style.motion}{candidate.counts ? ' · ' + candidate.counts.join('v') : ''}
        </Note>
        {#if mismatch}
          <Note live>Match the player counts in the editor before importing this layout.</Note>
        {:else}
          <Note>
            The new scene uses independent branding. Chat starts hidden. Review the preview before
            showing it.
          </Note>
          <Layout kind="row">
            <Button size="sm" onclick={confirm}>Add to preview</Button>
            <Button size="sm" variant="outline" onclick={() => show(false)}>Cancel</Button>
          </Layout>
        {/if}
      {/if}
    </Layout>
  </Layout>
</Modal>
