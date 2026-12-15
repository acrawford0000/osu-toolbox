<script lang="ts">
  import { AppShell, PageHeader, Welcome, Dialog, Note } from '@osu-toolbox/ui';
  import { version } from '../package.json';
</script>

<AppShell>
  <PageHeader title="Tools">
    {#snippet actions()}
      <Dialog trigger="About" icon="Info" title="osu! Toolbox" description={'Version ' + version}>
        <p>A desktop home for tools that work with osu!stable and osu!lazer.</p>
        <Note>
          This build contains the shell only. It does not read your game files or contact a server.
        </Note>
      </Dialog>
    {/snippet}
  </PageHeader>
  <Welcome
    title="No tools yet"
    description="Tools will appear here as they’re added to the Toolbox."
  />
</AppShell>
