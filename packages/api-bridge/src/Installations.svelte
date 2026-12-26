<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    Button,
    Dialog,
    Icon,
    LabelValue,
    Layout,
    Note,
    Panel,
    Select,
    playback,
  } from '@osu-toolbox/ui';
  import { FolderEditor } from './folders.svelte';
  let {
    busy = false,
    scan,
    importFile,
  }: {
    busy?: boolean;
    scan?: (mode?: 'force') => Promise<void>;
    importFile?: () => Promise<void>;
  } = $props();
  const session = new FolderEditor();
  onDestroy(() => session.dispose());
  let client = $state('stable');
  let songs = $state('default');
  let disabled = $derived(busy || !!session.busy);
  // The music browser can add a game folder without leaving this screen.
  function syncSources() {
    if (session.desktop && session.sourceRevision !== playback.revision)
      untrack(() => void session.refreshSources());
  }
  $effect(syncSources);

  let detectButton = $state<HTMLElement | null>(null);
  async function discover(id?: string) {
    if (id) await session.add({ id });
    else await session.detect();
    await tick();
    // An added candidate loses its action. Keep Tab in the detection results.
    if (document.activeElement === document.body) detectButton?.focus({ preventScroll: true });
  }
</script>

<svelte:window onfocus={() => void session.refreshSources()} />
<Panel compact title="Game installations" icon="HardDrive">
  {#snippet action()}
    <Button
      variant="outline"
      size="sm"
      {disabled}
      bind:ref={detectButton}
      onclick={() => discover()}
    >
      <Icon name="Search" />Detect installations
    </Button>
  {/snippet}
  {#if session.detected}
    {#if session.detected.length}
      <Note live>
        Found {session.detected.length}
        {session.detected.length === 1 ? 'installation' : 'installations'} in common locations.
        {#if session.detected.some((candidate) => !candidate.added)}
          Select Add to save a folder.
        {/if}
      </Note>
      {#each session.detected as candidate, i (candidate.id)}
        <Layout kind="pair">
          <Layout kind="tight">
            <strong>osu!{candidate.kind}</strong>
            <LabelValue size="small"><bdi>{candidate.path}</bdi></LabelValue>
          </Layout>
          {#if candidate.added}
            <LabelValue size="small" tone="positive">Already added</LabelValue>
          {:else}
            <Button
              variant="outline"
              size="sm"
              {disabled}
              aria-label={'Add osu!' + candidate.kind + ' installation ' + (i + 1)}
              onclick={() => discover(candidate.id)}
            >
              <Icon name="Plus" />Add
            </Button>
          {/if}
        </Layout>
      {/each}
    {:else}
      <Note live>
        No installations found in common locations. Use Add installation to choose a folder.
      </Note>
    {/if}
  {/if}
  <Note>
    All Toolbox apps share these folders. Choose the folder with scores.db for stable or
    client.realm for lazer.
    {#if importFile}
      Use Import score file for a single stable scores.db, including a renamed copy.
    {/if}
  </Note>
  {#if session.error}<p role="alert">
      {session.error}
    </p>{:else if session.message || session.busy}<Note live>
      {session.busy || session.message}
    </Note>{/if}
  {#if session.sourceError}
    <Layout kind="row">
      <p role="alert">Could not read the installed folders.</p>
      <Button variant="outline" size="sm" {disabled} onclick={() => session.refreshSources()}>
        Try again
      </Button>
    </Layout>
  {:else}
    {#each session.sources as source, i (source.id)}
      <Layout kind="pair">
        <Layout kind="tight">
          <strong>{i + 1} · osu!{source.kind}{source.available ? '' : ' · Unavailable'}</strong>
          <LabelValue size="small"><bdi>{source.path}</bdi></LabelValue>
          {#if source.customSongs}
            <LabelValue size="small" tone="muted">
              Songs · <bdi>{source.songsPath ?? 'Separate folder'}</bdi>
            </LabelValue>
          {/if}
        </Layout>
        <Dialog
          title="Remove this installation?"
          description="All Toolbox apps will stop scanning this folder. Imported scores stay in your library."
          trigger="Remove"
          triggerLabel={'Remove installation ' + (i + 1)}
          {disabled}
          destructive
          confirm="Remove"
          onconfirm={() => session.remove(source.id)}
        >
          <LabelValue size="small"><bdi>{source.path}</bdi></LabelValue>
        </Dialog>
      </Layout>
    {:else}<Note>No installations selected.</Note>{/each}
  {/if}
  <Layout kind="grid">
    <Select
      label="Game client"
      bind:value={client}
      options={[
        { value: 'stable', label: 'osu!stable' },
        { value: 'lazer', label: 'osu!lazer' },
      ]}
    />
    {#if client === 'stable'}
      <Select
        label="Beatmap folder"
        bind:value={songs}
        options={[
          { value: 'default', label: 'Default Songs folder' },
          { value: 'custom', label: 'Choose separately' },
        ]}
      />
    {/if}
  </Layout>
  <Layout kind="row">
    <Button
      variant="outline"
      {disabled}
      onclick={() =>
        session.add({
          kind: client === 'lazer' ? 'lazer' : 'stable',
          customSongs: client === 'stable' && songs === 'custom',
        })}
    >
      <Icon name="FolderOpen" />Add installation
    </Button>
    {#if importFile}
      <Button {disabled} variant="outline" onclick={() => importFile?.()}>Import score file</Button>
    {/if}
    {#if scan && session.sources.length && !session.sourceError}
      <Button {disabled} onclick={() => scan?.()}>Scan scores</Button>
      <Button {disabled} variant="ghost" onclick={() => scan?.('force')}>Force rescan</Button>
    {/if}
  </Layout>
</Panel>
