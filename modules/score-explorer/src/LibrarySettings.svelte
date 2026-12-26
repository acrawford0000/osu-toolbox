<script lang="ts">
  import { Button, Icon, Layout, Note, PageHeader, Panel } from '@osu-toolbox/ui';
  import ApiSettings from '@osu-toolbox/api-bridge/settings';
  import Installations from '@osu-toolbox/api-bridge/installations';
  import AppUpdates from '@osu-toolbox/api-bridge/updates';
  import PerformanceSettings from '@osu-toolbox/api-bridge/performance';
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
<PerformanceSettings />
{#if session.desktop}
  <Layout kind="duo">
    <Installations
      busy={disabled}
      scan={session.choices.length ? undefined : (mode) => session.scan(mode)}
      importFile={session.choices.length || !session.desktop.importFile
        ? undefined
        : () => session.scan('file')}
    />
    <Panel compact title="Score library" icon="Disc3">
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
      {#if !session.choices.length && session.current?.kind !== 'managed'}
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
<AppUpdates settings />
<ApiSettings />
