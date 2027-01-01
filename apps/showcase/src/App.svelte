<script lang="ts">
  import {
    AppShell,
    MediaControl,
    VolumeOverlay,
    ReplayWorkspace,
    InputLights,
    WaveformAlign,
    PreviewGrid,
    SkinRow,
    InputTimeline,
    PreviewWindow,
    ReplayTransport,
    Brand,
    ToolCard,
    Select,
    Metrics,
    NavItem,
    PageHeader,
    Panel,
    Swatches,
    Layout,
    Note,
    Welcome,
    Dialog,
    Button,
    Icon,
    StateView,
  } from '@osu-toolbox/ui';
  import Controls from './Controls.svelte';
  import HomeExamples from './HomeExamples.svelte';
  import History from './History.svelte';
  import Workspace from './Workspace.svelte';

  const pages = [
    { id: 'components', name: 'Components', icon: 'Blocks' },
    { id: 'patterns', name: 'Patterns', icon: 'Layers' },
    { id: 'tokens', name: 'Tokens', icon: 'Palette' },
    { id: 'history', name: 'History', icon: 'ChartLine' },
  ] as const;
  let hash = $state(location.hash);
  let page = $derived(pages.find((p) => '#' + p.id === hash) ?? pages[0]);
  let retried = $state(false);
  let demo = $state('Library');
  let demoTime = $state(4);
  let demoEffects = $state(0.8);
  let demoVolume = $state(0.6);
</script>

<svelte:window
  onhashchange={() => {
    hash = location.hash;
  }}
/>
<svelte:head><title>{page.name} · osu! Toolbox UI</title></svelte:head>

