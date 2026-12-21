<script lang="ts">
  import {
    Button,
    Icon,
    Layout,
    Note,
    LabelValue as Text,
    MediaControl,
    Modal,
  } from '@osu-toolbox/ui';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters } from './library.svelte';
  import type { Player } from './player.svelte';
  import type { Viewer, Replay } from './model';
  import { recordedHealth } from './skin-hud';
  import { sample } from './model';
  import { stamp, keys, labels, nearby, modText } from './review';
  let {
    p,
    viewer,
    openSecond,
    compareLink,
  }: { p: Player; viewer: Viewer; openSecond: () => void; compareLink: () => void } = $props();
  let filter = $state<'misses' | 'breaks' | 'all'>('misses');
  const quickPicks = new ReplayFilters();
  let active = $derived(p.active);
  let at = $derived(p.markers[active]);
  let findings = $derived(
    (filter === 'all'
      ? p.analysis?.findings
      : filter === 'breaks'
        ? p.analysis?.breaks
        : p.analysis?.misses) ?? [],
  );
  let first = $derived(Math.max(0, Math.min(findings.length - 8, nearby(findings, p.time) - 3)));
</script>

{#snippet inputs(r: Replay, who: string)}
  {@const f = sample(r, p.time)}
  {@const mask = keys(f, r)}
  <Layout kind="tight">
    <Layout kind="between">
      <strong>{who}{r.auto ? 'Auto inputs' : 'Recorded inputs'}</strong><Text
        size="tiny"
        tone="muted"
      >
        {stamp(p.time)}
      </Text>
    </Layout>
    {@const lastInput = r.frames.at(-1)![0]}
    {@const tail = r.lifeGraph?.at(-1)}
    {#if !r.auto && tail && tail[0] > lastInput && p.time >= lastInput}
      <Note>
        Final HP sample · {Math.round(tail[1] * 100)}% at {stamp(tail[0])}, {Math.round(
          tail[0] - lastInput,
        )} ms after inputs ended
      </Note>
    {/if}
    {#if f}
      {#if !r.auto}
        {@const hp = recordedHealth(r, p.time)}
        <Note>
          {hp === undefined
            ? r.lifeGraph?.length
              ? 'Waiting for HP sample'
              : 'HP unavailable'
            : Math.round(hp * 100) + '% HP · recorded'}
        </Note>
      {/if}
      <Layout kind="row">
        {#each labels(r, r === p.secondary && p.secondMap ? p.secondMap : p.map!) as key, i (key)}
          <Button
            size={who && key.length <= 2 ? 'icon-sm' : 'sm'}
            variant={mask & (1 << i) ? 'default' : 'secondary'}
            tabindex={-1}
            aria-disabled="true"
            aria-pressed={!!(mask & (1 << i))}
          >
            {key}
          </Button>
        {/each}
      </Layout>
      {#if r.mode === 0 || r.mode === 2}<Layout kind="between">
          <Note>Cursor position</Note><Text size="small">
            X {Math.round(f[1])}
            {r.mode === 0 ? ' · Y ' + Math.round(f[2]) : ''}
          </Text>
        </Layout>{/if}
    {:else}<Note>
        {p.time > r.frames.at(-1)![0] ? 'Replay ended' : 'Waiting for inputs'}
      </Note>{/if}
  </Layout>
{/snippet}
<Layout>
  {#if p.layout === 'compare' && p.replay}
    <Layout kind="between">
      <strong>Compare attempts</strong>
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
          </Note>{/if}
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
    {#if !p.replay.auto && p.autoAvailable && !p.secondary}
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
      title="Search replays for B"
      description="Search for a second recording to compare."
      bind:open={
        () => p.searchB,
        (open) => {
          if (!open && p.searchB) {
            if (p.pending) p.cancel();
            p.problem = '';
          }
          p.searchB = open;
        }
      }
    >
      {#if p.searchB}
        <Layout kind="inset">
          <strong>{p.map?.title} [{p.map?.version}]</strong>
          {#if p.pending}<Layout kind="between">
              <Note live>Opening replay…</Note><Button variant="outline" onclick={() => p.cancel()}>
                Cancel
              </Button>
            </Layout>{/if}
          {#if p.problem}<Note live>{p.problem}</Note>{/if}
          <ReplaySearch {viewer} {p} filters={p.comparison} compare />
        </Layout>
      {/if}
    </Modal>
  {:else if p.replay}
    <Layout kind="between">
      <strong>Event inspector</strong>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Close inspector"
        onclick={() => (p.layout = 'theater')}
      >
        <Icon name="PanelRightClose" />
      </Button>
    </Layout>
    {#if p.replay.auto}
      <Note>
        Auto preview · Select a map object to seek to it. Generated inputs are excluded from score
        history.
      </Note>
      {@render inputs(p.replay, '')}
      <strong>Map objects</strong>
      {@const objects = p.map?.objects ?? []}
      {@const start = Math.max(0, Math.min(objects.length - 8, nearby(objects, p.time) - 3))}
      {#each objects.slice(start, start + 8) as object, i (start + i)}
        <Button variant="row" onclick={() => p.seek(object.time)}>
          {stamp(object.time)} · {object.kind}
        </Button>
      {/each}
    {:else}
      {#if at !== undefined}
        <Layout kind="tight">
          <Layout kind="between">
            <Text size="headline" tone="negative">
              Miss {active + 1} of {p.markers.length}
            </Text><strong>{stamp(at)}</strong>
          </Layout>
          <Note>
            Estimated · {Math.round(Math.abs(at - p.time))} ms {at >= p.time ? 'ahead' : 'ago'} · {p
              .analysis?.misses[active]?.label}
          </Note>
          <Layout kind="row">
            <Button size="sm" variant="secondary" onclick={() => p.jump(active)}>
              <Icon name="Crosshair" />Jump to event
            </Button>
            <Button size="sm" variant="ghost" onclick={() => p.section(at!)}>
              <Icon name="Repeat2" />Loop section
            </Button>
          </Layout>
        </Layout>
      {:else}
        <Note>
          {p.analysis?.available
            ? 'No estimated misses on supported objects.'
            : 'Event estimates unavailable for this map or mod combination.'} Recorded misses · {p
            .replay.misses}
        </Note>
      {/if}
      {@render inputs(p.replay, '')}
      <Layout kind="between">
        <strong>Events</strong><Layout kind="group">
          <Button
            size="sm"
            variant={filter !== 'misses' ? 'ghost' : 'secondary'}
            aria-pressed={filter === 'misses'}
            onclick={() => (filter = 'misses')}
          >
            Misses
          </Button>
          {#if p.analysis?.breaks.length}
            <Button
              size="sm"
              variant={filter === 'breaks' ? 'secondary' : 'ghost'}
              aria-pressed={filter === 'breaks'}
              onclick={() => (filter = 'breaks')}
            >
              Breaks
            </Button>
          {/if}
          <Button
            size="sm"
            variant={filter === 'all' ? 'secondary' : 'ghost'}
            aria-pressed={filter === 'all'}
            onclick={() => (filter = 'all')}
          >
            All
          </Button>
        </Layout>
      </Layout>
      <div>
        {#each findings.slice(first, first + 8) as row, i (first + i)}
          <Button
            variant="row"
            aria-pressed={row.time === at}
            onclick={() => (filter !== 'misses' ? p.seek(row.time) : p.jump(first + i))}
          >
            <Icon name={row.error === null ? 'X' : 'Check'} />{row.miss
              ? 'Miss ' + (filter !== 'misses' ? '' : first + i + 1)
              : row.error === null
                ? row.label
                : row.label + ' · ' + Math.round(row.error) + ' ms'} · {stamp(row.time)}
          </Button>
        {/each}
      </div>
      <Note>
        Estimates use recorded inputs and map objects. Slider and hold breaks are separate from
        misses. Recorded misses · {p.replay.misses}{p.analysis?.ur != null
          ? ' · Estimated UR ' + p.analysis.ur.toFixed(1)
          : ''}
      </Note>
    {/if}
  {/if}
</Layout>
