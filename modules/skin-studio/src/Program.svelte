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
    ReplaySearch,
    message,
    type Viewer,
    type InstalledSkin,
  } from '@osu-toolbox/module-replay-viewer/studio';
  import type { StudioBridge } from './desktop';
  import { Studio, type Page } from './studio.svelte';
  import { readText, rename, setText, matches, isImage } from './draft';
  import Library from './Library.svelte';
  import AssetLibrary from './AssetLibrary.svelte';
  import Workspace from './Workspace.svelte';
  let {
    visible = true,
    viewer,
    studio,
    edit,
    backToToolbox,
  }: {
    visible?: boolean;
    viewer: Viewer;
    studio?: StudioBridge;
    edit?: InstalledSkin;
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
  let name = $state('');
  let target = $state('');
  let link: InstalledSkin | undefined;
  let started = false;
  let activeId = $derived(s.draft?.id);
  let incoming = $state.raw<{ token: number; names: string[] }>();
  let showSearch = $derived(p.page === 'recent');
  let choices = $derived(
    s.summaries.filter((d) => d.id !== s.draft?.id && d.client === s.draft?.client),
  );
  const pages = {
    library: 'Skin library',
    workspace: 'Workspace',
    elements: 'Element library',
    sounds: 'Sounds',
    ini: 'skin.ini',
    favorites: 'Favorites',
    settings: 'Global Settings',
  };
  const sections = [
    ['library', 'Palette'],
    ['workspace', 'LayoutGrid'],
    ['elements', 'Layers'],
    ['sounds', 'Volume2'],
    ['ini', 'TextCursorInput'],
    ['favorites', 'Star'],
  ] as const;
  let library = $derived(['library', 'favorites', 'settings'].includes(s.page));
  let favorite = $derived(s.draft && s.favorites.some((f) => !f.asset && matches(f, s.draft!)));
  const restoreHistory = screenHistory({
    active: () => visible && s.ready,
    read: () => ({ page: showSearch ? 'search' : s.page, screen: s.page, search: showSearch }),
    restore: ({ screen, search }) => {
      task = undefined;
      s.issueList = undefined;
      s.page = screen;
      p.page = search ? 'recent' : 'viewer';
    },
  });
  function go(page: Page) {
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
        p.page = 'viewer';
        void s.run(() => s.open(skin));
      }
    });
  });
  $effect(() => {
    if (!visible || !studio || !activeId) return;
    const bridge = studio;
    let done = false;
    let unsubscribe: (() => void) | undefined;
    void bridge
      .listen((token, names) => {
        if (!done) incoming = { token, names };
      })
      .then((fn) => {
        if (done) {
          fn();
          return;
        }
        unsubscribe = fn;
        return bridge.active(true);
      })
      .catch((e) => (s.problem = message(e)));
    return () => {
      done = true;
      unsubscribe?.();
      incoming = undefined;
      void bridge.active(false).catch(() => {});
    };
  });
  $effect(() => {
    if (!visible || s.page !== 'workspace' || showSearch || playback.playing)
      untrack(() => p.pause());
    if (!visible) untrack(() => s.stop());
  });
  onDestroy(() => {
    s.stop();
    p.destroy();
  });
  function manage(t: Task) {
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
        const destination = choices.find((d) => d.id === target);
        if (!destination) throw Error('Select the working copy to replace.');
        await s.overwrite(destination);
      }
      task = undefined;
    });
  }
  function shortcut(e: KeyboardEvent) {
    if (
      !visible ||
      !s.ready ||
      !s.draft ||
      task ||
      s.issueList ||
      s.busy ||
      showSearch ||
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
  }}
  onpopstate={restoreHistory}
  onkeydown={shortcut}
/>
{#snippet rail()}
  <RailGroup label="Skin Studio">
    {#each sections as item (item[0])}
      {#if s.draft || item[0] === 'library' || item[0] === 'favorites'}<RailItem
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
          {#if s.saveError}<Button onclick={() => s.persist()}>Retry save</Button>{:else}<Button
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
      {#if s.notice}<Note live>{s.notice}</Note>{/if}
      {#if showSearch}
        <PageHeader title="Preview map or replay" />
        <Button variant="outline" onclick={() => (p.page = 'viewer')}>Back to workspace</Button>
        <ReplaySearch {viewer} {p} filters={s.filters} />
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
              (s.saving ? 'Saving…' : s.saveError ? 'Unsaved changes' : 'Working copy saved')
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
                <Button disabled={s.busy} onclick={() => s.run(() => s.check())}>
                  <Icon name="Download" />Export skin
                </Button>
              </Layout>
            {/if}
          {/snippet}
        </PageHeader>
        {#if s.page === 'settings'}<GlobalSettings />
        {:else if library}<Library {s} {manage} />
        {:else if d}
          {#if s.page === 'workspace'}<Workspace {s} />
          {:else if s.page === 'ini'}
            <Panel title="Configuration" icon="TextCursorInput">
              <Note>
                Edits save to the working copy. Undo to recover an earlier edit. Use Rename to
                update both the skin name and lazer metadata.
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
          options={choices.map((item) => ({
            label: item.name + ' · ' + new Date(item.modified).toLocaleString(),
            value: item.id,
          }))}
          bind:value={target}
        />
        <Note>
          Replace its contents with {s.draft?.name}. You can restore the previous revision from the
          skin library until the next edit.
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
    description="Resolve blocking issues before saving your archive."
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
        Choose a destination outside your game folders. Existing archives require confirmation.
      </Note>
      {#if s.problem}<Note live>{s.problem}</Note>{/if}
      <Button
        disabled={s.busy || s.issueList?.some((item) => item.fatal)}
        onclick={() => s.run(() => s.export())}
      >
        Save .osk
      </Button>
    </Layout>
  </Modal>
  <Modal
    title="Add files to draft?"
    description="Confirm the files dropped here."
    bind:open={
      () => !!incoming,
      (v) => {
        if (!v) incoming = undefined;
      }
    }
  >
    <Layout kind="inset">
      <Note>{incoming?.names.join(' · ')}</Note><Note>
        Files with matching names will be replaced. Undo restores them. For animation, use numbered
        PNG frames.
      </Note>
      {#if incoming?.names.some(isImage) && s.draft?.client === 'lazer'}<Button
          onclick={() =>
            s.run(async () => {
              const files = await studio!.drop(incoming!.token);
              incoming = undefined;
              s.assets(files, true);
            })}
        >
          Add images to HUD
        </Button>{/if}
      <Button
        variant="outline"
        onclick={() =>
          s.run(async () => {
            const files = await studio!.drop(incoming!.token);
            incoming = undefined;
            s.assets(files, false);
          })}
      >
        Import files only
      </Button>
    </Layout>
  </Modal>
{/if}
