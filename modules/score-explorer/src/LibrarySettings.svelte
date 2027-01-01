<script lang="ts">
  import { Button, Icon, Layout, Note, PageHeader, Panel } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import Installations from '@osu-toolbox/api-bridge/installations';
  import PlayerNames from './PlayerNames.svelte';
  import type { LibrarySession } from './library.svelte';
  let { session }: { session: LibrarySession } = $props();
  let disabled = $derived(
    !!session.busy ||
      !!session.progress?.peerBusy ||
      ['running', 'paused', 'cancelling'].includes(session.progress?.scan.phase ?? ''),
  );
  let last = $derived(session.progress?.lastScan);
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
<GlobalSettings>
  {#snippet installations()}
    {#if session.desktop}
      <Installations
        busy={disabled}
        scan={session.choices.length ? undefined : (mode) => session.scan(mode)}
        importFile={session.choices.length || !session.desktop.importFile
          ? undefined
          : () => session.scan('file')}
      />
    {/if}
  {/snippet}
</GlobalSettings>
{#if session.desktop}
  <Panel compact title="Score library" icon="Disc3">
    {#snippet action()}
      <Layout kind="row">
        {#if !session.choices.length && session.current?.kind !== 'managed'}
          <Button {disabled} onclick={() => session.open('managed')}>Open imported scores</Button>
        {/if}
        {#if session.current}
          <Button {disabled} variant="outline" onclick={() => session.close()}>
            {session.current.sample ? 'Close sample' : 'Close library'}
          </Button>
        {/if}
      </Layout>
    {/snippet}
    <Note>
      Your library is a local index of scores shared by Score Explorer and Toolbox. Linked stable
      and lazer copies of the same play appear once. Closing the library keeps your scores and
      folders. Choose <strong>Open imported scores</strong> to return without scanning again.
    </Note>
    {#if last}
      <strong>Last scan · {new Date(last.finishedAt).toLocaleString()}</strong>
      <Note>
        {last.cancelled ? 'Stopped · ' : ''}{last.elapsedMs.toLocaleString()} ms ·
        {last.completed.toLocaleString()} folders checked · {last.skippedFolders.toLocaleString()} skipped
        <br />
        {last.newScores.toLocaleString()} new scores · {last.unchanged.toLocaleString()} unchanged in
        updated folders · {last.calculated.toLocaleString()} calculations · {last.errors.toLocaleString()}
        errors
      </Note>
    {/if}
    {#if session.current?.kind === 'managed'}
      <strong>Performance calculator</strong>
      {#if session.current.calculator === 'rosu'}
        <Note>
          This shared library still uses rosu-pp. Switching to Lazer 2026 keeps your scores. PP and
          stars may be unavailable until the exact map is installed and recalculated. You can’t
          switch back here.
        </Note>
        <Layout kind="row">
          <Button {disabled} onclick={() => session.useLazer()}>Use Lazer 2026</Button>
        </Layout>
      {:else}
        <Note>Lazer 2026 calculates PP and stars for installed maps.</Note>
      {/if}
    {/if}
  </Panel>
  {#if session.current?.kind === 'managed'}
    <PlayerNames {session} summary={session.current.summary} />
  {/if}
{:else if session.current?.sample}
  <Panel title="Sample scores" icon="Disc3">
    <Button {disabled} variant="outline" onclick={() => session.close()}>Close sample</Button>
  </Panel>
{/if}
