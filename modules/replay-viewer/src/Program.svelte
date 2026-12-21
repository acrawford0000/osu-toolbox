<script lang="ts">
  import { onMount, untrack, onDestroy } from 'svelte';
  import {
    AppShell,
    ContextAction,
    Button,
    Icon,
    Layout,
    Note,
    PageHeader,
    Panel,
    Select,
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
  import { modes, modText, stamp } from './review';
  import type { InstalledSkin, Viewer, DropOffer } from './model';
  import InstalledSkins from './InstalledSkins.svelte';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters } from './library.svelte';
  import Playback from './Playback.svelte';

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
  let consumed: typeof watch;
  let options = $state(false);
  let linkOpen = $state(false);
  let link = $state('');
  let compareOnline = $state(false);
  const filters = new ReplayFilters();
  const skinSearch = $state({ query: '', source: '', page: 0 });
  let initialized = false;
  let offer = $state.raw<(DropOffer & { second: boolean }) | null>(null);
  function dismissDrop() {
    if (offer) void viewer.discard(offer.token).catch(() => {});
    offer = null;
  }
  function acceptDrop() {
    const pending = offer;
    if (!pending) return;
    offer = null;
    if (pending.kind === 'replay') void p.load(() => viewer.drop(pending.token), pending.second);
    else void p.importSkin(() => viewer.skinDrop(pending.token));
  }
  const restore = screenHistory({
    active: () => visible,
    read: () => {
      const screen: Page = p.page;
      const searching = screen === 'recent' || (screen === 'viewer' && !p.replay);
      const map = searching ? filters.detail?.map : undefined;
      return { page: screen + (map ? '-recordings' : ''), screen, searching, map };
    },
    restore: ({ screen, searching, map }) => {
      dismissDrop();
      if (searching) {
        if (map && filters.detail?.map.revision !== map.revision) filters.recordings(map);
        if (!map) filters.detail = undefined;
      }
      p.page = searching && p.replay ? 'recent' : screen;
      options = false;
      linkOpen = false;
    },
  });
  onMount(() => {
    let unsubscribe: (() => void) | undefined,
      active = true;
    void viewer
      .listen((drop) => {
        if (!visible) return;
        if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
        options = false;
        linkOpen = false;
        offer = { ...drop, second: p.page === 'viewer' && p.layout === 'compare' && !!p.map };
      })
      .then((fn) => {
        if (active) unsubscribe = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      dismissDrop();
      unsubscribe?.();
    };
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
    if (!visible) untrack(dismissDrop);
    if (!visible || p.page !== 'viewer' || playback.playing) untrack(() => p.pause());
  });
  $effect(() => p.audio.volumes(p.volume, p.music));
  $effect(() => save('colors', [p.colors[0], p.colors[1]]));
  let skinChoices = $derived(
    p.skins.map((s, i) => ({
      value: String(i),
      label: s.name + (s.installed ? ' · osu!' + s.installed.source : ''),
    })),
  );
  function open() {
    void p.load(() => viewer.open());
  }
  function go(page: Page) {
    p.page = page;
    p.notice = '';
    p.problem = '';
    options = false;
  }
  function compare() {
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
    scope={p.skin.installed ? p.skin.name + ' · osu!' + p.skin.installed.source : undefined}
    action={editSkin && p.skin.installed
      ? () => {
          if (p.skin.installed) editSkin?.(p.skin.installed);
        }
      : undefined}
  >
    <Select
      label="Skin"
      disabled={p.skinBusy}
      compact
      icon="Palette"
      options={skinChoices}
      bind:value={() => p.skinId, (v) => p.selectSkin(v)}
    />
  </ContextAction>
{/snippet}
{#snippet back()}
  <Button variant="outline" onclick={() => go('viewer')}>
    <Icon name="ArrowLeft" />Back to viewer
  </Button>
{/snippet}
{#snippet attempts()}
  <Panel title="Find a replay or beatmap" icon="Search">
    <ReplaySearch {p} {viewer} {filters} />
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
    {#if p.problem}
      <StateView kind="error" title="Replay Viewer" description={p.problem}>
        {#snippet action()}<Button variant="outline" onclick={() => (p.problem = '')}>
            Dismiss
          </Button>{/snippet}
      </StateView>
    {/if}
    {#if p.pending}<Layout kind="row">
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
      <Panel title="Playback skin" icon="Palette">
        <Layout kind="row">
          {@render skinPicker()}<Button
            disabled={p.skinBusy}
            onclick={() => p.importSkin(() => viewer.skin(false))}
          >
            Import .osk
          </Button><Button
            variant="outline"
            disabled={p.skinBusy}
            onclick={() => p.importSkin(() => viewer.skin(true))}
          >
            Choose skin folder
          </Button><Button variant="ghost" onclick={() => p.selectSkin('0')}>Reset</Button>
        </Layout>
        <Note>
          {p.skinBusy
            ? 'Preparing skin…'
            : p.skin.name +
              ' · ' +
              p.skin.colors.length +
              ' combo colors · ' +
              Object.keys(p.skin.images).length +
              ' custom sprites · ' +
              Object.keys(p.skin.sounds).length +
              ' custom samples'}
        </Note>
        <Note>
          Drop an .osk file or skin folder anywhere in Replay Viewer. The last imported skin for
          each mode stays on this device.
        </Note>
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
          p.replay.auto ? '' : modText(p.replay),
          p.replay.mods & 8 && !p.showHidden ? 'HD visuals off' : '',
          p.replay.mods & 1024 && !p.showFlashlight ? 'FL visuals off' : '',
          p.replay.mode !== p.map.mode ? 'Converted map · approximate objects' : '',
          p.replay.lazer?.mods?.some((m) => ['WU', 'WD', 'AS'].includes(m.acronym))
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
      <Playback {p} {viewer} bind:options compareLink={() => online(true)} />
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
        description="Watch a play, revisit a miss or compare two attempts on one playfield."
      />
      <Panel title="Open your replay" icon="Clapperboard">
        <Note>
          Drop a replay (.osr), a skin (.osk) or a skin folder here, or search your installations
          below. Toolbox looks for the exact beatmap in your shared library.
        </Note>
        <Layout kind="row">
          {@render openFile(true)}<Button variant="outline" onclick={() => online()}>
            <Icon name="ExternalLink" />Open score link
          </Button>{@render skinPicker()}
        </Layout>
      </Panel>
      {@render attempts()}
    {/if}
    <Modal
      bind:open={
        () => !!offer,
        (value) => {
          if (!value) dismissDrop();
        }
      }
      title={offer?.kind === 'replay'
        ? offer.second
          ? 'Load as replay B?'
          : 'Load replay?'
        : 'Apply skin?'}
      description="Confirm the dropped item before opening it."
    >
      {#if offer}
        <Layout kind="inset">
          <strong>{offer.name}</strong>
          <Note>
            {offer.kind !== 'replay'
              ? 'Apply this skin to the viewer without changing the replay position.'
              : offer.second
                ? 'Compare this recording with replay A on the same difficulty.'
                : p.replay
                  ? 'Replace the current replay and start from the beginning.'
                  : 'Open this recording and find its beatmap in your installations.'}
          </Note>
          <Layout kind="actions">
            <Button variant="outline" onclick={dismissDrop}>Cancel</Button>
            <Button disabled={p.pending || p.skinBusy} onclick={acceptDrop}>
              {offer.kind !== 'replay'
                ? 'Apply skin'
                : offer.second
                  ? 'Load replay B'
                  : 'Load replay'}
            </Button>
          </Layout>
        </Layout>
      {/if}
    </Modal>
    <Modal
      bind:open={linkOpen}
      title="Open score link"
      description="Use your shared osu! connection to request a replay. Availability depends on the score."
    >
      <Layout>
        <Field
          label="osu! score URL"
          placeholder="https://osu.ppy.sh/scores/…"
          bind:value={link}
        /><Button disabled={!link.trim()} onclick={submit}>Load replay</Button>
      </Layout>
    </Modal>
  </AppShell>
{/if}
