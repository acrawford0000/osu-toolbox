<script lang="ts">
  import {
    Layout,
    Button,
    Icon,
    Panel,
    Note,
    MediaControl,
    InputLights,
    PreviewFrame,
    ReplayTransport,
    ReplayWorkspace,
    Checkbox,
    LabelValue,
    startDraw,
    finishDraw,
  } from '@osu-toolbox/ui';
  import { caption, offsetText, type Session } from './session.svelte';
  import { modes, modText, stamp } from './review';
  import { paint } from './paint';
  import { observeSurface } from './render-size';
  import GridControls from './GridControls.svelte';
  import TrackSkin from './TrackSkin.svelte';
  let { session: s }: { session: Session } = $props();
  const p = $derived(s.p);
  const selected = $derived(s.selected);
  const room = $derived(s.current);
  const group = $derived(selected ? s.slotsFor(selected.id) : []);
  const a = $derived(group[0]);
  const b = $derived(group[1]);
  $effect(() => {
    if (p.highlightSkins) document.querySelector<HTMLElement>('[aria-label="Skin for A"]')?.focus();
  });
  let canvas = $state<HTMLCanvasElement>();
  let size = $state(0);
  $effect(() => {
    if (canvas) return observeSurface([canvas], p.quality, () => size++);
  });
  $effect(() => {
    const ctx = canvas?.getContext('2d');
    if (p.page !== 'windows' || !a || !ctx || !size) return;
    const skin = a.skin ?? p.skin;
    const tick = startDraw(ctx.canvas, skin);
    paint(ctx, {
      replay: a.replay,
      map: a.map,
      skin,
      second: b?.replay ?? null,
      secondMap: room ? b?.map : p.secondMap,
      secondSkin: b?.skin ?? p.skin,
      labels: [a.id, b?.id ?? 'B'],
      time: p.time + a.shift,
      secondOffset: (b?.shift ?? 0) - a.shift,
      comparisonView: room ? 'split' : p.comparisonView,
      distinctCursors: p.distinctCursors,
      genericCatchers: p.genericCatchers,
      tintPatterns: p.tintPatterns,
      tintMisses: s.tintMisses,
      division: room?.pair.division ?? p.division,
      colors: [a.color, b?.color ?? p.colors[1]],
      trails: p.trails,
      flyingNotes: p.flyingNotes,
      showHidden: p.showHidden,
      showFlashlight: p.showFlashlight,
      cursorSize: p.cursorSize,
      maniaSpeed: p.maniaSpeed,
    });
    finishDraw(tick);
  });
</script>

