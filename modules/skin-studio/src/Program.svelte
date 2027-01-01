<script lang="ts">
  import { untrack, onDestroy } from 'svelte';
  import {
    AppShell,
    PageHeader,
    Button,
    Icon,
    Layout,
    Modal,
    Note,
    RailGroup,
    RailItem,
    Panel,
    Select,
    Field,
    TextEditor,
    screenHistory,
    playback,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import {
    ReplayBrowser,
    ScoreLink,
    DropPrompt,
    parseSkin,
    message,
    type Viewer,
    type InstalledSkin,
  } from '@osu-toolbox/module-replay-viewer/studio';
  import type { StudioBridge } from './desktop';
  import type { Summary } from './storage';
  import { Studio, type Page } from './studio.svelte';
  import { readText, rename, setText, matches, isImage } from './draft';
  import { previewLayout, type CounterGroup } from './layout';
  import AddCounter from './AddCounter.svelte';
  import Folders from './Folders.svelte';
  import Library from './Library.svelte';
  import AssetLibrary from './AssetLibrary.svelte';
  import SkinControls from './SkinControls.svelte';
  import Examples from './Examples.svelte';
  import Workspace from './Workspace.svelte';
  let {
    visible = true,
    viewer,
    studio,
    edit,
    counterGroups = [],
    counterRequest,
    onCounterHandled,
    backToToolbox,
  }: {
    visible?: boolean;
    viewer: Viewer;
    studio?: StudioBridge;
    edit?: InstalledSkin;
    counterGroups?: readonly CounterGroup[];
    counterRequest?: { id: string; favorite: boolean };
    onCounterHandled?: () => void;
    backToToolbox?: string;
  } = $props();
  const s = untrack(() => new Studio(viewer, studio));
  const p = s.p;
  type Task = 'new' | 'copy' | 'rename' | 'overwrite';
  const tasks = {
    new: 'New skin',
    rename: 'Rename skin',
    copy: 'Duplicate skin',
    overwrite: 'Overwrite working copy',
  };
  let task = $state<Task>();
  let reviewed = $state.raw<Summary>();
  let destinations = $state.raw<Summary[]>([]);
  let name = $state('');
  let target = $state('');
  let link: InstalledSkin | undefined;
  let started = false;
  let linkOpen = $state(false);
  let showSearch = $derived(p.page === 'recent');
  let choices = $derived(
    s.summaries.filter((d) => d.id !== s.draft?.id && d.client === s.draft?.client),
  );
  const pages = {
    library: 'Skin library',
    workspace: 'Workspace',
    folders: 'Folders',
    elements: 'Element library',
    sounds: 'Sounds',
    ini: 'skin.ini',
    favorites: 'Favorites',
    examples: 'Examples',
    settings: 'Global Settings',
  };
  const sections = [
    ['library', 'Palette'],
    ['workspace', 'LayoutGrid'],
    ['elements', 'Layers'],
    ['folders', 'FolderOpen'],
    ['sounds', 'Volume2'],
    ['ini', 'TextCursorInput'],
    ['favorites', 'Star'],
    ['examples', 'LayoutGrid'],
  ] as const;
  let library = $derived(['library', 'favorites', 'settings', 'examples'].includes(s.page));
  let favorite = $derived(s.draft && s.favorites.some((f) => !f.asset && matches(f, s.draft!)));
  const restoreHistory = screenHistory({
    active: () => visible && s.ready,
    read: () => ({
      page: showSearch ? 'search' : s.page,
      screen: s.page,
      search: showSearch,
      picking: s.choosingComparison,
      target: s.comparisonTarget,
    }),
    restore: ({ screen, search, picking, target }) => {
      s.choosingComparison = picking;
      s.comparisonTarget = target;
      linkOpen = false;
      counter = undefined;
      task = undefined;
      reviewed = undefined;
      s.issueList = undefined;
      s.page = screen;
      p.page = search ? 'recent' : 'viewer';
    },
  });
  function go(page: Page) {
    linkOpen = false;
    s.choosingComparison = false;
    p.page = 'viewer';
    s.page = page;
    s.notice = '';
    if (page === 'favorites')
      void s.run(async () => {
        await s.refresh();
        await s.findMoved();
      });
    if (page === 'library') void s.run(() => s.refresh());
    window.scrollTo(0, 0);
  }
  $effect(() => {
    if (!visible) return;
    const skin = edit;
    const ready = s.ready;
    untrack(() => {
      if (!started) {
        started = true;
        void s.start();
      } else if (ready && skin && link !== skin) {
        link = skin;
        task = undefined;
        reviewed = undefined;
        p.page = 'viewer';
        void s.run(() => s.open(skin));
      }
    });
  });
  const counterKey = 'counterFavorites.v1';
  function readCounters(): string[] {
    try {
      const ids: unknown = JSON.parse(localStorage.getItem('studio.' + counterKey) ?? '[]');
      if (Array.isArray(ids)) return ids.filter((id) => typeof id === 'string');
    } catch {
      // A malformed preference cannot supply a layer definition.
    }
    return [];
  }
  let counterIds = $state.raw(readCounters());
  let counter = $state.raw<CounterGroup>();
  const favorites = $derived(
    counterGroups.filter(
      (group) =>
        counterIds.includes(group.id) &&
        s.favoriteSearch.matches(group.name + ' PP counter HUD', 'lazer'),
    ),
  );
  function favoriteCounter(group: CounterGroup, save: boolean) {
    const ids = readCounters().filter((id) => id !== group.id);
    if (save) ids.push(group.id);
    try {
      s.write(counterKey, ids);
      counterIds = ids;
      s.notice = save
        ? group.name + ' saved to Studio Favorites.'
        : group.name + ' removed from Favorites. Existing layers stay in the skin.';
    } catch (error) {
      s.problem = message(error);
    }
  }
  // Consume the host handoff once, after Studio has restored its session and pending edits.
  let handled: typeof counterRequest;
  $effect(() => {
    if (!visible || !s.ready || s.busy || !counterRequest || handled === counterRequest) return;
    const request = counterRequest;
    untrack(() => {
      handled = request;
      onCounterHandled?.();
      const group = counterGroups.find((item) => item.id === request.id);
      if (!group) {
        s.problem = 'This counter is unavailable. Choose a supported design in PP Counter.';
        return;
      }
      task = undefined;
      reviewed = undefined;
      linkOpen = false;
      counter = undefined;
      s.issueList = undefined;
      p.page = 'viewer';
      if (request.favorite) {
        s.favoriteSearch.query = '';
        s.favoriteSearch.source = '';
        go('favorites');
        favoriteCounter(group, true);
      } else {
        counter = group;
      }
    });
  });
  function dropReplay(token: number) {
    void s.run(async () => {
      await p.load(async () => {
        const recording = await viewer.drop(token);
        if (!recording) throw Error('Could not load this replay. Drop the file again.');
        return recording;
      });
      if (!p.replay || p.problem || p.pending) return;
      s.modsOpen = false;
      s.scene = 'hud';
      go(s.draft ? 'workspace' : 'library');
      if (!s.draft) s.notice = 'Replay loaded. Open or create a skin to preview it.';
    });
  }
  function dropSkin(token: number, client: 'stable' | 'lazer') {
    if (!studio) return;
    const bridge = studio;
    void s.run(async () => {
      const request = s.comparisonRequest;
      await s.openFiles(await bridge.drop(token), client, undefined, !!request, request);
      p.page = 'viewer';
    });
  }
  function dropAssets(token: number, action: 'add' | 'upload' | 'import') {
    if (!studio) return;
    const bridge = studio;
    void s.run(async () => {
      const files = await bridge.drop(token);
      if (action === 'upload') await s.keep(files);
      else s.assets(files, action === 'add');
    });
  }
  $effect(() => {
    if (
      ((!visible || s.page !== 'workspace' || showSearch) && !s.links.slots.length) ||
      playback.playing
    )
      untrack(() => p.pause());
    if (!visible) untrack(() => s.stop());
  });
  // Decode at the session boundary. The editor is unmounted while browsing
  // the library, but every linked stage still needs the current projection.
  const linked = $derived(s.links.slots.length > 0);
  const rendering = $derived(linked || (visible && s.page === 'workspace' && !showSearch));
  $effect(() => {
    s.links.scene = s.scene === 'song-select' && s.modsOpen ? 'mods' : s.scene;
    s.links.grade = s.grade;
    const [width, height] = s.ratio.split(':').map(Number);
    s.links.ratio = width! / height!;
  });
  $effect(() => {
    if (!rendering || !s.draft) return;
    const d = s.draft,
      mode = s.mode,
      scene = s.scene;
    const candidate =
      s.layoutReview ??
      (linked && visible && (s.page === 'elements' || s.page === 'sounds') && s.proposal?.base === d
        ? s.proposal
        : undefined);
    const files = candidate?.files ?? d.files;
    let cancelled = false;
    const timer = setTimeout(async () => {
      s.preparing = true;
      try {
        const projected = d.client === 'lazer' ? previewLayout(files, mode) : files;
        const skin = await parseSkin(projected, p.audio.audio, s.previewCache, scene);
        if (cancelled) return;
        skin.client = d.client;
        skin.proposed = candidate?.label;
        p.skins = [skin];
        s.previewCache = { skin, files: projected };
        s.previewError = '';
      } catch (error) {
        if (!cancelled) s.previewError = message(error);
      } finally {
        if (!cancelled) s.preparing = false;
      }
    }, 65);
    return () => {
      cancelled = true;
      clearTimeout(timer);
      s.preparing = false;
    };
  });
  const compare = $derived(s.view === 'compare' || s.view === 'wipe');
  const needsReference = $derived(
    rendering && (compare || s.links.slots.some((x) => x.source === 'reference')),
  );
  let comparisonCache: typeof s.previewCache;
  $effect(() => {
    s.links.comparing = compare && !!s.donor;
  });
  $effect(() => {
    if (!needsReference || !s.donor) return;
    const donor = s.donor;
    let cancelled = false;
    const files = donor.client === 'lazer' ? previewLayout(donor.files, s.mode) : donor.files;
    void parseSkin(files, p.audio.audio, comparisonCache, s.scene)
      .then((skin) => {
        if (cancelled) return;
        skin.client = donor.client;
        comparisonCache = { skin, files };
        p.reference = skin;
      })
      .catch((error) => {
        if (!cancelled) s.problem = message(error);
      });
    return () => {
      cancelled = true;
      p.reference = undefined;
    };
  });
  $effect(() => p.audio.volumes(p.volume, p.music));
  $effect(() => {
    if (visible) {
      untrack(() => p.resumeMedia());
      return;
    }
    if (s.links.slots.length) return;
    const idle = setTimeout(() => {
      s.previewCache = undefined;
      comparisonCache = undefined;
      p.skins = [];
      p.suspendMedia();
      s.sourceIndex = [];
      s.releaseIndex();
    }, 25000);
    return () => clearTimeout(idle);
  });
  onDestroy(() => {
    s.stop();
    p.destroy();
  });
  function manage(t: Task) {
    if (t === 'overwrite') destinations = choices;
    name = t === 'new' ? '' : (s.draft?.name ?? '') + (t === 'copy' ? ' copy' : '');
    target =
      t === 'overwrite' ? (choices[0]?.id ?? '') : t === 'new' ? '' : (s.draft?.client ?? '');
    task = t;
    s.problem = '';
  }
  async function submit() {
    const t = task;
    await s.run(async () => {
      if (t === 'new' || t === 'copy') {
        if (target !== 'stable' && target !== 'lazer') throw Error('Choose a game client.');
        await s.create(name, target, t === 'copy');
      } else if (t === 'rename') {
        const clean = s.validName(name);
        s.edit(rename(s.draft!.files, clean), clean);
      } else if (t === 'overwrite') {
        const destination = destinations.find((d) => d.id === target);
        if (!destination) throw Error('Select the working copy to replace.');
        await s.overwrite(destination);
      }
      task = undefined;
    });
  }
  function reviewSave() {
    void s.run(async () => {
      reviewed = await s.reviewSave();
    });
  }
  function shortcut(e: KeyboardEvent) {
    if (!visible || !s.ready || !s.draft || showSearch || library || e.defaultPrevented) return;
    const save = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's';
    if (save) e.preventDefault();
    if (s.layoutReview && save) return;
    if (
      counter ||
      task ||
      reviewed ||
      s.issueList ||
      s.busy ||
      (e.target instanceof Element && e.target.closest('[role="dialog"]'))
    )
      return;
    if (save) {
      if (e.target instanceof HTMLInputElement) e.target.blur();
      reviewSave();
      return;
    }
    if (
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement ||
      e.target instanceof HTMLSelectElement
    )
      return;
    if ((e.ctrlKey || e.metaKey) && ['z', 'y'].includes(e.key.toLowerCase())) {
      e.preventDefault();
      s.undo(e.shiftKey || e.key.toLowerCase() === 'y');
    }
  }
  let iniProblem = $state('');
  let ini = $derived.by(() => {
    try {
      return s.draft ? readText(s.draft.files) : '';
    } catch {
      return null;
    }
  });
  let lastInput = 0;
  let previousEdit: typeof s.draft;
  function updateIni(v: string) {
    if (!s.draft || ini === null) return;
    const now = Date.now();
    const next = setText(s.draft.files, 'skin.ini', v);
    s.edit(next, undefined, previousEdit === s.draft && now - lastInput < 750 && s.past.length > 0);
    previousEdit = s.draft;
    lastInput = now;
    iniProblem = v.split(/\r?\n/).some((line) => !/^\s*(?:$|\[.*?\]|\/\/|;|[^:]+:)/.test(line))
      ? 'Check for a missing colon or malformed section. Unknown settings are preserved.'
      : '';
  }
</script>

<svelte:window
  onstorage={(e) => {
    if (e.key === 'studio.favorites') s.refreshFavorites();
    if (e.key === 'studio.' + counterKey) counterIds = readCounters();
  }}
  onpopstate={restoreHistory}
  onkeydown={shortcut}
/>
{#snippet rail()}
  <RailGroup label="Skin Studio">
    {#each sections as item (item[0])}
      {#if s.draft || item[0] === 'library' || item[0] === 'favorites' || item[0] === 'examples'}<RailItem
          icon={item[1]}
          current={s.page === item[0]}
          onclick={() => go(item[0])}
        >
          {pages[item[0]]}
        </RailItem>{/if}
    {/each}
  </RailGroup>
  {#if edit && backToToolbox}<RailGroup label="Opened from">
      <RailItem icon="ArrowLeft" href="#replay-viewer">Return to Replay Viewer</RailItem>
    </RailGroup>{/if}
{/snippet}
{#if visible}
  <AppShell
    name="Skin Studio"
    {rail}
    {backToToolbox}
    settings={{
      current: s.page === 'settings',
      label: 'Global Settings',
      onclick: () => go('settings'),
    }}
  >
    {#if !s.ready}<Note live>Opening working copies…</Note>
    {:else}
      {#if s.problem || p.problem || s.saveError}
        <Layout kind="strip">
          <Icon name="TriangleAlert" /><Note live>{s.problem || p.problem || s.saveError}</Note>
          {#if s.saveError}<Button onclick={() => s.persist()}>Retry recovery</Button>{:else}<Button
              variant="ghost"
              onclick={() => {
                s.problem = '';
                p.problem = '';
              }}
            >
              Dismiss
            </Button>{/if}
        </Layout>
      {/if}
      {#if linked && s.page !== 'workspace' && s.previewError}<Note live>
          {s.previewError}
        </Note>{/if}
      {#if s.notice}<Note live>{s.notice}</Note>{/if}
      {#if showSearch}
        <ReplayBrowser {viewer} {p} filters={s.filters} online={() => (linkOpen = true)}>
          {#snippet back()}
            <Button variant="outline" onclick={() => (p.page = 'viewer')}>
              <Icon name="ArrowLeft" />Back to workspace
            </Button>
          {/snippet}
        </ReplayBrowser>
        {#if linkOpen}<ScoreLink
            bind:open={linkOpen}
            load={(url) => void p.load(() => viewer.online(url))}
          />{/if}
      {:else}
        {@const d = s.draft}
        <PageHeader
          title={s.page === 'workspace' && d ? d.name : pages[s.page]}
          description={d && !library
            ? (s.page === 'workspace' ? '' : d.name + ' · ') +
              'osu!' +
              d.client +
              (d.installed?.author ? ' · ' + d.installed.author : '') +
              ' · ' +
              (s.saving
                ? 'Updating recovery…'
                : s.saveError
                  ? 'Unsaved changes'
                  : 'Working copy saved for recovery')
            : undefined}
        >
          {#snippet actions()}
            {#if d && !library}
              <Layout kind="row">
                <Button
                  size="icon-sm"
                  variant={favorite ? 'secondary' : 'ghost'}
                  aria-label={favorite ? 'Unfavorite skin' : 'Favorite skin'}
                  aria-pressed={favorite}
                  onclick={() => s.star(d)}
                >
                  <Icon name="Star" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="outline"
                  aria-label="Undo"
                  disabled={!s.past.length || s.busy}
                  onclick={() => s.undo()}
                >
                  <Icon name="RotateCcw" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="outline"
                  aria-label="Redo"
                  disabled={!s.future.length || s.busy}
                  onclick={() => s.undo(true)}
                >
                  <Icon name="Redo2" />
                </Button>
                <Select
                  label="Manage skin"
                  compact
                  options={[
                    { value: '', label: 'Manage skin' },
                    { value: 'rename', label: 'Rename' },
                    { value: 'copy', label: 'Duplicate' },
                    ...(choices.length ? [{ value: 'overwrite', label: 'Overwrite copy…' }] : []),
                    { value: 'new', label: 'New skin' },
                  ]}
                  bind:value={
                    () => '',
                    (v) => {
                      if (v) manage(v as Task);
                    }
                  }
                />
                <Button variant="outline" onclick={() => go('library')}>
                  <Icon name="Palette" />Switch skin
                </Button>
                <Button
                  disabled={s.busy || !!s.layoutReview}
                  title="Save in Studio (Ctrl+S)"
                  onclick={reviewSave}
                >
                  Save edits
                </Button>
                <Button
                  variant="outline"
                  disabled={s.busy || !!s.layoutReview}
                  onclick={() => s.run(() => s.check())}
                >
                  <Icon name="Download" />Export skin
                </Button>
              </Layout>
            {/if}
          {/snippet}
        </PageHeader>
        {#if s.page === 'settings'}<GlobalSettings />
        {:else if s.page === 'examples'}<Examples {s} />
        {:else if library}
          <Library {s} {manage}>
            {#snippet counters()}
              {#if favorites.length}
                <Panel title="PP counters" icon="Layers">
                  {#each favorites as group (group.id)}
                    <Layout kind="list-row">
                      <strong>{group.name}</strong>
                      <Layout kind="row">
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={s.busy}
                          aria-label={'Add ' + group.name + ' to skin'}
                          onclick={() => (counter = group)}
                        >
                          Add to skin
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={s.busy}
                          aria-label={'Unfavorite ' + group.name}
                          onclick={() => favoriteCounter(group, false)}
                        >
                          Unfavorite
                        </Button>
                      </Layout>
                    </Layout>
                  {/each}
                </Panel>
              {/if}
            {/snippet}
          </Library>
        {:else if d}
          {#if s.page === 'workspace'}<Workspace {s} />
          {:else if s.page === 'folders'}{#key d.id}<Folders {s} />{/key}{:else if s.page === 'ini'}
            <SkinControls {s} expanded />
            <Panel title="Configuration" icon="TextCursorInput">
              <Note>
                Studio keeps a recovery copy as you type. Choose Save edits to keep a version you
                can restore. Use Rename to update both the skin name and lazer metadata.
              </Note>
              {#if ini === null}<Note>
                  Unable to decode this file safely. The original is preserved.
                </Note>
              {:else}<TextEditor
                  label="skin.ini source"
                  bind:value={() => ini ?? '', updateIni}
                />{/if}
              {#if iniProblem}<Note live>{iniProblem}</Note>{/if}
            </Panel>
          {:else}{#key s.page}<AssetLibrary {s} sounds={s.page === 'sounds'} />{/key}
          {/if}
        {/if}
      {/if}
    {/if}
  </AppShell>
  <Modal
    title={reviewed?.saved ? 'Overwrite saved edits?' : 'Save edits in Skin Studio?'}
    description="Save the current working copy in this app."
    bind:open={
      () => !!reviewed,
      (open) => {
        if (!open) reviewed = undefined;
      }
    }
  >
    {#if reviewed}
      {@const copy = reviewed}
      <Layout kind="inset">
        {#if copy.saved}
          <Note>
            Overwrite “{copy.saved.name}” saved on {new Date(copy.saved.modified).toLocaleString()}
            with the current edits to “{copy.name}” (osu!{copy.client})? This replaces the saved
            version. To keep both, cancel and choose Duplicate under Manage skin.
          </Note>
        {:else}
          <Note>
            Save “{copy.name}” (osu!{copy.client}) on this device. You can restore this version from
            the skin library even after making more edits.
          </Note>
        {/if}
        <Note>
          Installed skins and imported files stay unchanged. Use Export skin to create a separate
          .osk archive.
        </Note>
        {#if s.problem}<Note live>{s.problem}</Note>{/if}
        <Layout kind="actions">
          <Button variant="ghost" disabled={s.busy} onclick={() => (reviewed = undefined)}>
            Cancel
          </Button>
          <Button
            variant={copy.saved ? 'destructive' : 'default'}
            disabled={s.busy}
            onclick={() =>
              s.run(async () => {
                await s.saveEdits(copy);
                reviewed = undefined;
              })}
          >
            {copy.saved ? 'Confirm overwrite' : 'Save in Studio'}
          </Button>
        </Layout>
      </Layout>
    {/if}
  </Modal>
  <Modal
    title={task ? tasks[task] : 'Manage skin'}
    description="Changes affect Studio working copies only."
    bind:open={
      () => !!task,
      (v) => {
        if (!v) task = undefined;
      }
    }
  >
    <Layout kind="inset">
      {#if task === 'new'}
        <Select
          label="Game client"
          options={[
            { label: 'Choose a client…', value: '' },
            { label: 'osu!stable', value: 'stable' },
            { label: 'osu!lazer', value: 'lazer' },
          ]}
          bind:value={target}
        />
      {/if}
      {#if task === 'overwrite'}
        <Select
          label="Working copy to replace"
          options={destinations.map((item) => ({
            label: item.name + ' · ' + new Date(item.modified).toLocaleString(),
            value: item.id,
          }))}
          bind:value={target}
        />
        <Note>
          Replace its working files with {s.draft?.name}. Saved edits stay intact. You can restore
          the previous revision from the skin library until the next edit.
        </Note>
      {:else}<Field label="Skin name" bind:value={name} placeholder="Name your skin" />
        <Note>
          {target === 'stable'
            ? 'Fixed HUD positions and skin.ini overrides.'
            : target === 'lazer'
              ? 'Movable HUD layers and custom images.'
              : 'Choose which game this skin is for.'} Original game files are never edited.
        </Note>
      {/if}
      {#if s.problem}<Note live>{s.problem}</Note>{/if}
      <Layout kind="actions">
        <Button variant="ghost" onclick={() => (task = undefined)}>Cancel</Button><Button
          disabled={s.busy || !target || (!name.trim() && task !== 'overwrite')}
          onclick={submit}
        >
          {task === 'new'
            ? 'Create skin'
            : task === 'copy'
              ? 'Duplicate'
              : task === 'rename'
                ? 'Rename'
                : 'Confirm overwrite'}
        </Button>
      </Layout>
    </Layout>
  </Modal>
  <Modal
    title="Export checks"
    description="Resolve blocking issues before exporting your archive."
    bind:open={
      () => s.issueList !== undefined,
      (v) => {
        if (!v) s.issueList = undefined;
      }
    }
  >
    <Layout kind="inset">
      {#if s.draft?.client === 'lazer'}<Note>
          Lazer identifies skins by their configuration. Rename a duplicate before importing an
          artwork-only or sound-only revision as a separate skin.
        </Note>{/if}
      {#each s.issueList ?? [] as issue, i (i)}
        <Layout kind="between">
          <Note>{issue.fatal ? 'Blocked' : 'Check'} · {issue.file} · {issue.message}</Note>
          <Button
            size="sm"
            variant="outline"
            onclick={() => {
              s.source = 'draft';
              s.query = issue.file;
              s.selected = issue.file;
              s.issueList = undefined;
              s.page = issue.file.toLowerCase() === 'skin.ini' ? 'ini' : 'elements';
            }}
          >
            Inspect file
          </Button>
        </Layout>
      {:else}<Note>No problems found in the supported checks.</Note>{/each}
      <Note>
        Export the current working copy as a complete .osk skin. Your saved edits in Studio stay
        unchanged. Choose a destination outside your game folders. Existing archives require
        confirmation.
      </Note>
      {#if s.problem}<Note live>{s.problem}</Note>{/if}
      <Button
        disabled={s.busy || s.issueList?.some((item) => item.fatal)}
        onclick={() => s.run(() => s.export())}
      >
        Export .osk
      </Button>
    </Layout>
  </Modal>
  {#if counter}
    <AddCounter {s} group={counter} close={() => (counter = undefined)} />
  {/if}
  <DropPrompt
    {viewer}
    {p}
    studio={{
      busy: !s.ready || s.busy,
      dialogOpen:
        !!counter || linkOpen || !!task || !!s.issueList || !!reviewed || s.layoutDialogOpen,
      draft: s.draft?.name,
      replay: dropReplay,
      skin: dropSkin,
    }}
  >
    {#snippet assets(names, accept, busy)}
      {#if s.draft}
        <Note>
          Files with matching names will be replaced. Undo restores them. For animation, use
          numbered PNG frames.
        </Note>
        {#if names.some(isImage) && s.draft.client === 'lazer'}
          <Button disabled={busy} onclick={() => accept((token) => dropAssets(token, 'add'))}>
            Add images to {s.scene === 'hud' ? 'HUD' : s.scene}
          </Button>
        {/if}
      {:else}
        <Note>Open or create a skin to use these files from Toolbox uploads.</Note>
      {/if}
      <Button
        disabled={busy}
        variant="secondary"
        onclick={() => accept((token) => dropAssets(token, 'upload'))}
      >
        Save to Toolbox uploads
      </Button>
      {#if s.draft}
        <Button
          disabled={busy}
          variant="outline"
          onclick={() => accept((token) => dropAssets(token, 'import'))}
        >
          Import files only
        </Button>
      {/if}
    {/snippet}
  </DropPrompt>
{/if}
