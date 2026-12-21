<script lang="ts">
  import { onMount } from 'svelte';
  import {
    ContextAction,
    Button,
    Icon,
    Layout,
    Note,
    Pager,
    Panel,
    SearchField,
    Select,
  } from '@osu-toolbox/ui';
  import type { InstalledSkin, Viewer } from './model';
  import { message, type Player } from './player.svelte';
  let {
    viewer,
    p,
    filters,
    editSkin,
  }: {
    editSkin?: (skin: InstalledSkin) => void;
    viewer: Viewer;
    p: Player;
    filters: { query: string; source: string; page: number };
  } = $props();
  let list = $state.raw<InstalledSkin[]>([]);
  let unavailable = $state(0);
  let pending = $state(true);
  let error = $state('');
  const size = 16;
  let words = $derived(filters.query.trim().toLowerCase().split(/\s+/));
  let matches = $derived(
    list.filter(
      (s) =>
        (!filters.source || s.source === filters.source) &&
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
      filters.page = Math.min(filters.page, Math.max(0, Math.ceil(matches.length / size) - 1));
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
        () => filters.query,
        (v) => {
          filters.query = v;
          filters.page = 0;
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
          () => filters.source,
          (v) => {
            filters.source = v;
            filters.page = 0;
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
      {#each matches.slice(filters.page * size, (filters.page + 1) * size) as skin (skin.id)}
        <ContextAction
          label="Edit in Skin Studio"
          scope={skin.name + ' · osu!' + skin.source}
          action={editSkin ? () => editSkin?.(skin) : undefined}
        >
          <Button
            variant="row"
            size="auto"
            aria-pressed={p.skin.installed?.id === skin.id}
            disabled={p.skinBusy}
            onclick={() => p.importSkin(() => viewer.installedSkin(skin.id), skin)}
          >
            <Icon
              name={p.skin.installed?.id === skin.id ? 'Check' : 'Palette'}
            />{skin.name}{skin.author ? ' · ' + skin.author : ''} · osu!{skin.source}
          </Button>
        </ContextAction>
      {:else}
        <Note live>
          {list.length
            ? 'No skins match these filters.'
            : 'No custom skins found. Add your game folders in Global Settings or drop an .osk here.'}
        </Note>
      {/each}
    </Layout>
    {#if matches.length}<Pager
        page={filters.page}
        {size}
        total={matches.length}
        noun="skins"
        change={async (index) => {
          filters.page = index;
        }}
      />{/if}
  {/if}
</Panel>
