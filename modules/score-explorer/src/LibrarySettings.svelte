<script lang="ts">
  import { Button, Dialog, Icon, Layout, Note, PageHeader, Panel, Select } from '@osu-toolbox/ui';
  import ApiSettings from '@osu-toolbox/api-bridge/settings';
  import type { LibrarySession } from './library.svelte';
  let { session }: { session: LibrarySession } = $props();
  let client = $state('stable');
  let songs = $state('default');
  let disabled = $derived(!!session.busy);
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
      <Note>
        Choose the folder with scores.db for stable or client.realm for lazer. A scan only reads
        your game files.
      </Note>
      {#each session.sources as source, i (i)}
        <Layout kind="between">
          <strong>
            {i + 1} · osu!{source.kind}{source.customSongs
              ? ' · Separate Songs folder'
              : ''}{source.available === false ? ' · Unavailable' : ''}
          </strong>
          <Dialog
            title="Remove this installation?"
            description="This stops future scans of this folder. Imported scores stay in your library."
            trigger="Remove"
            triggerLabel={'Remove installation ' + (i + 1)}
            {disabled}
            destructive
            confirm="Remove"
            onconfirm={() => session.remove(i)}
          />
        </Layout>
      {:else}<Note>No installations selected.</Note>{/each}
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
        {#if session.sources.length}
          <Button {disabled} onclick={() => session.scan()}>Scan scores</Button>
          <Button {disabled} variant="ghost" onclick={() => session.scan('force')}>
            Force rescan
          </Button>
        {/if}
      </Layout>
    </Panel>
    <Panel title="Score library" icon="Disc3">
      <Note>
        Each desktop app keeps its own imported scores. You can also open a saved Score Explorer
        library read-only. Close the original app before choosing library.sqlite.
      </Note>
      <Layout kind="row">
        <Button {disabled} onclick={() => session.open('managed')}>Open imported scores</Button>
        <Button {disabled} variant="outline" onclick={() => session.open('closed')}>
          Open library
        </Button>
      </Layout>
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
          Close library
        </Button>{/if}
    </Panel>
  </Layout>
{/if}
<ApiSettings />
