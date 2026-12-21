<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Icon, Layout, Note, Pager, Panel, SearchField, Select } from '@osu-toolbox/ui';
  import type { InstalledSkin, Viewer } from './model';
  import { message, type Player } from './player.svelte';
  let { viewer, p }: { viewer: Viewer; p: Player } = $props();
  let list = $state.raw<InstalledSkin[]>([]);
  let unavailable = $state(0);
  let pending = $state(true);
  let error = $state('');
  let query = $state('');
  let source = $state('');
  let page = $state(0);
  const size = 16;
  let words = $derived(query.trim().toLowerCase().split(/\s+/));
  let matches = $derived(
    list.filter(
      (s) =>
        (!source || s.source === source) &&
        words.every((w) => [s.name, s.author].join(' ').toLowerCase().includes(w)),
    ),
  );
  async function load() {
    pending = true;
    error = '';
    try {
      const data = await viewer.installed();
      list = data.skins;
      unavailable = data.unavailable;
      page = 0;
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  onMount(() => {
    void load();
  });
</script>

<Panel title="Installed skins" icon="Palette">
  <Layout kind="search">
    <SearchField
      label="Search skins"
      placeholder="Skin name or author…"
      quick
      bind:value={
        () => query,
        (v) => {
          query = v;
          page = 0;
        }
      }
    />
    <Layout kind="field-action">
      <Select
        label="Game client"
        options={[
          { label: 'All installations', value: '' },
          { label: 'osu!stable', value: 'stable' },
          { label: 'osu!lazer', value: 'lazer' },
        ]}
        bind:value={
          () => source,
          (v) => {
            source = v;
            page = 0;
          }
        }
      />
      <Button variant="outline" disabled={pending || p.skinBusy} onclick={load}>
        <Icon name="RefreshCw" />Refresh
      </Button>
    </Layout>
  </Layout>
  {#if pending}
    <Note live>Finding installed skins…</Note>
  {:else if error}
    <Note live>{error}</Note>
  {:else}
    {#if unavailable}<Note>
        Some folders could not be read. Check your installations in Global Settings.
      </Note>{/if}
    <Layout kind="tight">
      {#each matches.slice(page * size, (page + 1) * size) as skin (skin.id)}
        <Button
          variant="row"
          disabled={p.skinBusy}
          onclick={() => p.importSkin(() => viewer.installedSkin(skin.id))}
        >
          <Icon name="Palette" />{skin.name}{skin.author ? ' · ' + skin.author : ''} · osu!{skin.source}
        </Button>
      {:else}
        <Note live>
          {list.length
            ? 'No skins match these filters.'
            : 'No custom skins found. Add your game folders in Global Settings or drop an .osk here.'}
        </Note>
      {/each}
    </Layout>
    {#if matches.length}<Pager
        {page}
        {size}
        total={matches.length}
        noun="skins"
        change={async (index) => {
          page = index;
        }}
      />{/if}
  {/if}
</Panel>
