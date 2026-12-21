<script lang="ts">
  import { untrack, onDestroy } from 'svelte';
  import {
    AppShell,
    ContextAction,
    Button,
    Icon,
    Layout,
    Note,
    PageHeader,
    Panel,
    LabelValue,
    StateView,
    RailGroup,
    RailItem,
    Field,
    Modal,
    playback,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import { Player, save, type Page } from './player.svelte';
  import { builtins } from './skin';
  import { modes, modText, stamp } from './review';
  import type { InstalledSkin, Viewer } from './model';
  import DropPrompt from './DropPrompt.svelte';
  import InstalledSkins from './InstalledSkins.svelte';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters, SkinFilters } from './library.svelte';
  import { Linked } from './linked.svelte';
  import { Panels, titles } from './panels.svelte';
  import Detach from './Detach.svelte';
  import WindowControls from './WindowControls.svelte';
  import Playback from './Playback.svelte';
  import ReplayMods from './ReplayMods.svelte';

  let {
    viewer,
    visible = true,
    backToToolbox,
    watch,
    editSkin,
  }: {
    viewer: Viewer;
    visible?: boolean;
    backToToolbox?: string;
    editSkin?: (skin: InstalledSkin) => void;
    watch?: { id: string; online?: boolean };
  } = $props();
  const p = new Player(untrack(() => viewer));
  const links = new Linked(
    p,
    untrack(() => viewer),
  );
  const panels = new Panels(links);
  onDestroy(() => panels.close());
  let consumed: typeof watch;
  let options = $state(false);
  let linkOpen = $state(false);
  let link = $state('');
  let compareOnline = $state(false);
  const filters = new ReplayFilters();
  const skinSearch = new SkinFilters();
  let initialized = false;
  const restore = screenHistory({
    active: () => visible,
    read: () => {
      const screen: Page = p.page;
      const searching = screen === 'recent' || (screen === 'viewer' && !p.replay);
      const map = searching ? filters.detail?.map : undefined;
      return { page: screen + (map ? '-recordings' : ''), screen, searching, map };
    },
    restore: ({ screen, searching, map }) => {
      if (searching) {
        if (map && filters.detail?.map.revision !== map.revision) filters.recordings(map);
        if (!map) filters.detail = undefined;
      }
      p.page = searching && p.replay ? 'recent' : screen;
      p.searchB = false;
      options = false;
      linkOpen = false;
    },
  });
  onDestroy(() => p.destroy());
  $effect(() => {
    if (visible) {
      const current = watch;
      untrack(() => {
        if (!initialized) {
          initialized = true;
          void p.initSkins();
        }
        if (current && current !== consumed) {
          consumed = current;
          p.page = 'viewer';
          void p.load(() =>
            current.online ? viewer.online(undefined, current.id) : viewer.open(current.id),
          );
        }
      });
    }
  });
  $effect(() => {
    if (((!visible || p.page !== 'viewer') && !links.slots.length) || playback.playing)
      untrack(() => p.pause());
  });
  $effect(() => p.audio.volumes(p.volume, p.music));
  $effect(() => save('colors', [p.colors[0], p.colors[1]]));
  const skinName = $derived(
    p.skin.installed ? p.skin.installed.name + ' · osu!' + p.skin.installed.source : p.skin.name,
  );
  const simple = $derived(Number(p.skinId) < builtins.length);
  function open() {
    void p.load(() => viewer.open());
  }
  function go(page: Page) {
    p.searchB = false;
    p.page = page;
    p.notice = '';
    p.problem = '';
    options = false;
  }
  function compare() {
    panels.dock('inspector');
    p.layout = p.layout === 'compare' ? 'study' : 'compare';
  }
  function online(second = false) {
    link = '';
    compareOnline = second;
    linkOpen = true;
  }
  function submit() {
    linkOpen = false;
    void p.load(() => viewer.online(link.trim()), compareOnline);
  }
</script>

