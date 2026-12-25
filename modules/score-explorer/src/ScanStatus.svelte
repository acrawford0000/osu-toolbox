<script lang="ts">
  import { Button, Layout, Note, Panel, StateView } from '@osu-toolbox/ui';
  import type { LibrarySession } from './library.svelte';
  let { session }: { session: LibrarySession } = $props();
  let scan = $derived(session.progress?.scan);
  let calc = $derived(session.progress?.calculation);
</script>

{#if session.error}
  <StateView kind="error" title="Couldn’t finish the library operation" description={session.error}>
    {#snippet action()}<Layout kind="row">
        {#if session.canRetry}<Button
            variant="outline"
            onclick={() => session.again()}
            disabled={!!session.busy}
          >
            Try again
          </Button>{/if}
        <Button
          variant="ghost"
          onclick={() => {
            session.error = '';
          }}
        >
          Dismiss
        </Button>
      </Layout>{/snippet}
  </StateView>
{/if}
{#if session.current?.kind === 'managed' && session.progress?.peerBusy}
  <Note live>
    Another Toolbox app is updating your scores. You can keep browsing while it finishes.
  </Note>
{/if}
{#if session.message}<Note live>{session.message}</Note>{/if}
{#if session.busy === 'Scanning scores' || ['running', 'paused', 'cancelling'].includes(scan?.phase ?? '')}
  <Panel title="Scanning scores" icon="RefreshCw">
    <Note live>
      {#if scan?.phase === 'cancelling'}
        Cancelling scan…
      {:else if scan?.folder && scan.folders && scan.stage}
        Folder {scan.folder} of {scan.folders} · {scan.stage}
        {#if scan.total > 0}
          · {scan.processed.toLocaleString()} of {scan.total.toLocaleString()}
        {:else if scan.processed > 0}
          · {scan.processed.toLocaleString()} processed
        {/if}
      {:else}
        Preparing scan…
      {/if}
    </Note>
    <Layout kind="row">
      {#if scan?.phase === 'paused'}<Button onclick={() => session.control('resume')}>
          Resume scan
        </Button>
      {:else}<Button
          variant="outline"
          onclick={() => session.control('pause')}
          disabled={scan?.phase !== 'running'}
        >
          Pause scan
        </Button>{/if}
      <Button
        variant="outline"
        onclick={() => session.control('cancel')}
        disabled={scan?.phase === 'cancelling'}
      >
        Cancel scan
      </Button>
    </Layout>
  </Panel>
{:else if session.busy}
  <StateView
    kind="loading"
    title={session.busy + '…'}
    description="Your original files are unchanged."
  >
    {#snippet action()}{#if session.busy === 'Opening library'}<Button
          variant="outline"
          onclick={() => session.stopOpening()}
        >
          Cancel
        </Button>{/if}{/snippet}
  </StateView>
{:else if scan?.phase === 'interrupted'}
  <Panel title="A scan was interrupted">
    <Layout kind="row">
      <Button onclick={() => session.scan('resume')}>Resume scan</Button><Button
        variant="outline"
        onclick={() => session.control('discard')}
      >
        Discard pending scan
      </Button>
    </Layout>
  </Panel>
{:else if calc && (calc.running || ['paused', 'cancelled', 'failed'].includes(calc.phase)) && (session.settings || session.current?.kind === 'managed')}
  <Layout kind="between">
    <Note live>
      Performance calculation · {calc.phase} · {calc.processed} of {calc.total} · {calc.unavailable} unavailable
    </Note>
    <Layout kind="row">
      {#if calc.running}
        <Button variant="outline" onclick={() => session.control('pause', true)}>
          Pause calculation
        </Button>
        <Button variant="outline" onclick={() => session.control('cancel', true)}>
          Cancel calculation
        </Button>
      {:else}
        <Button onclick={() => session.control('resume', true)}>Resume calculation</Button>
      {/if}
    </Layout>
  </Layout>
{/if}