{#if p.page === 'inputs'}
  {#each [...s.groups, ...s.grids.owned] as first (first.id)}
    <Panel
      title={modes[first.replay.mode] +
        ' · ' +
        (s.grids.isExtra(first)
          ? 'Grid · ' + first.id
          : s.room(first.id)
            ? 'Window ' + first.id
            : 'Main')}
      icon="Monitor"
    >
      {#each s.slotsFor(first.id) as t (t.id)}
        {@const line = s.input(t)}
        <Layout kind="between">
          <Layout kind="line">
            <strong>{t.id} · {t.replay.player}</strong>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={'Search for ' + t.id}
              onclick={() => s.search(t.id)}
            >
              <Icon name="Search" />
            </Button>
            <Note>{t.map.version} · {t.replay.auto ? 'Auto' : 'Recorded inputs'}</Note>
          </Layout>
          <InputLights items={line.items} paired={line.paired} />
          <strong>{stamp(Math.max(0, line.time))}</strong>
          {#if t.id !== 'A'}<Button size="sm" variant="outline" onclick={() => s.align(t)}>
              Align audio · {offsetText(t.shift)}
            </Button>{:else}<Note>Music source</Note>{/if}
        </Layout>
      {/each}
    </Panel>
  {/each}
{:else if selected && a}
  {#if p.highlightSkins}
    <Layout kind="selected">
      <Layout kind="between">
        <strong>Comparison skins</strong><Button
          size="sm"
          variant="ghost"
          onclick={() => (p.highlightSkins = false)}
        >
          Done
        </Button>
      </Layout>
      <Layout kind="row">
        {#each s.tracks as track (track.id)}
          <Layout kind="tight">
            <Note>{track.replay.player}</Note><TrackSkin session={s} {track} grid />
          </Layout>
        {/each}
      </Layout>
    </Layout>
  {:else}<GridControls grids={s.grids} />{/if}
  <Layout kind="mixer">
    <Panel title="Windows" icon="Monitor">
      {#each s.groups as first (first.id)}
        {@const tracks = s.slotsFor(first.id)}
        <Layout kind={first.id === a.id ? 'selected' : 'item'}>
          <Button
            variant="ghost"
            aria-pressed={a.id === first.id}
            onclick={() => (s.focus = first.id)}
          >
            <Icon name={first.id === 'A' ? 'Headphones' : 'Monitor'} />{modes[first.replay.mode]} · {first.id ===
            'A'
              ? 'Main'
              : tracks.map((x) => x.id).join(' + ')}
          </Button>
          <Note>
            {tracks.map((t) => t.id + ' · ' + t.replay.player).join(' / ')} · {tracks.length === 2
              ? 'Split view'
              : first.map.version}
          </Note>
        </Layout>
      {/each}
      <Button variant="outline" onclick={() => (p.page = 'inputs')}>
        <Icon name="Layers" />All inputs
      </Button>
      <Note>One music track · Play and seek in any window</Note>
    </Panel>
    <Layout kind="compact">
      <Layout kind="between">
        <strong>{modes[a.replay.mode]} · {group.map((t) => t.id).join(' + ')}</strong>
        <Layout kind="row">
          {#if !p.highlightSkins}<Layout kind="tight">
              {#each group as t (t.id)}<TrackSkin session={s} track={t} />{/each}
            </Layout>{/if}
          <MediaControl
            label="Window hitsounds"
            bind:value={
              () => room?.gain ?? s.links.main,
              (v) => {
                if (room) s.links.volume(room.id, Number(v));
                else {
                  s.links.windowsOnly = false;
                  s.links.main = Number(v);
                }
              }
            }
          />
        </Layout>
      </Layout>
      <PreviewFrame
        label="Selected window"
        ratio={a.replay.mode === 1 ? 3.2 : 16 / 9}
        background={a.background ?? p.background}
        dim={p.dim}
        bind:canvas
      />
      <Layout kind="duo">
        {#each group as t (t.id)}
          <Layout kind={selected.id === t.id ? 'selected' : 'item'}>
            <Layout kind="between">
              <Layout kind="line">
                <MediaControl
                  compactColor
                  label={t.id + ' · ' + t.replay.player}
                  bind:value={() => t.color, (c) => s.setColor(t, String(c))}
                />
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={'Search for ' + t.id}
                  onclick={() => s.search(t.id)}
                >
                  <Icon name="Search" />
                </Button>
              </Layout>
              <Button size="sm" variant="secondary" onclick={() => (s.focus = t.id)}>
                {t.id === selected.id ? 'Selected' : 'Inspect'}
              </Button>
            </Layout>
            <LabelValue size="small">
              {t.map.version} · {modText(t.replay)} · {offsetText(t.shift)}
              {#if t.replay.accuracy != null && !t.replay.auto}
                · {t.replay.accuracy.toFixed(2)}% final{/if}
            </LabelValue>
            <InputLights items={s.input(t).items} compact />
          </Layout>
        {/each}
        {#if !b}<Button variant="outline" onclick={() => s.openSearch('', a.id)}>
            <Icon name="Columns3" />Add split to {a.id}
          </Button>{/if}
      </Layout>
      <Layout kind="between">
        <Layout kind="row">
          {#if room && s.joinTarget(room)}
            <Button size="sm" variant="outline" onclick={() => room && s.join(room)}>
              Join {s.joinTarget(room)}
            </Button>
          {/if}
          {#if room && !s.secondary && !b && s.joinTarget(room) !== 'A'}<Button
              size="sm"
              variant="outline"
              onclick={() => room && s.join(room, 'A')}
            >
              Split in main
            </Button>{/if}
          {#if b}
            <Button size="sm" variant="ghost" onclick={() => (room ? s.swap(room) : s.swapMain())}>
              Swap sides
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={s.links.full || s.busy}
              onclick={() => b && s.detach(b.id)}
            >
              <Icon name="ArrowUpRight" />Pop out {b.id}
            </Button>
            <MediaControl
              min={0.3}
              max={0.7}
              label="View divider"
              bind:value={
                () => room?.pair.division ?? p.division,
                (v) => {
                  if (room) {
                    room.pair.division = Number(v);
                    s.changed();
                  } else p.division = Number(v);
                }
              }
            />
          {/if}
        </Layout>
        {#if selected.id !== 'A'}<Layout kind="row">
            <Button
              size="sm"
              variant="secondary"
              disabled={s.busy}
              onclick={() => selected && s.align(selected)}
            >
              Align audio · {selected.id}
            </Button>
            <Button size="sm" variant="ghost" onclick={() => selected && s.remove(selected)}>
              Remove {selected.id}
            </Button>
          </Layout>{/if}
      </Layout>
      {#if room}
        <Layout kind="row">
          <strong>Window inputs</strong>
          {#each s.tracks as t (t.id)}
            {@const active = room.inputs ?? group.map((x) => x.id)}
            <Checkbox
              label={caption(t)}
              bind:checked={
                () => active.includes(t.id),
                (yes) => {
                  if (room)
                    s.setInputs(room, yes ? [...active, t.id] : active.filter((x) => x !== t.id));
                }
              }
            />
          {/each}
        </Layout>
      {/if}
    </Layout>
  </Layout>
{/if}
<ReplayWorkspace
  timelineOnly
  compact
  position={p.time}
  duration={p.end}
  playing={p.playing}
  markers={p.markers}
  density={p.density}
  format={stamp}
  seek={(t) => p.seek(t)}
  scrub={(on) => p.scrub(on)}
  jump={(i) => p.jump(i)}
  bind:volume={p.volume}
>
  {#snippet controls()}
    <ReplayTransport
      playing={p.playing}
      position={p.time}
      duration={p.end}
      format={stamp}
      markers={p.markers}
      seek={(t) => p.seek(t)}
      toggle={() => p.toggle()}
      step={(n) => p.step(n)}
      move={(n) => p.moveEvent(n)}
    />
  {/snippet}
</ReplayWorkspace>
