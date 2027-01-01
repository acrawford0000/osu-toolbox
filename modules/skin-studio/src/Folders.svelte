<script lang="ts">
  import {
    Layout,
    Panel,
    Button,
    Note,
    Icon,
    Modal,
    Field,
    Select,
    MediaCover,
    Pager,
  } from '@osu-toolbox/ui';
  import { onMount } from 'svelte';
  import type { Studio } from './studio.svelte';
  import { isImage, imageUrl, type Draft } from './draft';
  import { viewerImage } from './artwork-pixels';
  import { entries, validPart, proposal, fileDetails, reconcileFolders } from './files';
  let { s }: { s: Studio } = $props();
  const view = $derived(s.folders);
  let picker = $state<HTMLButtonElement | null>(null);
  let create = $state<HTMLButtonElement | null>(null);
  let trigger: HTMLElement | null = null;
  let base = $state.raw<Draft>();
  onMount(() => {
    if (s.draft) reconcileFolders(view, s.draft.files);
    if (view.returnToPicker) {
      view.returnToPicker = false;
      picker?.focus({ preventScroll: true });
    }
    return cancelPreview;
  });
  let open = $state(false);
  let name = $state('');
  let action = $state<'right' | 'copy' | 'delete' | 'rename' | 'create'>('create');
  let file = $state('');
  let preview = $state(false);
  let viewerIssue = $state('');
  let opening = $state(false);
  let pending: number | undefined;
  let imageTrigger: HTMLElement | null = null;
  let currentImage: (() => boolean) | undefined;
  function cancelPreview() {
    window.clearTimeout(pending);
    pending = undefined;
    currentImage = undefined;
  }
  function cancelPending() {
    if (!preview) cancelPreview();
  }
  function selectImage(
    row: HTMLElement,
    side: number,
    skin: Draft,
    path: string,
    key: string,
    clicks: number,
  ) {
    cancelPreview();
    if (s.busy || opening) return;
    const page = view.pages[side];
    const current = () =>
      currentImage === current &&
      row.isConnected &&
      row.getClientRects().length > 0 &&
      s.page === 'folders' &&
      !s.busy &&
      !open &&
      view.paths[side] === path &&
      view.pages[side] === page &&
      (side ? s.donor : s.draft) === skin;
    currentImage = current;
    imageTrigger = row;
    file = path + key;
    source = skin;
    viewerIssue = '';
    if (!s.bridge?.openImage || clicks === 0) preview = true;
    else if (clicks === 2) void openImage();
    else if (clicks === 1) {
      // Allow the second click to reach this same button before the preview traps focus.
      pending = window.setTimeout(() => {
        if (current()) preview = true;
      }, 500);
    }
  }
  async function openImage() {
    const launch = s.bridge?.openImage;
    const current = currentImage;
    const content = source?.files[file];
    if (!launch || !current || opening || !content) return;
    if (!current()) {
      viewerIssue = 'The skin changed. Close the preview and select the image again.';
      return;
    }
    opening = true;
    viewerIssue = '';
    try {
      const raster = await viewerImage(file, content);
      if (current()) await launch(raster);
    } catch (error) {
      if (current()) {
        viewerIssue =
          typeof error === 'string'
            ? error
            : 'Could not read this image. Choose a valid PNG, JPEG or WebP within the Studio image limits.';
        preview = true;
      }
    } finally {
      opening = false;
    }
  }
  let source = $state.raw<Draft>();
  let target = $state.raw<Draft>();
  let dest = $state('');
  let writing = $state(false);
  const right = $derived(action === 'right');
  const destination = $derived(
    dest + name + (action === 'create' || file.endsWith('/') ? '/' : ''),
  );
  let issue = $state('');
  let confirm = $derived.by(() => {
    if (!open || !s.draft || !source || !target) return;
    if (
      s.draft !== base ||
      (action === 'copy' && s.donor !== source) ||
      (right && s.editableDonor?.draft !== target) ||
      dest !== view.paths[right ? 1 : 0]
    )
      return 'The skin changed. Close this dialog and select the item again.';
    if (action === 'create' && !name) return;
    if (action !== 'delete' && (!validPart(name) || (dest + name).length > 240))
      return 'Choose a valid, shorter name without path separators.';
    if (action === 'create') return;
    try {
      return proposal(
        target.files,
        source.files,
        file,
        destination,
        action === 'right' ? 'copy' : action,
        right ? [] : view.empty,
      );
    } catch (e) {
      return String(e);
    }
  });
  function choose(op: typeof action, d: Draft, path: string, key: string) {
    if (s.busy) return;
    target = op === 'right' ? s.editableDonor?.draft : s.draft;
    if (!target) return;
    dest = view.paths[op === 'right' ? 1 : 0] ?? '';
    trigger = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    base = s.draft;
    file = path + key;
    name = key.replace(/\/$/, '');
    source = d;
    action = op;
    issue = '';
    open = true;
  }
  async function apply() {
    if (s.busy || typeof confirm === 'string' || (action === 'create' && !name)) return;
    if (action === 'create') {
      if (
        entries(s.draft!.files, dest, view.empty).some(
          (x) => x.replace(/\/$/, '').toLowerCase() === name.toLowerCase(),
        )
      ) {
        issue = 'Choose a valid, unused folder name.';
        return;
      }
      view.empty = [...view.empty, destination];
    } else if (confirm) {
      const change = confirm;
      if (right && source && target) {
        const from = source,
          to = target;
        writing = true;
        let done = false;
        await s.run(async () => {
          await s.copyRight(from, to, change.next);
          done = true;
        });
        writing = false;
        if (!done) {
          issue = s.problem + ' Close this dialog and choose Skin 2 again before retrying.';
          return;
        }
        open = false;
        return;
      }
      if (change.count) s.edit(change.next);
      view.empty = change.folders;
      s.notice =
        action === 'delete'
          ? 'Deleted ' + file + '.'
          : (action === 'copy' ? 'Copied to ' : 'Renamed to ') + destination + '.';
    } else return;
    open = false;
  }
  function go(side: number, path: string) {
    view.paths[side] = path;
    view.pages[side] = 0;
  }
