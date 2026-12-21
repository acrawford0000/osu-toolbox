<script lang="ts">
  import {
    Button,
    Icon,
    Layout,
    Note,
    LabelValue as Text,
    MediaControl,
    InputLights,
    WaveformAlign,
    Modal,
  } from '@osu-toolbox/ui';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters } from './library.svelte';
  import type { Player } from './player.svelte';
  import type { Viewer, Replay } from './model';
  import { recordedHealth } from './skin-hud';
  import { lights } from './input-display';
  import { sample } from './model';
  import EventList from './EventList.svelte';
  import { eventData } from './panels.svelte';
  import { stamp, modText } from './review';
  let {
    p,
    viewer,
    openSecond,
    compareLink,
    actions,
  }: {
    p: Player;
    viewer: Viewer;
    openSecond: () => void;
    compareLink: () => void;
    actions?: import('svelte').Snippet;
  } = $props();
  const quickPicks = new ReplayFilters();
  const events = $derived(eventData(p));
</script>

{#snippet inputs(r: Replay, who: string)}
  {@const time = who.startsWith('B') ? p.secondTime : p.time}
  {@const f = sample(r, time)}
  <Layout kind="tight">
    <Layout kind="between">
      <strong>{who}{r.auto ? 'Auto inputs' : 'Recorded inputs'}</strong><Text
        size="tiny"
        tone="muted"
      >
        {stamp(Math.max(0, time))}
      </Text>
    </Layout>
    {@const lastInput = r.frames.at(-1)![0]}
    {@const tail = r.lifeGraph?.at(-1)}
    {#if !r.auto && tail && tail[0] > lastInput && time >= lastInput}
      <Note>
        Final HP sample · {Math.round(tail[1] * 100)}% at {stamp(tail[0])}, {Math.round(
          tail[0] - lastInput,
        )} ms after inputs ended
      </Note>
    {/if}
    {#if f}
      {#if !r.auto}
        {@const hp = recordedHealth(r, time)}
        <Note>
          {hp === undefined
            ? r.lifeGraph?.length
              ? 'Waiting for HP sample'
              : 'HP unavailable'
            : Math.round(hp * 100) + '% HP · recorded'}
        </Note>
      {/if}
      <InputLights
        items={lights(
          r,
          who.startsWith('B') && p.secondMap ? p.secondMap : p.map!,
          time,
          p.skin,
          p.inputs,
        )}
        paired={r.mode === 1 && p.inputs.layout === 'drums'}
        compact={!!who}
      />
      {#if r.mode === 2}<Text size="tiny" tone="muted">
          Left and right inferred from movement
        </Text>{/if}
      {#if r.mode === 0 || r.mode === 2}<Layout kind="between">
          <Note>Cursor position</Note><Text size="small">
            X {Math.round(f[1])}
            {r.mode === 0 ? ' · Y ' + Math.round(f[2]) : ''}
          </Text>
        </Layout>{/if}
    {:else}<Note>
        {time > r.frames.at(-1)![0] ? 'Replay ended' : 'Waiting for inputs'}
      </Note>{/if}
  </Layout>
{/snippet}
{#snippet align(waves: import('./alignment').Alignment, initial: number)}
  <strong>{p.map?.title} · {p.proposal?.map.version ?? p.secondMap?.version}</strong>
  <Note live>
    {waves.confidence === 'unavailable'
      ? 'Audio could not be decoded. Enter a manual offset or cancel.'
      : waves.confidence === 'uncertain'
        ? 'No reliable match. Confirm the song and align B manually.'
        : waves.confidence === 'same audio'
          ? 'Identical audio. The suggestion accounts for map timing.'
          : 'Estimated from the audio. Check both waveforms before applying.'}
  </Note>
  <WaveformAlign
    {...waves}
    {initial}
    position={p.time}
    apply={(value) => p.applyOffset(value)}
    cancel={() => p.cancelAlignment()}
  />
{/snippet}
<Layout>
  {#if p.layout === 'compare' && p.replay}
    <Layout kind="between">
      <strong>Compare attempts</strong>{@render actions?.()}
      <Button size="sm" variant="ghost" onclick={() => (p.layout = 'study')}>
        <Icon name="ArrowLeft" />Inspector
      </Button>
    </Layout>
    <Layout kind="tight">
      <Layout kind="duo">
        <MediaControl
          compactColor
          label={'A · ' + p.replay.player + ' · ' + modText(p.replay)}
          bind:value={p.colors[0]}
        />
        <MediaControl
          compactColor
          label={'B · ' +
            (p.secondary ? p.secondary.player + ' · ' + modText(p.secondary) : 'Second replay')}
          bind:value={p.colors[1]}
        />
      </Layout>
      {#if !p.searchB}
        <ReplaySearch {p} {viewer} filters={quickPicks} compare quick />
      {/if}
      <Layout kind="row">
        <Button
          size="sm"
          variant="outline"
          disabled={p.pending}
          onclick={() => {
            p.problem = '';
            p.searchB = true;
          }}
        >
          <Icon name="Search" />Search replays
        </Button>
        <Button
          size="icon-sm"
          variant="outline"
          aria-label={p.secondary ? 'Replace replay B' : 'Open second replay'}
          title="Open replay B from a file"
          disabled={p.pending}
          onclick={openSecond}
        >
          <Icon name="FolderOpen" />
        </Button>
        <Button size="sm" variant="ghost" onclick={compareLink}>Score link</Button>
        <Button
          size="icon-sm"
          aria-label="Reset colors"
          title="Reset colors"
          variant="ghost"
          onclick={() => p.resetColors()}
        >
          <Icon name="RotateCcw" />
        </Button>
      </Layout>
      {#if p.secondary}
        {#if p.secondMap}<Note>
            A · {p.map?.version} / B · {p.secondMap.version} · Different difficulties use split view.
          </Note>
          <Button
            size="sm"
            variant="outline"
            disabled={p.aligning || p.pending}
            onclick={() => p.adjust()}
          >
            {p.aligning
              ? 'Reading waveforms…'
              : 'Align audio · B ' + (p.secondOffset > 0 ? '+' : '') + p.secondOffset + ' ms'}
          </Button>
        {/if}
        <Layout kind="row">
          <Button size="sm" variant="secondary" onclick={() => (p.hideSecond = !p.hideSecond)}>
            {p.hideSecond ? 'Show B' : 'Hide B'}
          </Button>
          <Button size="sm" variant="secondary" onclick={() => p.swap()}>Swap A/B</Button>
          <Button size="sm" variant="ghost" onclick={() => p.removeSecond()}>Remove B</Button>
        </Layout>
        <Layout kind="row">
          {#each ['overlay', 'split'] as view (view)}
            <Button
              size="sm"
              variant={p.comparisonView === view ? 'default' : 'secondary'}
              aria-pressed={p.comparisonView === view}
              disabled={view === 'overlay' && !!p.secondMap}
              onclick={() => (p.comparisonView = view === 'split' ? 'split' : 'overlay')}
            >
              {view === 'split' ? 'Split view' : 'Overlay'}
            </Button>
          {/each}
          {#if p.canSwitchB}
            <Button
              size="sm"
              variant="outline"
              aria-pressed={!!p.secondary.auto}
              disabled={p.pending || !p.autoAvailable}
              onclick={() => p.toggleAuto(true)}
            >
              {p.secondary.auto ? 'Restore B' : 'Auto for B'}
            </Button>
          {/if}
        </Layout>
        {#if p.comparisonView === 'split' && !p.hideSecond}
          <Layout kind="row">
            <MediaControl
              label={p.replay.mode === 1 ? 'Lane divider' : 'View divider'}
              min={0.3}
              max={0.7}
              bind:value={p.division}
            />
            <Button size="sm" variant="ghost" onclick={() => (p.division = 0.5)}>Center</Button>
          </Layout>
        {/if}
        <Note>
          One map clock · {p.comparisonView === 'split'
            ? 'Each view has its own HUD.'
            : 'HUD follows A.'} Main audio and estimates follow A.
        </Note>
        <Layout kind="grid">
          {@render inputs(p.replay, 'A · ')}
          {@render inputs(p.secondary, 'B · ')}
        </Layout>
      {:else}<Note>Search your installations or open an .osr file to add replay B.</Note>{/if}
    </Layout>
    {#if p.autoAvailable && !p.secondary}
      <Button
        size="sm"
        variant="outline"
        disabled={p.pending}
        onclick={() => p.replay && p.preview(p.replay.hash, true)}
      >
        Compare with Auto
      </Button>
    {/if}
    <Modal
      title="Align replay B"
      description="Match B to the soundtrack of A."
      bind:open={
        () => !!p.waves,
        (open) => {
          if (!open) p.cancelAlignment();
        }
      }
    >
      {#if p.waves}<Layout kind="inset">{@render align(p.waves, p.secondOffset)}</Layout>{/if}
    </Modal>
    <Modal
      title="Search replays for B"
      description="Pick a recording, or enable Show maps without replays to watch Auto as B."
      bind:open={
        () => p.searchB,
        (open) => {
          if (!open && p.searchB) {
            if (p.pending) p.cancel();
            p.cancelAlignment();
            p.problem = '';
          }
          p.searchB = open;
        }
      }
    >
      {#if p.searchB}
        <Layout kind="inset">
          {#if p.proposal}
            <strong>
              Review different audio · {p.proposal.map.artist} – {p.proposal.map.title}
            </strong>
            {@render align(p.proposal.waves, p.proposal.waves.suggestion)}
          {:else}
            <strong>{p.map?.title} [{p.map?.version}]</strong>
            {#if p.pending}<Layout kind="between">
                <Note live>Opening replay…</Note><Button
                  variant="outline"
                  onclick={() => p.cancel()}
                >
                  Cancel
                </Button>
              </Layout>{/if}
            {#if p.problem}<Note live>{p.problem}</Note>{/if}
            <ReplaySearch {viewer} {p} filters={p.comparison} compare />{/if}
        </Layout>
      {/if}
    </Modal>
  {:else if p.replay}
    <Layout kind="between">
      <strong>Event inspector</strong>{@render actions?.()}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Close inspector"
        onclick={() => (p.layout = 'theater')}
      >
        <Icon name="PanelRightClose" />
      </Button>
    </Layout>
    <EventList
      data={events}
      selected={p.active}
      time={p.time}
      seek={(n) => p.seek(n)}
      select={(n) => p.jump(n)}
      loop={(n) => p.section(n)}
    >
      {#if p.replay}{@render inputs(p.replay, '')}{/if}
    </EventList>
  {/if}
</Layout>
