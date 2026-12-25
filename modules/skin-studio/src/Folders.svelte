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
  import type { Studio } from './studio.svelte';
  import { isImage, imageUrl, type Draft } from './draft';
  import { entries, validPart, proposal } from './files';
  let { s }: { s: Studio } = $props();
  let paths = $state(['', '']);
  let pages = $state([0, 0]);
  let empty = $state<string[]>([]);
  let size = $state('thumb');
  let open = $state(false);
  let name = $state('');
  let action = $state<'copy' | 'delete' | 'rename' | 'create'>('create');
  let file = $state('');
  let preview = $state(false);
  let source = $state.raw<Draft>();
  let dest = $derived(paths[0] ?? '');
  let issue = $state('');
  let confirm = $derived.by(() => {
    if (!open || !s.draft || !source || action === 'create') return;
    try {
      return proposal(
        s.draft.files,
        source.files,
        file,
        dest + name + (file.endsWith('/') ? '/' : ''),
        action,
      );
    } catch (e) {
      return String(e);
    }
  });
  function choose(op: typeof action, d: Draft, path: string, key: string) {
    file = path + key;
    name = key.replace(/\/$/, '');
    source = d;
    action = op;
    issue = '';
    open = true;
  }
  function apply() {
    if (action === 'create') {
      if (
        !validPart(name) ||
        entries(s.draft!.files, dest, empty).some(
          (x) => x.replace(/\/$/, '').toLowerCase() === name.toLowerCase(),
        )
      ) {
        issue = 'Choose a valid, unused folder name.';
        return;
      }
      empty = [...empty, dest + name + '/'];
    } else if (confirm && typeof confirm !== 'string') {
      const next = confirm.next;
      s.edit(next);
      empty = empty.filter((k) => !Object.keys(next).some((f) => f.startsWith(k)));
    } else return;
    open = false;
  }
  function go(side: number, path: string) {
    paths[side] = path;
    pages[side] = 0;
  }
</script>

<Layout kind="between">
  <Note>
    Changes apply to your working copy. Empty folders last until you leave this tab. Copy a file
    into one to keep it.
  </Note>
  <Select
    label="Thumbnails"
    options={[
      { value: 'thumb', label: 'Small' },
      { value: 'compact', label: 'Large' },
    ]}
    bind:value={size}
  />
  <Button onclick={() => choose('create', s.draft!, dest, '')}>New folder</Button>
  <Button
    variant="outline"
    onclick={() => {
      s.choosingComparison = true;
      s.page = 'library';
    }}
  >
    Choose Skin 2
  </Button>
</Layout>
<Layout kind="duo">
  {#each [s.draft, s.donor] as skin, i (i)}
    {@const path = paths[i] ?? ''}
    {@const rows = skin ? entries(skin.files, path, i ? [] : empty) : []}
    {@const page = Math.min(pages[i] ?? 0, Math.max(0, Math.ceil(rows.length / 12) - 1))}
    <Panel title={skin?.name ?? 'Skin 2'} icon="FolderOpen">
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
              title={path +
                key +
                (data ? ' · ' + Math.ceil((data.length * 0.75) / 1024) + ' KB' : '')}
              onclick={() => {
                if (folder) go(i, path + key);
                else if (picture) {
                  file = path + key;
                  source = skin;
                  preview = true;
                } else if (!i) choose('rename', skin, path, key);
              }}
            >
              {#if picture}<MediaCover
                  src={picture}
                  heading=""
                  byline=""
                  size={size === 'thumb' ? 'thumb' : 'compact'}
                />{:else if folder}<Icon name="FolderOpen" />{/if}{key}
            </Button>
            <Layout kind="line">
              {#if i}<Button
                  size="sm"
                  variant="outline"
                  onclick={() => choose('copy', skin, path, key)}
                >
                  Copy left
                </Button>
              {:else if empty.includes(path + key)}<Button
                  size="sm"
                  variant="ghost"
                  onclick={() => (empty = empty.filter((k) => !k.startsWith(path + key)))}
                >
                  Remove folder
                </Button>
              {:else}
                <Button size="sm" variant="ghost" onclick={() => choose('rename', skin, path, key)}>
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
              pages[i] = n;
            }}
          />{/if}
      {:else}<Note>Choose a second skin to browse and copy files from it.</Note>{/if}
    </Panel>
  {/each}
</Layout>
<Modal
  bind:open
  title={{
    copy: 'Copy to working skin',
    rename: 'Rename',
    delete: 'Delete from working skin',
    create: 'New folder',
  }[action]}
  description={action === 'create' ? '/' + dest : source?.name + ' / ' + file}
>
  <Layout kind="inset">
    {#if action !== 'delete'}<Note>Destination · {s.draft?.name} / {dest}</Note><Field
        label="Name"
        bind:value={name}
      />{/if}
    {#if typeof confirm === 'string'}<Note live>{confirm}</Note>{:else if confirm}<Note>
        {confirm.count} files · {confirm.overwritten} will be overwritten. Undo restores the previous
        files.
      </Note>{/if}
    {#if issue}<Note live>{issue}</Note>{/if}
    <Button onclick={apply} disabled={typeof confirm === 'string'}>
      {confirm && typeof confirm !== 'string' && confirm.overwritten
        ? 'Confirm overwrite'
        : 'Confirm'}
    </Button>
  </Layout>
</Modal>
<Modal bind:open={preview} title="Image preview" description={file}>
  {#if preview && source?.files[file]}<MediaCover
      src={imageUrl(file, source.files[file]!)}
      heading={file}
      byline=""
      size="hero"
    />{/if}
</Modal>