<svelte:window onpopstate={restore} />
{#snippet rail()}
  <RailGroup label="Playback">
    <RailItem icon="Clapperboard" current={p.page === 'viewer'} onclick={() => go('viewer')}>
      Viewer
    </RailItem>
    <RailItem icon="Search" current={p.page === 'recent'} onclick={() => go('recent')}>
      Search replays
    </RailItem>
    <RailItem icon="Bookmark" current={p.page === 'bookmarks'} onclick={() => go('bookmarks')}>
      Bookmarks
    </RailItem>
    <RailItem icon="Palette" current={p.page === 'skins'} onclick={() => go('skins')}>
      Skins
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet openFile(primary = false)}
  <Button variant={primary ? 'default' : 'outline'} disabled={p.pending} onclick={open}>
    <Icon name="FolderOpen" />Open replay
  </Button>
{/snippet}
{#snippet skinPicker()}
  <ContextAction
    label="Edit in Skin Studio"
    scope={p.skin.installed ? skinName : undefined}
    action={editSkin && p.skin.installed
      ? () => {
          if (p.skin.installed) editSkin?.(p.skin.installed);
        }
      : undefined}
  >
    <Button variant="outline" title={'Current skin · ' + skinName} onclick={() => go('skins')}>
      <Icon name="Palette" />Change skins
    </Button>
  </ContextAction>
{/snippet}
{#snippet back()}
  <Button variant="outline" onclick={() => go('viewer')}>
    <Icon name="ArrowLeft" />Back to viewer
  </Button>
{/snippet}
{#snippet attempts()}
  <Panel title="Find a replay or beatmap" icon="Search">
    {#snippet action()}
      <Layout kind="row">
        <LabelValue size="small" tone="muted" truncate title={skinName}>
          {simple ? 'Simplified · ' : ''}{skinName}
        </LabelValue>
        {@render skinPicker()}
      </Layout>
    {/snippet}
    <ReplaySearch {p} {viewer} {filters} allowCompare />
  </Panel>
{/snippet}
{#if visible}
  <AppShell
    name="Replay Viewer"
    {rail}
    {backToToolbox}
    settings={{
      label: 'Global Settings',
      current: p.page === 'settings',
      onclick: () => go('settings'),
    }}
  >
    {#if p.problem && !p.searchB}
      <StateView kind="error" title="Replay Viewer" description={p.problem}>
        {#snippet action()}<Button variant="outline" onclick={() => (p.problem = '')}>
            Dismiss
          </Button>{/snippet}
      </StateView>
    {/if}
    {#if p.pending && !p.searchB}<Layout kind="row">
        <Note live>Opening replay…</Note><Button variant="outline" onclick={() => p.cancel()}>
          Cancel
        </Button>
      </Layout>{/if}
    {#if p.notice}<Layout kind="row">
        <Note live>{p.notice}</Note><Button
          variant="ghost"
          size="sm"
          onclick={() => (p.notice = '')}
        >
          Dismiss
        </Button>
      </Layout>{/if}
    {#if p.page === 'settings'}
      <PageHeader title="Global Settings" actions={back} /><GlobalSettings />
    {:else if p.page === 'recent'}
      <PageHeader
        title="Search replays"
        description="Watch your recordings or preview any installed beatmap with Auto."
        actions={back}
      />
      <Layout kind="row">
        {@render openFile(true)}<Button variant="outline" onclick={() => online()}>
          Open score link
        </Button>
      </Layout>
      {@render attempts()}
    {:else if p.page === 'skins'}
      <PageHeader
        title="Skins"
        description="Choose a skin for each game mode. Changes keep your current replay position."
        actions={back}
      />
      <Panel title={skinName} icon="Palette">
        <Layout kind="row">
          <Button disabled={p.skinBusy} onclick={() => p.importSkin(() => viewer.skin(false))}>
            Import .osk
          </Button><Button
            variant="outline"
            disabled={p.skinBusy}
            onclick={() => p.importSkin(() => viewer.skin(true))}
          >
            Choose skin folder
          </Button>
          {#if editSkin && p.skin.installed}
            <Button
              variant="outline"
              onclick={() => p.skin.installed && editSkin?.(p.skin.installed)}
            >
              Edit in Skin Studio
            </Button>
          {/if}
        </Layout>
        <Note>
          {p.skinBusy
            ? 'Preparing skin…'
            : (p.skin.installed?.name ?? p.skin.name) +
              ' · ' +
              p.skin.colors.length +
              ' combo colors · ' +
              Object.keys(p.skin.images).length +
              ' custom sprites · ' +
              Object.keys(p.skin.sounds).length +
              ' custom samples'}
        </Note>
        <Layout kind="row">
          <LabelValue size="small" tone="muted">Simplified</LabelValue>
          {#each builtins as skin, i (i)}
            <Button
              size="sm"
              disabled={p.skinBusy}
              variant={p.skinId === String(i) ? 'default' : 'secondary'}
              aria-pressed={p.skinId === String(i)}
              onclick={() => p.selectSkin(String(i))}
            >
              {skin.name}
            </Button>
          {/each}
        </Layout>
        {#if simple && p.skins[builtins.length]}
          {@const last = p.skins[builtins.length]!}
          <Layout kind="row">
            <LabelValue size="small" tone="muted">Last custom skin</LabelValue>
            <Button
              variant="outline"
              size="sm"
              disabled={p.skinBusy}
              onclick={() => p.selectSkin(String(builtins.length))}
            >
              <LabelValue truncate>
                {last.installed
                  ? last.installed.name + ' · osu!' + last.installed.source
                  : last.name}
              </LabelValue>
            </Button>
          </Layout>
        {/if}
        {#each p.skin.warnings ?? [] as warning (warning)}<Note>{warning}</Note>{/each}
      </Panel>
      <InstalledSkins {editSkin} {viewer} {p} filters={skinSearch} />
    {:else if p.page === 'bookmarks'}
      <PageHeader
        title="Bookmarks"
        description={p.map
          ? p.map.title + ' [' + p.map.version + ']'
          : 'Open a replay to see bookmarks for that map.'}
        actions={back}
      />
      {#if p.map}
        <Panel title="Saved moments" icon="Bookmark">
          <Button onclick={() => p.bookmark('')}>Bookmark {stamp(p.time)}</Button>
          {#each p.marks as mark (mark.time)}<Layout kind="between">
              <Button
                variant="link"
                onclick={() => {
                  p.seek(mark.time);
                  go('viewer');
                }}
              >
                {stamp(mark.time)} · {mark.label}
              </Button><Button variant="ghost" onclick={() => p.removeMark(mark.time)}>
                Remove
              </Button>
            </Layout>{:else}<Note>
              Press B during playback or add a note in Viewer options.
            </Note>{/each}
        </Panel>
      {/if}
    {:else if p.replay && p.map}
      <PageHeader
        title={p.map.title + ' [' + p.map.version + ']'}
        description={[
          p.map.artist,
          p.replay.auto ? 'Auto preview' : 'Played by ' + p.replay.player,
          p.replay.auto
            ? 'Generated inputs'
            : p.replay.version >= 30000000
              ? 'osu!lazer'
              : 'osu!stable',
          modes[p.replay.mode],
          simple ? 'Simplified · ' + skinName : skinName,
          p.replay.mode !== p.map.mode ? 'Converted map · approximate objects' : '',
          p.replay.lazer?.mods?.some((m) => m.acronym === 'AS')
            ? 'Variable speed · fixed-rate preview'
            : '',
          p.replay.mods & 2097152 ? 'Random · original object positions' : '',
          p.silent ? 'No audio' : '',
        ]
          .filter(Boolean)
          .join(' · ')}
      >
        {#snippet actions()}
          <Layout kind="row">
            {@render skinPicker()}
            <Button
              variant={p.layout === 'compare' ? 'secondary' : 'outline'}
              aria-pressed={p.layout === 'compare'}
              onclick={compare}
            >
              <Icon name="Columns3" />Compare
            </Button>
            <Button variant="outline" onclick={() => (options = true)}>
              <Icon name="SlidersHorizontal" />Viewer options
            </Button>
            {@render openFile()}
          </Layout>
        {/snippet}
      </PageHeader>
      <WindowControls {links} detached={panels.open.includes('windows')}>
        {#snippet actions()}<Detach {panels} name="windows" />{/snippet}
        <ReplayMods {p} />
        {#each panels.open as name (name)}
          <Button size="sm" variant="outline" onclick={() => panels.dock(name)}>
            <Icon name="PanelRightOpen" />Dock {titles[name].toLowerCase()}
          </Button>
        {/each}
      </WindowControls>
      <Playback {p} {viewer} {panels} bind:options compareLink={() => online(true)} />
    {:else if p.replay}
      <PageHeader
        title="Find the matching beatmap"
        description={p.replay.player +
          ' · ' +
          modes[p.replay.mode] +
          ' · ' +
          modText(p.replay) +
          ' · ' +
          p.replay.score.toLocaleString() +
          ' score · ' +
          p.replay.combo +
          '× · ' +
          p.replay.misses +
          ' misses'}
      />
      <Panel title="Beatmap revision unavailable" icon="Map">
        <Note>
          Choose the original .osu or .osz file. The viewer checks the recorded map checksum before
          playback.
        </Note>
        <code>{p.replay.hash}</code>
        <Layout kind="row">
          <Button onclick={() => p.locate()} disabled={p.pending}>
            Locate beatmap
          </Button>{@render openFile()}
        </Layout>
      </Panel>
    {:else}
      <PageHeader
        title="Replay Viewer"
        description="Search your saved plays or drop a replay (.osr), skin (.osk) or skin folder here."
      >
        {#snippet actions()}
          <Layout kind="row">
            {@render openFile(true)}<Button variant="outline" onclick={() => online()}>
              <Icon name="ExternalLink" />Open score link
            </Button>
          </Layout>
        {/snippet}
      </PageHeader>
      {@render attempts()}
    {/if}
    <DropPrompt
      {viewer}
      {p}
      onoffer={() => {
        p.searchB = false;
        options = false;
        linkOpen = false;
      }}
    />
    <Modal
      bind:open={linkOpen}
      title="Open score link"
      description="Use your shared osu! connection to request a replay. Availability depends on the score."
    >
      <Layout kind="inset">
        <Field label="osu! score URL" placeholder="https://osu.ppy.sh/scores/…" bind:value={link} />
        <Layout kind="actions">
          <Button variant="outline" onclick={() => (linkOpen = false)}>Cancel</Button>
          <Button disabled={!link.trim()} onclick={submit}>Load replay</Button>
        </Layout>
      </Layout>
    </Modal>
  </AppShell>
{/if}
