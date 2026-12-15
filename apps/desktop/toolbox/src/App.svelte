<script lang="ts">
  import { tick } from 'svelte';
  import { AppShell, PageHeader, ToolCard, Button, Icon, Dialog, Note } from '@osu-toolbox/ui';
  import { library } from '@osu-toolbox/score-bridge';
  import ScoreExplorer from '@osu-toolbox/module-score-explorer';
  import ApiSettings from '@osu-toolbox/api-bridge/settings';
  import { version } from '../package.json';
  let hash = $state(location.hash);
  let active = $derived(hash === '#score-explorer');
  let previous = 0;

  async function navigate() {
    if (active) previous = window.scrollY;
    hash = location.hash;
    await tick();
    document.getElementById('main')?.focus({ preventScroll: true });
    window.scrollTo(0, active ? previous : 0);
  }
</script>

<svelte:window onhashchange={navigate} />
<svelte:head><title>{active ? 'Score Explorer · ' : ''}osu! Toolbox</title></svelte:head>

{#if !active}
  <AppShell>
    {#snippet actions()}
      {#if hash === '#api'}
        <Button href="#tools" variant="outline"><Icon name="ArrowLeft" />Back to Toolbox</Button>
      {:else}
        <Button href="#api" variant="ghost"><Icon name="KeyRound" />API settings</Button>
      {/if}
    {/snippet}
    {#if hash === '#api'}
      <PageHeader
        title="API settings"
        description="Manage one osu! connection for all your Toolbox programs."
      />
      <ApiSettings />
    {:else}
      <PageHeader title="Tools">
        {#snippet actions()}
          <Dialog
            trigger="About"
            icon="Info"
            title="osu! Toolbox"
            description={'Version ' + version}
          >
            <p>A desktop home for tools that work with osu!stable and osu!lazer.</p>
            <Note>Local libraries stay on this device. Online features are optional.</Note>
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
  </AppShell>
{/if}
<ScoreExplorer {library} visible={active}>
  {#snippet shell(rail, footer, body)}
    <AppShell name="Score Explorer" {rail} {footer}>
      {#snippet actions()}<Button href="#tools" variant="outline" size="sm">
          <Icon name="ArrowLeft" />Back to Toolbox
        </Button>{/snippet}
      {@render body()}
    </AppShell>
  {/snippet}
</ScoreExplorer>
