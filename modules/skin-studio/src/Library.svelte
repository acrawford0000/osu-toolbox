<script lang="ts">
  import {
    Button,
    Dialog,
    Icon,
    Panel,
    Select,
    SearchField,
    Layout,
    Note,
    Pager,
  } from '@osu-toolbox/ui';
  import type { Studio } from './studio.svelte';
  import { defaultMark } from './preview';
  import { indexFiles, fingerprint } from './storage';
  import { matches, unwrap, layerTitle, type Reference, type Favorite, type Client } from './draft';
  let {
    s,
    manage,
  }: { s: Studio; manage: (type: 'new' | 'rename' | 'copy' | 'overwrite') => void } = $props();
  let filters = $derived(s.page === 'favorites' ? s.favoriteSearch : s.skinSearch);
  let size = $derived(filters.size);
  let rows = $derived(
    s.installed.filter((item) =>
      filters.matches(item.name + ' ' + (item.author ?? ''), item.source),
    ),
  );
  let page = $derived(filters.index(rows.length));
  let drafts = $derived(
    s.summaries.filter((item) =>
      filters.matches(item.name + ' ' + (item.saved?.name ?? ''), item.client),
    ),
  );
  let favorites = $derived(
    s.favorites.filter((item) => filters.matches(item.name + ' ' + item.asset, item.client)),
  );
  async function pick(f: Favorite, donor: boolean) {
    const draft = s.summaries.find((d) => d.id === f.id);
    if (
      draft &&
      f.asset &&
      (f.asset.startsWith('hud:') || !donor) &&
      (!f.installed || f.installed.id === draft.installed?.id)
    )
      await s.resume(draft.id, donor);
    else if (f.installed && s.linked(f)) await s.open(f.installed, donor);
    else if (draft) await s.resume(draft.id, donor);
    else if (s.donor?.id === f.id) {
      if (!donor) await s.adoptDonor();
    } else throw Error('Refresh installations or reopen the original skin.');
    if (f.asset && s.draft) {
      s.source = donor ? 'donor' : 'draft';
      s.selected = f.asset;
      s.query = f.asset;
      s.showAllModes = true;
      if (f.asset.startsWith('hud:')) {
        const mode = Number(f.asset.split(':')[1]);
        if (mode !== s.mode) await s.preview(s.bookmarks[mode] ?? defaultMark(mode));
        s.page = 'elements';
        return;
      }
      s.page = 'elements';
      if (!(f.asset in (donor ? s.donor! : s.draft).files))
        s.notice = 'The favorite is saved, but this version no longer contains that file.';
    }
  }
  function starInstalled(skin: Studio['installed'][number]) {
    const old = s.favorites.find((f) => !f.asset && f.installed?.id === skin.id);
    if (old) return s.star(old);
    void s.run(async () => {
      const files = await s.bridge!.open(skin.id);
      if (!files) return;
      const signature = await fingerprint(await indexFiles(unwrap(files).files));
      s.star({
        id: crypto.randomUUID(),
        client: skin.source,
        installed: skin,
        name: skin.name,
        signature,
      });
    });
  }
</script>

{#snippet favorite(d: Reference)}
  {@const active = s.favorites.some((f) => !f.asset && matches(f, d))}
  <Button
    size="icon-sm"
    variant={active ? 'secondary' : 'ghost'}
    aria-label={(active ? 'Unfavorite ' : 'Favorite ') + d.name}
    aria-pressed={active}
    onclick={() => s.star(d)}
  >
    <Icon name="Star" />
  </Button>
{/snippet}
{#if s.choosingComparison}
  <Layout kind="between">
    <strong>Choose a skin to compare with {s.draft?.name}</strong>
    <Button
      variant="outline"
      onclick={() => {
        s.choosingComparison = false;
        s.page = 'workspace';
      }}
    >
      Cancel comparison selection
    </Button>
  </Layout>
{/if}
<Layout kind="search">
  <SearchField
    label="Search skins"
    placeholder="Skin, author or favorite file…"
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
        { value: '', label: 'Both clients' },
        { value: 'stable', label: 'osu!stable' },
        { value: 'lazer', label: 'osu!lazer' },
      ]}
      bind:value={
        () => filters.source,
        (v) => {
          filters.source = v;
          filters.page = 0;
        }
      }
    />
    <Button
      variant="outline"
      disabled={s.busy}
      onclick={() =>
        s.run(async () => {
          await s.refresh();
          filters.page = filters.index(rows.length);
          await s.findMoved();
        })}
    >
      <Icon name="RefreshCw" />Refresh
    </Button>
  </Layout>
