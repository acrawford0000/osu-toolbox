<script lang="ts">
  import { Button, Icon, Layout, MediaControl, Note, Panel, Select } from '@osu-toolbox/ui';
  import { layoutOptions, type Grids } from './grid.svelte';
  import { offsetText } from './session.svelte';
  import TrackSkin from './TrackSkin.svelte';
  let { grids: g }: { grids: Grids } = $props();
  const s = $derived(g.session);
  // Slots keep their channel identity. Read the current immutable grid
  // descriptor separately so changes made in the popout update these rows.
  const windows = $derived(g.windows.map((win) => ({ win, grid: win.grid })));
</script>

{#if g.links.viewer.popout}
  <Layout kind="review">
    <Layout kind="tight">
      <strong>Replay grid</strong>
      <Note>
        Compare stacks taiko lanes or overlays two cursors on the same standard map. Other plays use
        separate views.
      </Note>
    </Layout>
    <Layout kind="row">
      <Select compact label="New grid layout" options={layoutOptions} bind:value={g.size} />
      <Button disabled={g.busy || g.links.full || s.busy} onclick={() => g.open()}>
        <Icon name="ArrowUpRight" />Open replay grid
      </Button>
    </Layout>
  </Layout>
  {#each windows as { win, grid } (win.token)}
    <Panel icon="Monitor" title={'Replay grid · Window ' + win.id}>
      <Layout kind="between">
        <Select
          compact
          label={'Grid ' + win.id + ' layout'}
          options={layoutOptions}
          bind:value={
            () => (grid.compare ? 'compare' : String(grid.count)), (v) => g.resize(win, v)
          }
        />
        <Note>Hitsounds follow each play across views. Music comes from A.</Note>
        <Button size="sm" variant="outline" onclick={() => g.links.close(win.id)}>
          Close grid {win.id}
        </Button>
      </Layout>
      <Layout kind="duo">
        {#each grid.ids.slice(0, grid.count) as id, i (i)}
          {@const t = s.find(id)}
          <Layout kind="item">
            <Layout kind="pair">
              <Select
                label={'Grid ' + win.id + ' tile ' + (i + 1)}
                options={g.selections}
                bind:value={() => grid.ids[i] ?? '', (v) => g.assign(win, i, v)}
              />
              <Button
                size="sm"
                variant="outline"
                disabled={s.busy || s.p.pending}
                aria-label={'Search for grid ' + win.id + ' tile ' + (i + 1)}
                onclick={() => g.search(win, i)}
              >
                <Icon name="Search" />{t ? 'Change' : 'Find replay'}
              </Button>
            </Layout>
            {#if t}
              <Layout kind="line">
                <MediaControl
                  compactColor
                  label={t.id + ' · ' + t.replay.player}
                  bind:value={() => t.color, (v) => s.setColor(t, String(v))}
                />
                <TrackSkin session={s} track={t} grid />
              </Layout>
              <Layout kind="pair">
                <MediaControl
                  label={t.id + ' hitsounds'}
                  bind:value={() => g.volume(t), (v) => g.setVolume(t, Number(v))}
                />
                {#if t.id !== 'A'}
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={s.busy}
                    onclick={() => s.align(t)}
                  >
                    Align audio · {offsetText(t.shift)}
                  </Button>
                {:else}<Note>Music source</Note>{/if}
              </Layout>
            {/if}
          </Layout>
        {/each}
      </Layout>
    </Panel>
  {/each}
{/if}
