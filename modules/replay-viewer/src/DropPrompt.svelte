<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { Button, Layout, Modal, Note, Select } from '@osu-toolbox/ui';
  import type { DropOffer, Viewer } from './model';
  import { message, type Player } from './player.svelte';

  let {
    viewer,
    p,
    onoffer,
    studio,
    assets,
  }: {
    viewer: Viewer;
    p: Player;
    onoffer?: () => void;
    studio?: {
      busy: boolean;
      dialogOpen: boolean;
      draft?: string;
      replay: (token: number) => void;
      skin: (token: number, target: 'stable' | 'lazer') => void;
    };
    assets?: Snippet<[string[], (run: (token: number) => void) => void, boolean]>;
  } = $props();

  let offer = $state.raw<DropOffer>();
  let second = $state(false);
  let target = $state('stable');
  const busy = $derived(p.pending || p.skinBusy || !!studio?.busy);
  const title = $derived(
    studio?.dialogOpen
      ? 'Another dialog is open'
      : offer?.kind === 'unsupported'
        ? 'Unsupported drop'
        : offer && 'names' in offer
          ? studio?.draft
            ? 'Add files to draft?'
            : 'Save files to Toolbox uploads?'
          : offer?.kind === 'replay'
            ? second
              ? 'Load as replay B?'
              : 'Load replay?'
            : studio
              ? 'Open skin in Skin Studio?'
              : 'Apply skin?',
  );

  function dismiss() {
    if (offer && 'token' in offer) void viewer.discard(offer.token).catch(() => {});
    offer = undefined;
  }

  function accept(run: (token: number) => void) {
    if (busy || !offer || !('token' in offer)) return;
    const token = offer.token;
    offer = undefined;
    run(token);
  }

  function open() {
    if (offer?.kind === 'replay') {
      accept(studio?.replay ?? ((token) => void p.load(() => viewer.drop(token), second)));
    } else if (offer?.kind === 'skin' || offer?.kind === 'folder') {
      accept((token) => {
        if (studio) studio.skin(token, target === 'lazer' ? 'lazer' : 'stable');
        else void p.importSkin(() => viewer.skinDrop(token));
      });
    }
  }

  // Mounted only inside the visible app. A late subscription cannot reactivate
  // a screen the user has already left.
  onMount(() => {
    const editor = !!studio;
    let done = false;
    let unsubscribe: (() => void) | undefined;
    void viewer
      .listen((drop) => {
        if (done) return;
        if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
        onoffer?.();
        dismiss();
        second = !editor && p.page === 'viewer' && p.layout === 'compare' && !!p.map;
        target = 'stable';
        offer = drop;
      })
      .then((fn) => {
        if (done) return fn();
        unsubscribe = fn;
        return viewer.dropActive(true);
      })
      .catch((error) => {
        if (!done) p.problem = message(error);
      });
    return () => {
      done = true;
      dismiss();
      unsubscribe?.();
      if (unsubscribe) void viewer.dropActive(false).catch(() => {});
    };
  });

  function browserDrop(event: DragEvent) {
    if (!event.dataTransfer?.types.includes('Files')) return;
    event.preventDefault();
    if (event.type === 'drop') p.problem = 'Open the desktop app to drop local files.';
  }
</script>

<svelte:window onpopstate={dismiss} ondragover={browserDrop} ondrop={browserDrop} />
<Modal
  bind:open={
    () => !!offer,
    (value) => {
      if (!value) dismiss();
    }
  }
  {title}
  description="Review the dropped files before opening them."
>
  {#if offer}
    <Layout kind="inset">
      {#if studio?.dialogOpen}
        <Note>Finish or cancel the open dialog, then drop your files again.</Note>
        <Button variant="outline" onclick={dismiss}>Dismiss</Button>
      {:else if offer.kind === 'unsupported'}
        <Note>
          Drop one replay (.osr), skin (.osk) or skin folder at a time.
          {#if studio}You can also drop up to 128 PNG, JPG, WebP, WAV, OGG or MP3 files together.
          {:else}Use Skin Studio for individual images and sounds.{/if}
        </Note>
        <Button variant="outline" onclick={dismiss}>Dismiss</Button>
      {:else if 'names' in offer}
        <Note>{offer.names.join(' · ')}</Note>
        {@render assets?.(offer.names, accept, busy)}
        <Button variant="ghost" onclick={dismiss}>Cancel</Button>
      {:else}
        <strong>{offer.name}</strong>
        {#if offer.kind !== 'replay' && studio}
          <Note>
            Open a working copy with all files. The original will stay unchanged. Skins with lazer
            metadata open as lazer.
          </Note>
          <Select
            label="Import target"
            options={[
              { label: 'Import for stable', value: 'stable' },
              { label: 'Import for lazer', value: 'lazer' },
            ]}
            bind:value={target}
          />
        {:else}
          <Note>
            {offer.kind !== 'replay'
              ? 'Apply this skin to the viewer without changing the replay position.'
              : studio
                ? studio.draft
                  ? 'Replace the preview for ' +
                    studio.draft +
                    '. Your skin edits will stay unchanged.'
                  : 'Load this replay for preview. Open or create a skin to watch it.'
                : second
                  ? 'Compare this recording with replay A on the same difficulty.'
                  : p.replay
                    ? 'Replace the current replay and start from the beginning.'
                    : 'Open this recording and find its beatmap in your installations.'}
          </Note>
        {/if}
        <Layout kind="actions">
          <Button variant="outline" onclick={dismiss}>Cancel</Button>
          <Button disabled={busy} onclick={open}>
            {offer.kind !== 'replay'
              ? studio
                ? 'Open skin'
                : 'Apply skin'
              : second
                ? 'Load replay B'
                : 'Load replay'}
          </Button>
        </Layout>
      {/if}
    </Layout>
  {/if}
</Modal>
