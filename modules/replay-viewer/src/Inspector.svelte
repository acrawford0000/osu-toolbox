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
  import SessionRoster from './SessionRoster.svelte';
  import type { Linked } from './linked.svelte';
  import TrackSkin from './TrackSkin.svelte';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters } from './library.svelte';
  import type { Player } from './player.svelte';
  import type { Viewer, Replay } from './model';
  import { recordedHealth } from './skin-hud';
  import { playbackLabel } from './performance';
  import { lights } from './input-display';
  import { sample } from './model';
  import EventList from './EventList.svelte';
  import { eventData } from './panels.svelte';
  import { stamp, modText } from './review';
  let {
    p,
    links,
    viewer,
    openSecond,
    compareLink,
    actions,
  }: {
    p: Player;
    links: Linked;
    viewer: Viewer;
    openSecond: () => void;
    compareLink: () => void;
    actions?: import('svelte').Snippet;
  } = $props();
  const quickPicks = new ReplayFilters();
  const events = $derived(eventData(p));
</script>

{#snippet inputs(r: Replay, who: string)}
  {@const time = r === p.secondary ? p.secondTime : p.time}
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
    {#if !r.auto}
      {@const { status, pp, simulatedFinal } = p.hudFor(r, time)}
      <Layout kind="between">
        <Note>{playbackLabel(r)}</Note>
        <Text size="small">{pp}</Text>
      </Layout>
      <Layout kind="between">
        <Note>Map status · {status ?? 'Unknown'}</Note>
        {#if viewer.rankedStatus && (!status || status === 'Unavailable')}
          <Button
            size="sm"
            variant="ghost"
            disabled={!!p.checkingStatus}
            onclick={() => void p.checkStatus(r)}
          >
            {p.checkingStatus === r ? 'Checking…' : 'Check online'}
          </Button>
        {/if}
      </Layout>
      {#if simulatedFinal !== undefined}<Note>
          Simulated · {simulatedFinal.toLocaleString()} points · {simulatedFinal === r.score
            ? 'Matches recording'
            : 'Estimate'}
        </Note>{/if}
      <Note>
        Recorded final · {r.score.toLocaleString()} points · {r.combo}× · {r.misses} misses{r.lazer
          ?.passed === false
          ? ' · Failed'
          : ''}{r.lazer?.pp != null && Number.isFinite(r.lazer.pp) && r.lazer.pp >= 0
          ? ' · ' + r.lazer.pp.toFixed(1) + ' pp'
          : ''}
      </Note>
    {/if}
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
        {#if hp != null}<Note>{Math.round(hp * 100)}% HP · recorded</Note>{/if}
      {/if}
      <InputLights
        items={lights(
          r,
          r === p.secondary && p.secondMap ? p.secondMap : p.map!,
          time,
          r === p.secondary ? (p.secondSkin ?? p.skin) : p.skin,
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
        ? 'No reliable match. Confirm the song and align ' + p.secondId + ' manually.'
        : waves.confidence === 'same audio'
          ? 'Identical audio. The suggestion accounts for map timing.'
          : 'Estimated from the audio. Check both waveforms before applying.'}
  </Note>
  <WaveformAlign
    target={p.secondId}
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
      <strong>Compare attempts</strong><Button
        aria-label="Manage comparison skins"
        title="Manage comparison skins"
        variant="ghost"
        size="icon-sm"
        onclick={() => {
          p.highlightSkins = true;
          p.page = 'windows';
        }}
      >
        <Icon name="Palette" />
      </Button>{@render actions?.()}
      <Button size="sm" variant="ghost" onclick={() => (p.layout = 'study')}>
        <Icon name="ArrowLeft" />Inspector
      </Button>
    </Layout>
    <SessionRoster session={links.session} />
    <Layout kind="tight">
      {#if !p.secondary && !links.session.rooms.length}
        <ReplaySearch {p} {viewer} filters={quickPicks} compare quick />
      {/if}
      <Layout kind="row">
        <Button
          size="sm"
          variant="outline"
          disabled={p.pending}
          onclick={() => {
            p.problem = '';
            links.session.openSearch(p.secondary ? p.secondId : '');
          }}
        >
          <Icon name="Search" />Search replays
        </Button>
        <Button
          size="icon-sm"
          variant="outline"
          aria-label={p.secondary ? 'Replace replay ' + p.secondId : 'Open second replay'}
          title={'Open replay ' + (p.secondary ? p.secondId : links.session.next) + ' from a file'}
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
        {#if links.session.primary && links.session.secondary}
          <Layout kind="small-grid">
            <TrackSkin session={links.session} track={links.session.primary} /><TrackSkin
              session={links.session}
              track={links.session.secondary}
            />
          </Layout>
        {/if}
        {#if p.secondMap}<Note>
            A · {p.map?.version} / {p.secondId} · {p.secondMap.version} · Different difficulties use split
            view.
          </Note>
          <Button
            size="sm"
            variant="outline"
            disabled={p.aligning || p.pending}
            onclick={() => p.adjust()}
          >
            {p.aligning
              ? 'Reading waveforms…'
              : 'Align audio · ' +
                p.secondId +
                ' ' +
                (p.secondOffset > 0 ? '+' : '') +
                p.secondOffset +
                ' ms'}
          </Button>
        {/if}
        <Layout kind="row">
          <Button size="sm" variant="secondary" onclick={() => (p.hideSecond = !p.hideSecond)}>
            {p.hideSecond ? 'Show ' + p.secondId : 'Hide ' + p.secondId}
          </Button>
          <Button size="sm" variant="secondary" onclick={() => p.swap()}>
            Swap A/{p.secondId}
          </Button>
          <Button size="sm" variant="ghost" onclick={() => p.removeSecond()}>
            Remove {p.secondId}
          </Button>
        </Layout>
        <Layout kind="row">
          {#each ['overlay', 'split'] as view (view)}
            <Button
              size="sm"
              variant={p.comparisonView === view ? 'default' : 'secondary'}
              aria-pressed={p.comparisonView === view}
              disabled={view === 'overlay' && (!!p.secondMap || p.replay?.mode === 3)}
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
              {p.secondary.auto ? 'Restore ' + p.secondId : 'Auto for ' + p.secondId}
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
          {@render inputs(p.secondary, p.secondId + ' · ')}
        </Layout>
      {/if}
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
      title={'Align replay ' + p.secondId}
      description={'Match ' + p.secondId + ' to the soundtrack of A.'}
      bind:open={
        () => !!p.waves,
        (open) => {
          if (!open) p.cancelAlignment();
        }
      }
    >
      {#if p.waves}<Layout kind="inset">{@render align(p.waves, p.secondOffset)}</Layout>{/if}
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
