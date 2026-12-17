<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    Button,
    Dialog,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    Panel,
    Select,
    playback,
  } from '@osu-toolbox/ui';
  import ApiSettings from '@osu-toolbox/api-bridge/settings';
  import PlayerNames from './PlayerNames.svelte';
  import type { LibrarySession } from './library.svelte';
  let { session }: { session: LibrarySession } = $props();
  let client = $state('stable');
  let songs = $state('default');
  let disabled = $derived(!!session.busy);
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

<PageHeader title="Library & settings">
  {#snippet actions()}<Button
      variant="outline"
      onclick={() => {
        session.settings = false;
        void session.focus();
      }}
    >
      <Icon name="ArrowLeft" />Back to scores
    </Button>{/snippet}
</PageHeader>
{#if session.desktop}
  <Layout kind="grid">
    <Panel title="Game installations" icon="HardDrive">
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
        Choose the folder with scores.db for stable or client.realm for lazer. A scan only reads
        your game files.
      </Note>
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
              description="This stops future scans of this folder. Imported scores stay in your library."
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
        {#if session.sources.length && !session.sourceError}
          <Button {disabled} onclick={() => session.scan()}>Scan scores</Button>
          <Button {disabled} variant="ghost" onclick={() => session.scan('force')}>
            Force rescan
          </Button>
        {/if}
      </Layout>
    </Panel>
    <Panel title="Score library" icon="Disc3">
      <Note>
        Your library is a local index of scores from all scanned folders. Linked stable and lazer
        copies of the same play appear once. Closing the library keeps your scores and folders.
        Choose <strong>Open imported scores</strong> to return without scanning again.
      </Note>
      {#if session.current?.kind !== 'managed'}
        <Button {disabled} onclick={() => session.open('managed')}>Open imported scores</Button>
      {/if}
      {#if session.current?.kind === 'managed'}
        <strong>Performance calculator</strong>
        <Layout kind="row">
          {#each ['lazer', 'rosu'] as engine (engine)}
            <Button
              {disabled}
              aria-pressed={session.current.calculator === engine}
              variant={session.current.calculator === engine ? 'default' : 'outline'}
              onclick={() => session.calculator(engine === 'lazer' ? 'lazer' : 'rosu')}
            >
              {engine === 'lazer' ? 'Lazer 2026' : 'rosu-pp'}
            </Button>
          {/each}
        </Layout>
      {/if}
      {#if session.current}<Button {disabled} variant="outline" onclick={() => session.close()}>
          {session.current.sample ? 'Close sample' : 'Close library'}
        </Button>{/if}
    </Panel>
  </Layout>
  {#if session.current?.kind === 'managed'}
    <PlayerNames {session} summary={session.current.summary} />
  {/if}
{:else if session.current?.sample}
  <Panel title="Sample scores" icon="Disc3">
    <Button {disabled} variant="outline" onclick={() => session.close()}>Close sample</Button>
  </Panel>
{/if}
<ApiSettings />