</Layout>
{#if s.page === 'favorites'}
  <Panel title="Saved skins & elements" icon="Star">
    {#snippet action()}<Button
        size="sm"
        variant="outline"
        disabled={s.busy || !s.bridge}
        onclick={() => s.run(() => s.findMoved(true))}
      >
        Find moved skins
      </Button>{/snippet}
    <Note>
      Unavailable favorites stay here. Refresh to reconnect matching names, or scan installed skins
      for exact matches after a rename.
    </Note>
    {#each favorites as item (item.id + '|' + item.asset)}
      {@const available = s.linked(item)}
      <Layout kind="between">
        <Layout kind="tight">
          <strong>{layerTitle(item.asset) || item.name}</strong><Note>
            {item.asset ? item.name + ' · ' : ''}osu!{item.client} · {available
              ? item.installed
                ? 'Installed'
                : 'Working copy'
              : 'Source unavailable'}
          </Note>
        </Layout>
        <Layout kind="row">
          <Button
            variant="outline"
            size="sm"
            disabled={s.busy || (!available && !s.summaries.some((d) => d.id === item.id))}
            onclick={() => s.run(() => pick(item, false))}
          >
            {available ? 'Open' : 'Open saved copy'}
          </Button>
          {#if s.draft}<Button
              size="sm"
              variant="secondary"
              disabled={s.busy || !available}
              onclick={() => s.run(() => pick(item, true))}
            >
              {s.choosingComparison ? 'Compare' : 'Use as donor'}
            </Button>{/if}
          <Button size="sm" variant="ghost" onclick={() => s.star(item, item.asset)}>
            Unfavorite
          </Button>
        </Layout>
      </Layout>
    {:else}<Note>
        Use the star beside a skin or a file in the element library to save it here.
      </Note>{/each}
  </Panel>
{:else}
  <Layout kind="strip">
    {#if !s.choosingComparison}<Button onclick={() => manage('new')}>
        <Icon name="Plus" />New skin
      </Button>{/if}
    <Select
      compact
      label="Import target"
      options={[
        { label: 'Import for stable', value: 'stable' },
        { label: 'Import for lazer', value: 'lazer' },
      ]}
      bind:value={() => s.importTarget, (v) => (s.importTarget = v as Client)}
    />
    {#each [false, true] as folder (String(folder))}
      <Button
        variant="outline"
        disabled={!s.bridge || s.busy}
        onclick={() => s.run(() => s.open(undefined, s.choosingComparison, folder, s.importTarget))}
      >
        <Icon name="FolderOpen" />{folder
          ? 'Open folder'
          : s.choosingComparison
            ? 'Compare .osk'
            : 'Import .osk'}
      </Button>
    {/each}
    {#if s.draft && !s.choosingComparison}<Button
        variant="secondary"
        disabled={!s.bridge || s.busy}
        onclick={() => s.run(() => s.open(undefined, true, false, s.importTarget))}
      >
        Import donor .osk
      </Button>{/if}
  </Layout>
  <Panel title="Working copies" icon="History" compact>
    {#each drafts as d (d.id)}
      <Layout kind="between">
        <Layout kind="row">
          {@render favorite(d)}<strong>{d.name}</strong><Note>
            osu!{d.client} · {new Date(d.modified).toLocaleString()}
          </Note>
          {#if d.saved}
            <Note>Saved “{d.saved.name}” · {new Date(d.saved.modified).toLocaleString()}</Note>
          {/if}
        </Layout>
        <Layout kind="row">
          {#if d.saved && !s.choosingComparison}
            <Dialog
              trigger="Restore saved edits"
              title="Restore saved edits?"
              description={'Replace the working copy of “' +
                d.name +
                '” with “' +
                d.saved.name +
                '” saved on ' +
                new Date(d.saved.modified).toLocaleString() +
                '? You can recover the current version until the next edit.'}
              confirm="Restore saved version"
              destructive
              disabled={s.busy}
              onconfirm={() => s.run(() => s.restoreVersion(d, 'saved'))}
            />
          {/if}
          {#if d.backup && !s.choosingComparison}<Button
              size="sm"
              variant="ghost"
              disabled={s.busy}
              onclick={() => s.run(() => s.restoreVersion(d, 'previous'))}
            >
              Restore previous revision
            </Button>{/if}
          {#if s.draft}<Button
              size="sm"
              variant="secondary"
              disabled={s.busy}
              onclick={() => s.run(() => s.resume(d.id, true))}
            >
              {s.choosingComparison ? 'Compare' : 'Use as donor'}
            </Button>{/if}
          {#if !s.choosingComparison}<Button
              size="sm"
              variant="outline"
              disabled={s.busy}
              onclick={() => s.run(() => s.resume(d.id))}
            >
              Resume
            </Button>{/if}
        </Layout>
      </Layout>
    {:else}
      <Note>
        Start a new skin or open a copy. Studio keeps a working copy for recovery. Use Save edits to
        keep a version you can restore later. Original folders stay untouched.
      </Note>
    {/each}
  </Panel>
  <Panel title="Installed skins" icon="Palette" compact>
    {#if s.unavailable}<Note>Some installations are unavailable. Check Global Settings.</Note>{/if}
    {#each rows.slice(page * size, (page + 1) * size) as skin (skin.id)}
      {@const active = s.favorites.some((f) => !f.asset && f.installed?.id === skin.id)}
      <Layout kind="between">
        <Layout kind="row">
          <Button
            variant={active ? 'secondary' : 'ghost'}
            size="icon-sm"
            aria-pressed={active}
            aria-label={(active ? 'Unfavorite ' : 'Favorite ') + skin.name}
            disabled={s.busy}
            onclick={() => starInstalled(skin)}
          >
            <Icon name="Star" />
          </Button>
          <strong>{skin.name}</strong><Note>
            osu!{skin.source}{skin.author ? ' · ' + skin.author : ''}
          </Note>
        </Layout>
        <Layout kind="row">
          {#if s.draft}<Button
              size="sm"
              variant="secondary"
              disabled={s.busy}
              onclick={() => s.run(() => s.open(skin, true))}
            >
              {s.choosingComparison ? 'Compare' : 'Use as donor'}
            </Button>{/if}
          {#if !s.choosingComparison}<Button
              variant="outline"
              size="sm"
              disabled={s.busy}
              onclick={() => s.run(() => s.open(skin))}
            >
              Edit
            </Button>{/if}
        </Layout>
      </Layout>
    {:else}<Note>
        {s.installed.length
          ? 'No skins match your search.'
          : s.bridge
            ? 'Add game folders in Global Settings to browse installed skins.'
            : 'Installed skins and file pickers are available in the desktop app.'}
      </Note>{/each}
    {#if rows.length}<Pager
        {page}
        {size}
        total={rows.length}
        noun="skins"
        pageSize={filters.pageSize}
        change={async (index) => {
          filters.page = index;
        }}
      />{/if}
  </Panel>
{/if}