</script>

<svelte:window onpointerdown={cancelPending} onkeydown={cancelPending} />

<Layout kind="between">
  <Note>
    {#if s.editableDonor}Both panes are Studio working copies.{:else}Choose a different Studio
      working copy to enable Copy right.{/if} Empty folders last until you switch working copies or close
    Studio. Copy a file into one to keep it.
  </Note>
  {#if opening && !preview}
    <Note live>Opening a temporary image. Wait for the viewer before choosing another image.</Note>
  {:else if s.bridge?.openImage}
    <Note>Double-click an image to open a temporary PNG copy in your system viewer.</Note>
  {/if}
  <Select
    label="Thumbnails"
    options={[
      { value: 'thumb', label: 'Small' },
      { value: 'compact', label: 'Large' },
    ]}
    bind:value={view.size}
  />
  <Button bind:ref={create} onclick={() => choose('create', s.draft!, view.paths[0] ?? '', '')}>
    New folder
  </Button>
  <Button
    variant="outline"
    bind:ref={picker}
    disabled={s.busy}
    onclick={() => {
      view.returnToPicker = true;
      s.choosingComparison = true;
      s.comparisonTarget = 'folders';
      s.page = 'library';
    }}
  >
    Choose Skin 2
  </Button>
</Layout>
<Layout kind="duo">
  {#each [s.draft, s.donor] as skin, i (i)}
    {@const path = view.paths[i] ?? ''}
    {@const rows = skin ? entries(skin.files, path, i ? [] : view.empty) : []}
    {@const page = Math.min(view.pages[i] ?? 0, Math.max(0, Math.ceil(rows.length / 12) - 1))}
    <Panel title={skin ? skin.name + ' · osu!' + skin.client : 'Skin 2'} icon="FolderOpen">
      {#if skin}
        <Layout kind="row">
          <Button
            size="sm"
            variant="outline"
            disabled={!path}
            onclick={() => go(i, path.replace(/[^/]+\/$/, ''))}
          >
            Up
          </Button><strong>/{path}</strong>
        </Layout>
        {#each rows.slice(page * 12, page * 12 + 12) as key (key)}
          {@const data = skin.files[path + key]}
          {@const folder = key.endsWith('/')}
          {@const picture = data && isImage(key) ? imageUrl(key, data) : undefined}
          <Layout kind="between">
            <Button
              variant="row"
              size="auto"
              aria-disabled={picture && (opening || s.busy) ? true : undefined}
              title={fileDetails(path + key, data, !!picture)}
              onclick={(event) => {
                if (folder) go(i, path + key);
                else if (picture)
                  selectImage(event.currentTarget, i, skin, path, key, event.detail);
                else if (!i) choose('rename', skin, path, key);
              }}
            >
              {#if picture}<MediaCover
                  src={picture}
                  heading=""
                  byline=""
                  size={view.size === 'thumb' ? 'thumb' : 'compact'}
                />{:else if folder}<Icon name="FolderOpen" />{/if}{key}
            </Button>
            <Layout kind="line">
              {#if i}<Button
                  size="sm"
                  variant="outline"
                  aria-label={'Copy left · ' + key}
                  onclick={() => choose('copy', skin, path, key)}
                >
                  Copy left
                </Button>
              {:else}
                {#if s.editableDonor && (!folder || Object.keys(skin.files).some( (file) => file.startsWith(path + key) ))}
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={s.busy}
                    aria-label={'Copy right · ' + key}
                    onclick={() => choose('right', skin, path, key)}
                  >
                    Copy right
                  </Button>
                {/if}
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={'Rename ' + key}
                  onclick={() => choose('rename', skin, path, key)}
                >
                  Rename
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={'Delete ' + key}
                  onclick={() => choose('delete', skin, path, key)}
                >
                  <Icon name="Trash2" />
                </Button>
              {/if}
            </Layout>
          </Layout>
        {:else}<Note>This folder is empty.</Note>{/each}
        {#if rows.length > 12}<Pager
            {page}
            size={12}
            total={rows.length}
            noun="items"
            change={async (n) => {
              view.pages[i] = n;
            }}
          />{/if}
      {:else}<Note>Choose a second skin to browse and copy files from it.</Note>{/if}
    </Panel>
  {/each}
</Layout>
<Modal
  bind:open={
    () => open,
    (v) => {
      if (!writing) open = v;
    }
  }
  returnFocus={() => (trigger?.isConnected ? trigger : create)}
  title={{
    copy: 'Copy to working skin',
    right: 'Copy right to Skin 2',
    rename: 'Rename',
    delete: 'Delete from working skin',
    create: 'New folder',
  }[action]}
  description={action === 'create' ? '/' + dest : source?.name + ' / ' + file}
>
  <Layout kind="inset">
    {#if action !== 'create'}<Note>{source?.name} / {file}</Note>{/if}
    {#if action !== 'delete'}<Note>
        Destination · {target?.name} / {destination} · osu!{target?.client}
      </Note><Field
        label="Name"
        disabled={writing}
        bind:value={
          () => name,
          (value) => {
            name = value;
            issue = '';
          }
        }
      />{/if}
    {#if typeof confirm === 'string'}<Note live>{confirm}</Note>{:else if confirm}<Note>
        {#if !confirm.count}This changes only temporary folders, including subfolders.
        {:else}
          {confirm.count}
          {confirm.count === 1 ? 'file' : 'files'}
          {#if action === 'copy' || right}
            · {confirm.overwritten} will be overwritten{/if}
          {#if right}
            · Switch skin → Restore previous revision recovers Skin 2 until its next edit. Saved
            edits stay pinned.
          {:else}· Undo restores the previous files.{/if}
        {/if}
      </Note>{/if}
    {#if issue}<Note live>{issue}</Note>{/if}
    <Button
      variant={action === 'delete' ? 'destructive' : 'default'}
      onclick={apply}
      disabled={typeof confirm === 'string' || s.busy || (action === 'create' && !name)}
    >
      {confirm && typeof confirm !== 'string' && confirm.overwritten
        ? 'Confirm overwrite'
        : 'Confirm'}
    </Button>
  </Layout>
</Modal>
<Modal
  bind:open={
    () => preview,
    (value) => {
      preview = value;
      if (!value) cancelPreview();
    }
  }
  title="Image preview"
  description={file}
  returnFocus={() => imageTrigger}
>
  {#snippet actions()}
    {#if s.bridge?.openImage}
      <Button variant="outline" size="sm" onclick={openImage} disabled={opening || s.busy}>
        {opening ? 'Opening…' : 'Open in system viewer'}
      </Button>
    {/if}
  {/snippet}
  {#if viewerIssue}<Note live>{viewerIssue}</Note>{/if}
  {#if preview && source?.files[file]}<MediaCover
      src={imageUrl(file, source.files[file]!)}
      heading={file}
      byline=""
      size="hero"
    />{/if}
</Modal>
