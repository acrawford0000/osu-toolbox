<script lang="ts">
  import { tick } from 'svelte';
  import { AppShell, PageHeader, ToolCard, Button, Icon, Dialog, Note } from '@osu-toolbox/ui';
  import { library } from '@osu-toolbox/score-bridge';
  import ScoreExplorer from '@osu-toolbox/module-score-explorer';
  import { version } from '../package.json';
  let active = $state(location.hash === '#score-explorer');

  async function navigate() {
    active = location.hash === '#score-explorer';
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
</script>

<svelte:window onhashchange={navigate} />
<svelte:head><title>{active ? 'Score Explorer · ' : ''}osu! Toolbox</title></svelte:head>

<AppShell>
  {#snippet actions()}
    {#if active}<Button href="#tools" variant="outline"><Icon name="Blocks" />Tools</Button>{/if}
  {/snippet}
  {#if !active}
    <PageHeader title="Tools">
      {#snippet actions()}
        <Dialog trigger="About" icon="Info" title="osu! Toolbox" description={'Version ' + version}>
          <p>A desktop home for tools that work with osu!stable and osu!lazer.</p>
          <Note>Libraries stay on this device. Score Explorer reads only the file you choose.</Note>
        </Dialog>
      {/snippet}
    </PageHeader>
    <ToolCard
      title="Score Explorer"
      icon="ChartNoAxesCombined"
      description="Find near misses, compare personal bests and follow your progress across osu!stable and osu!lazer."
    >
      {#snippet actions()}<Button href="#score-explorer">
          Open Score Explorer<Icon name="ArrowRight" />
        </Button>{/snippet}
    </ToolCard>
  {/if}
  <div hidden={!active}>
    <ScoreExplorer {library} title="Score Explorer" visible={active} />
  </div>
</AppShell>
