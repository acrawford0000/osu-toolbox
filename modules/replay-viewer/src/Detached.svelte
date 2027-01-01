<script lang="ts">
  let skinSearch = $state({ query: '', source: '' });
  import {
    Button,
    Layout,
    Note,
    Icon,
    Select,
    InputLights,
    ReplayTransport,
    ReplayWorkspace,
  } from '@osu-toolbox/ui';
  import { titles, speeds, type PanelMessage, type Cmd } from './panels.svelte';
  import { stamp } from './review';
  import WindowMixer from './WindowMixer.svelte';
  import EventList from './EventList.svelte';
  let {
    panel,
    initial,
    send,
  }: { panel: PanelMessage; initial?: PanelMessage; send: (command: Cmd) => void } = $props();
  const rail = $derived(initial && 'rail' in initial ? initial.rail : undefined);
  const events = $derived(initial && 'events' in initial ? initial.events : undefined);
  const title = $derived(titles[panel.panel]);
</script>

<svelte:head><title>osu! Toolbox · {title}</title></svelte:head>
<Layout kind="inset">
  <Layout kind="between">
    <strong>{title}</strong>
    <Button variant="outline" size="sm" onclick={() => send({ type: 'dock' })}>
      <Icon name="PanelRightOpen" />Dock {title.toLowerCase()}
    </Button>
  </Layout>
  {#if 'mix' in panel}
    <WindowMixer {skinSearch} links={panel.mix} send={(action) => send({ type: 'mix', action })} />
    {#if panel.error}<Note live>{panel.error}</Note>{/if}
  {:else if 'transport' in panel && rail}
    {@const t = panel.transport}
    <ReplayWorkspace
      timelineOnly
      {...rail}
      position={t.time}
      duration={t.duration}
      playing={t.playing}
      selected={t.active}
      lanes={t.rows}
      loopStart={t.a}
      loopEnd={t.b}
      looping={t.loop}
      format={stamp}
      bind:compact={() => t.compact, (value) => send({ type: 'compact', value })}
      bind:volume={() => t.volume, (value) => send({ type: 'volume', value })}
      seek={(value) => send({ type: 'seek', value })}
      scrub={(value) => send({ type: 'scrub', value })}
      jump={(value) => send({ type: 'jump', value })}
    >
      {#snippet controls()}
        <ReplayTransport
          playing={t.playing}
          auto={t.auto}
          position={t.time}
          duration={t.duration}
          format={stamp}
          markers={rail?.markers ?? []}
          seek={(value) => send({ type: 'seek', value })}
          toggle={() => send({ type: 'toggle' })}
          step={(value) => send({ type: 'step', value })}
          move={(value) => send({ type: 'move', value })}
        />
        <Layout kind="row">
          <Button variant="ghost" size="sm" onclick={() => send({ type: 'setA' })}>
            {t.a === undefined ? 'Set A' : 'A ' + stamp(t.a)}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={t.time <= (t.a ?? 0)}
            onclick={() => send({ type: 'setB' })}
          >
            {t.b === undefined ? 'Set B' : 'B ' + stamp(t.b)}
          </Button>
          <Button
            variant={t.loop ? 'default' : 'secondary'}
            size="sm"
            aria-pressed={t.loop}
            disabled={t.b === undefined}
            onclick={() => send({ type: 'loop' })}
          >
            <Icon name="Repeat2" />Loop {t.loop ? 'on' : 'off'}
          </Button>
          {#if t.a !== undefined}<Button
              size="icon-sm"
              variant="ghost"
              aria-label="Clear loop"
              onclick={() => send({ type: 'clear' })}
            >
              <Icon name="X" />
            </Button>{/if}
          <Select
            compact
            label="Playback speed"
            options={speeds}
            bind:value={() => t.rate, (value) => send({ type: 'rate', value })}
          />
        </Layout>
      {/snippet}
    </ReplayWorkspace>
  {:else if 'inputs' in panel && events}
    {@const state = panel}
    {#if state.compare}
      <Button size="sm" variant="outline" onclick={() => send({ type: 'manage' })}>
        Manage comparison in viewer
      </Button>
    {/if}
    <EventList
      data={events}
      time={state.time}
      selected={state.selected}
      seek={(value) => send({ type: 'seek', value })}
      select={(value) => send({ type: 'jump', value })}
      loop={(value) => send({ type: 'section', value })}
    >
      {#each state.inputs as row, i (i)}
        <Layout kind="tight">
          <Layout kind="between">
            <strong>
              {state.inputs.length > 1 ? row.letter + ' · ' + row.player + ' · ' : ''}{row.auto
                ? 'Auto inputs'
                : 'Recorded inputs'}
            </strong>{stamp(Math.max(0, row.time))}
          </Layout>
          {#if !row.auto}
            <Layout kind="between">
              <Note>{row.playback}</Note>
              <Note>{row.pp}{row.ur ? ' · ' + row.ur : ''}</Note>
            </Layout>
            <Note>Map status · {row.status ?? 'Unknown'}</Note>
            {#if row.simulatedFinal}<Note>{row.simulatedFinal}</Note>{/if}
            <Note>{row.recordedFinal}</Note>
          {/if}
          {#if !row.auto && row.hp != null}<Note>
              {Math.round(row.hp * 100) + '% HP · simulated'}
            </Note>{/if}
          <InputLights items={row.items} paired={row.paired} />
          {#if row.x != null}<Note>
              Cursor position · X {row.x}
              {row.y == null ? '' : ' · Y ' + row.y}
            </Note>{/if}
          {#if row.catch}<Note>Left and right inferred from movement</Note>{/if}
        </Layout>
      {/each}
    </EventList>
  {/if}
</Layout>