<AppShell name="Toolbox UI">
  {#snippet navigation()}
    {#each pages as item (item.id)}
      <NavItem href={'#' + item.id} current={item === page} icon={item.icon}>{item.name}</NavItem>
    {/each}
  {/snippet}
  {#if page.id === 'history'}
    <History />
    <HomeExamples />
  {:else if page.id === 'components'}
    <Controls />
  {:else if page.id === 'patterns'}
    <PageHeader
      title="Patterns"
      description="Use the same feedback for the same outcome across programs."
    />
    <Layout kind="grid">
      <Panel title="Loading">
        <StateView kind="loading" title="Loading items" description="Preparing a preview…" />
      </Panel>
      <Panel title="Recovery">
        <StateView
          kind={retried ? 'empty' : 'error'}
          title={retried ? 'No items' : 'Couldn’t load items'}
          description={retried ? 'The list loaded successfully.' : 'The source was unavailable.'}
        >
          {#snippet action()}
            <Button variant={retried ? 'outline' : 'default'} onclick={() => (retried = !retried)}>
              {#if retried}Reset example{:else}<Icon name="Redo2" />Try again{/if}
            </Button>
          {/snippet}
        </StateView>
      </Panel>
    </Layout>
    <Workspace />
    <Panel title="Program identity">
      <Layout kind="between">
        <Brand name={demo} />
        <Select
          label="Program"
          options={['Library', 'Collections'].map((value) => ({ value, label: value }))}
          bind:value={demo}
        />
      </Layout>
    </Panel>
    <ToolCard
      title={demo}
      description="Give the program one clear next action in the launcher."
      icon="Layers"
    >
      {#snippet actions()}<Button href="#components">
          Browse components<Icon name="ArrowRight" />
        </Button>{/snippet}
    </ToolCard>
    <Metrics
      items={[
        { label: 'Matching items', value: '24' },
        { label: 'Reviewed', value: '21' },
        { label: 'Pending', value: '3' },
        { label: 'Progress', value: '87.5%', note: '21 of 24' },
      ]}
    />
    <Welcome
      title="No tools yet"
      description="Tools will appear here as they’re added to the Toolbox."
    >
      {#snippet action()}
        <Dialog
          trigger="About this pattern"
          icon="Info"
          title="First launch"
          description="Explain what belongs here and give the next available action."
        />
      {/snippet}
    </Welcome>
    <details>
      <summary>Playback and timeline controls</summary>
      <VolumeOverlay bind:music={demoVolume} bind:effects={demoEffects} />
      <MediaControl label="Sample volume" bind:value={demoVolume} />
      <ReplayWorkspace
        position={demoTime}
        duration={12}
        fullscreenTimeline
        difficulty={[0, 0.1, 0.23, 0.04, 0.52, 0.2, 0.85, 0.61, 0.35, 1, 0.22, 0]}
        bind:volume={demoVolume}
        format={(v) => v.toFixed(1) + ' s'}
        seek={(n) => (demoTime = n)}
        scrub={() => {}}
        jump={() => (demoTime = 7)}
        markers={[
          { time: 4, kind: 'break', name: 'Slider break' },
          { time: 7, kind: 'miss', name: 'Miss 1' },
        ]}
      >
        {#snippet controls()}<Button onclick={() => (demoTime = 0)}>Restart</Button>{/snippet}
      </ReplayWorkspace>
      <InputLights
        items={[
          { label: 'Don L', active: true },
          { label: 'Rim R', active: false },
        ]}
      />
      <WaveformAlign
        a={[0, 1, 0, 0.4, 0]}
        b={[0, 0, 1, 0, 0.4]}
        position={4000}
        duration={10000}
        initial={0}
        suggestion={2000}
        apply={(v) => (demoTime = Math.max(0, 4 + v / 1000))}
        cancel={() => (demoTime = 4)}
      />
      <SkinRow name="Midnight" detail="Mika · osu!lazer" select={() => {}} secondary={() => {}} />
      <PreviewGrid
        embedded
        tiles={[{ label: 'View A' }, { label: 'View B' }]}
        surface={(index, canvas) => {
          const ctx = canvas.getContext('2d');
          if (!ctx) return;
          const colors = getComputedStyle(canvas);
          ctx.fillStyle = colors.getPropertyValue(index ? '--secondary' : '--accent');
          ctx.fillRect(0, 0, canvas.width, canvas.height);
          ctx.fillStyle = colors.getPropertyValue('--foreground');
          ctx.font = 'bold 20px sans-serif';
          ctx.fillText(index ? 'B' : 'A', 24, 36);
        }}
      >
        {#snippet readout()}
          <InputTimeline
            dense
            lanes={[
              {
                channel: 1,
                label: 'K1',
                slot: 'A',
                color: 'var(--primary)',
                segments: [{ start: 40, end: 60 }],
              },
            ]}
            position={2000}
            format={String}
          />
        {/snippet}
      </PreviewGrid>
      <PreviewWindow title="Linked preview" embedded>
        {#snippet pickers()}<span>Current skin</span>{/snippet}
        <p>Playback area</p>
        {#snippet controls()}
          <ReplayTransport
            playing={false}
            position={demoTime * 1000}
            duration={12000}
            markers={[]}
            format={(v) => (v / 1000).toFixed(1) + ' s'}
            toggle={() => (demoTime = 0)}
            step={(d) => (demoTime = Math.max(0, Math.min(12, demoTime + d)))}
            move={() => {}}
            seek={(t) => (demoTime = t / 1000)}
            volume={{ value: demoVolume, set: (n) => (demoVolume = n) }}
          />
        {/snippet}
      </PreviewWindow>
    </details>
  {:else}
    <PageHeader
      title="Tokens"
      description="Semantic colors follow the selected theme. Change it above to compare."
    />
    <Panel title="Color roles" icon="Palette"><Swatches /></Panel>
    <Panel title="Typography" icon="TextCursorInput">
      <p>
        Inter Variable is bundled locally. Page titles, section headings and controls use shared
        type styles.
      </p>
      <Note>
        Supporting text uses a quieter color while keeping essential instructions legible.
      </Note>
    </Panel>
  {/if}
</AppShell>
