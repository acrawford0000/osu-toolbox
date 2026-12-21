<script lang="ts">
  import type { SkinFilters } from './library.svelte';
  import SkinSearch from './SkinSearch.svelte';
  import { onMount } from 'svelte';
  import { ContextAction, SkinRow, Layout, Note, Pager, Panel } from '@osu-toolbox/ui';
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
    filters: SkinFilters;
  } = $props();
  let list = $state.raw<InstalledSkin[]>([]);
  let unavailable = $state(0);
  let pending = $state(true);
  let error = $state('');

  let size = $derived(filters.size);
  let matches = $derived(
    list.filter((s) => filters.matches([s.name, s.author].join(' '), s.source)),
  );
  async function load() {
    pending = true;
    error = '';
    try {
      const data = await viewer.installed();
      list = data.skins;
      unavailable = data.unavailable;
      filters.page = filters.index(matches.length);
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
  <SkinSearch {filters} disabled={pending || p.skinBusy} refresh={load} />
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
          <SkinRow
            name={skin.name}
            detail={(skin.author ? skin.author + ' · ' : '') + 'osu!' + skin.source}
            active={p.skin.installed?.id === skin.id}
            disabled={p.skinBusy}
            select={() => p.importSkin(() => viewer.installedSkin(skin.id), skin)}
          />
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
        pageSize={filters.pageSize}
        change={async (index) => {
          filters.page = index;
        }}
      />{/if}
  {/if}
</Panel>
