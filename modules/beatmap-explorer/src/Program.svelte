<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Button,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    RailGroup,
    RailItem,
    StateView,
    playback,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import type { Explorer } from './desktop';
  import { Catalog } from './catalog.svelte';
  import Workspace from './Workspace.svelte';

  let {
    explorer,
    visible = true,
    backToToolbox,
  }: { explorer?: Explorer; visible?: boolean; backToToolbox?: string } = $props();
  const map = untrack(() => (explorer ? new Catalog(explorer) : undefined));
  let settings = $state(false),
    filters = $state(false),
    help = $state(false),
    inspecting = $state(false);
  let search = $state<HTMLInputElement | null>(null);
  const pop = screenHistory({
    active: () => visible,
    read: () => ({
      page: settings
        ? 'settings'
        : filters
          ? 'filters'
          : help
            ? 'help'
            : inspecting
              ? 'inspect'
              : map?.list
                ? 'list'
                : 'map',
      overlay: !settings && (filters || help || inspecting),
      list: map?.list ?? false,
    }),
    restore: (entry) => {
      settings = entry.page === 'settings';
      filters = entry.page === 'filters';
      help = entry.page === 'help';
      inspecting = entry.page === 'inspect';
      if (map && entry.list !== map.list) {
        map.list = entry.list;
        if (entry.list) void map.read(map.page);
      }
    },
  });
  $effect(() => {
    if (!visible || settings || !map) return;
    untrack(() => void map.load());
    return () => map.leave();
  });
  async function navigate(toSettings: boolean, list = map?.list ?? false) {
    settings = toSettings;
    if (map && map.list !== list) {
      map.list = list;
      if (list) void map.read(map.page);
    }
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
  function shortcut(event: KeyboardEvent) {
    if (
      !visible ||
      settings ||
      filters ||
      inspecting ||
      help ||
      event.defaultPrevented ||
      event.ctrlKey ||
      event.altKey ||
      event.metaKey
    )
      return;
    if (event.key === '/' && search && !(event.target instanceof HTMLInputElement)) {
      event.preventDefault();
      search.focus();
      search.select();
    }
  }
</script>

<svelte:window onpopstate={pop} onkeydown={shortcut} onfocus={() => void map?.revalidate()} />
{#snippet rail()}
  <RailGroup label="Library">
    <RailItem
      icon="Map"
      current={!settings && !map?.filters.collection}
      count={map?.snapshot?.count.toLocaleString()}
      onclick={() => {
        if (map?.filters.collection) map.patch({ collection: '' });
        void navigate(false);
      }}
    >
      All beatmaps
    </RailItem>
    {#if map?.snapshot?.count && (map.collections.length || playback.library?.copies) && !settings}
      <RailItem icon="Layers" current={!!map.filters.collection} onclick={() => (filters = true)}>
        Collections
      </RailItem>
    {/if}
  </RailGroup>
{/snippet}

{#if visible}
  <AppShell
    name="Beatmap Explorer"
    {rail}
    {backToToolbox}
    settings={{ label: 'Global Settings', current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Global Settings">
        {#snippet actions()}<Button variant="outline" onclick={() => navigate(false)}>
            <Icon name="ArrowLeft" />Back to beatmaps
          </Button>{/snippet}
      </PageHeader>
      <GlobalSettings />
    {:else}
      <PageHeader title="Installed beatmaps">
        {#snippet actions()}
          {#if map}
            <Layout kind="row">
              <Layout kind="group">
                <Button
                  size="sm"
                  variant={map.list ? 'ghost' : 'secondary'}
                  aria-pressed={!map.list}
                  onclick={() => navigate(false, false)}
                >
                  <Icon name="Map" size={14} />Map
                </Button>
                <Button
                  size="sm"
                  variant={map.list ? 'secondary' : 'ghost'}
                  aria-pressed={map.list}
                  onclick={() => navigate(false, true)}
                >
                  <Icon name="List" size={14} />List
                </Button>
              </Layout>
              <Button
                variant="outline"
                disabled={!!map.busy || map.loading || !map.sources.some((s) => s.available)}
                onclick={() => map.update()}
              >
                <Icon name="RefreshCw" />Refresh library
              </Button>
            </Layout>
          {/if}
        {/snippet}
      </PageHeader>
      {#if map}
        {#if map.busy}
          <Layout kind="review">
            <LabelValue>{map.busy}… {map.progress}</LabelValue>
            <Button
              variant="outline"
              size="sm"
              disabled={map.stopping || map.progress.startsWith('Publishing beatmaps')}
              onclick={() => map.cancel()}
            >
              {map.stopping ? 'Stopping…' : 'Cancel'}
            </Button>
          </Layout>
        {/if}
        {#if map.note}<Note live>{map.note}</Note>{/if}
        {#if map.sources.some((s) => !s.available)}
          <Note>
            Some installations are offline. Refreshing indexes available folders only. Reconnect
            folders and refresh to restore missing maps.
          </Note>
        {/if}
        {#if map.error}
          <StateView kind="error" title="Couldn’t read beatmaps" description={map.error}>
            {#snippet action()}<Button
                variant="outline"
                onclick={() => {
                  inspecting = false;
                  void map.load();
                }}
              >
                Reload library
              </Button>{/snippet}
          </StateView>
        {:else if map.loading}
          <StateView kind="loading" title="Loading installed beatmaps…" />
        {:else if !map.sources.length}
          <StateView
            title="Choose your game folders"
            description="Connect osu!stable or osu!lazer in Global Settings. Beatmap Explorer works without a score import."
          >
            {#snippet action()}<Button onclick={() => navigate(true)}>
                Global Settings
              </Button>{/snippet}
          </StateView>
        {:else if !map.snapshot?.count}
          <StateView
            title={map.snapshot ? 'No installed difficulties found' : 'Index your beatmaps'}
            description="Refresh the library to find maps and collections in your game folders. Your game files stay untouched."
          >
            {#snippet action()}<Button variant="outline" onclick={() => navigate(true)}>
                Manage game folders
              </Button>{/snippet}
          </StateView>
        {:else}
          <Workspace {map} bind:filters bind:inspecting bind:help bind:search />
        {/if}
      {:else}
        <StateView
          title="Open the desktop app"
          description="The desktop app reads beatmaps from your shared osu! installations."
        />
      {/if}
    {/if}
  </AppShell>
{/if}
