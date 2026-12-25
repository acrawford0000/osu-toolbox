<script lang="ts">
  import { Button, Icon, Layout, LabelValue, MediaControl, Note } from '@osu-toolbox/ui';
  import { modes, modText } from './review';
  import { offsetText, type Session } from './session.svelte';
  let { session: s, title = false }: { session: Session; title?: boolean } = $props();
</script>

<Layout kind="tight">
  <Layout kind="between">
    {#if title}<strong>Session</strong>{:else}<Note>
        {s.tracks.length} plays · {s.groups.length + s.grids.windows.length} windows
      </Note>{/if}
    <Button
      size="sm"
      variant="outline"
      onclick={() => s.openSearch('', 'window')}
      disabled={s.busy || s.links.full || s.p.pending}
    >
      <Icon name="Plus" />Add replay
    </Button>
  </Layout>
  {#each s.grids.windows as win (win.id)}
    {#if !s.p.searchB}<Button size="sm" variant="outline" onclick={() => (s.p.page = 'windows')}>
        <Icon name="Monitor" />Grid {win.id} · {win.grid.ids
          .slice(0, win.grid.count)
          .map((id) => id || '–')
          .join(' + ')}
      </Button>{/if}
  {/each}
  {#each s.groups as first (first.id)}
    {@const group = s.slotsFor(first.id)}
    {@const target = s.p.searchB ? s.replacing || s.placement : s.selected?.id}
    {@const active = group.some((t) => t.id === target)}
    {@const room = s.room(first.id)}
    <Layout kind={active ? 'selected' : 'tight'}>
      <Layout kind="between">
        <Button size="sm" variant="ghost" onclick={() => (s.focus = first.id)}>
          <Icon name={room ? 'Monitor' : 'Headphones'} />{modes[first.replay.mode]}{room
            ? ''
            : ' · Main'}
        </Button>
        {#if group.length === 1}<Button
            size="sm"
            variant="ghost"
            aria-label={'Add split to ' + first.id}
            onclick={() => s.openSearch('', first.id)}
          >
            + Split
          </Button>
        {:else}<LabelValue tone="muted" size="small">
            {room || s.p.comparisonView === 'split' ? 'Split view' : 'Overlay'}
          </LabelValue>{/if}
      </Layout>
      {#each group as t (t.id)}
        <Layout kind="between">
          <Layout kind="line">
            <MediaControl
              compactColor
              label={t.id + ' · ' + t.replay.player}
              bind:value={() => t.color, (c) => s.setColor(t, String(c))}
            />
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={'Search for ' + t.id}
              title={'Search for ' + t.id}
              onclick={() => s.search(t.id)}
            >
              <Icon name="Search" />
            </Button>
          </Layout>
          <Button
            size="sm"
            variant="ghost"
            title={t.map.version + ' · ' + modText(t.replay)}
            onclick={() => (s.focus = t.id)}
          >
            <LabelValue size="small" truncate>
              {t.replay.date.slice(0, 10)} · {t.map.version}{t.shift
                ? ' · ' + offsetText(t.shift)
                : ''}
            </LabelValue>
          </Button>
          {#if t.id !== 'A'}<Button
              size="icon-sm"
              variant="ghost"
              disabled={s.busy}
              aria-label={'Remove ' + t.id + ' · ' + t.replay.player}
              onclick={() => s.remove(t)}
            >
              <Icon name="X" />
            </Button>{/if}
        </Layout>
      {/each}
      {#if active && !s.p.searchB}
        <Layout kind="row">
          {#if room && s.selected}<Button
              size="sm"
              variant="secondary"
              disabled={s.busy}
              onclick={() => s.selected && s.align(s.selected)}
            >
              Align audio
            </Button>{/if}
          {#if group[1] && s.links.viewer.popout}<Button
              size="sm"
              variant="ghost"
              disabled={s.links.full || s.busy}
              onclick={() => s.detach(group[1]!.id)}
            >
              <Icon name="ArrowUpRight" />Pop out {group[1].id}
            </Button>
          {:else if room && !s.secondary}<Button
              size="sm"
              variant="ghost"
              onclick={() => s.join(room, 'A')}
            >
              Split in main
            </Button>{/if}
          {#if group[1] && s.links.viewer.popout}
            <Button
              size="sm"
              variant="outline"
              disabled={s.grids.busy || s.links.full || s.busy}
              onclick={() => s.grids.open(group)}
            >
              <Icon name="ArrowUpRight" />Pop out comparison
            </Button>
          {/if}
          <Button size="sm" variant="ghost" onclick={() => (s.p.page = 'windows')}>Manage</Button>
        </Layout>
      {/if}
    </Layout>
  {/each}
  {#if !s.p.searchB && title}<Button
      size="sm"
      variant="outline"
      onclick={() => (s.p.page = 'inputs')}
    >
      <Icon name="Layers" />All inputs
    </Button>{/if}
</Layout>
