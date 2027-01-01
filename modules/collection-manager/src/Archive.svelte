<script lang="ts">
  import {
    Button,
    Dialog,
    Field,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    Pager,
    Panel,
    SearchPicker,
    StateView,
    collectionChoices,
  } from '@osu-toolbox/ui';
  import { stamp } from './draft.svelte';
  import type { Session } from './session.svelte';
  import Exchange from './Exchange.svelte';
  import Track from './Track.svelte';
  import GroupToggle from './GroupToggle.svelte';
  let { s, preview }: { s: Session; preview?: (revision: string) => void } = $props();
  let page = $state(0);
  const history = $derived(s.screen === 'history');
  const chosen = $derived(s.snapshot?.version);
  const hashes = $derived(s.snapshot?.hashes);
  const options = $derived(
    collectionChoices(s.lists).map((c) => ({ label: c.label, value: c.id })),
  );
  const current = $derived(s.draft?.version);

  const valid = $derived(!!s.name.trim() && new TextEncoder().encode(s.name.trim()).length <= 256);
</script>

<PageHeader
  title={history ? 'Backups & restore' : 'Game collections'}
  description={history
    ? 'Import a backup, export a saved version or restore a copy. Game files are never changed.'
    : 'Read-only stable and lazer sources. Refresh indexes approved installations without importing scores.'}
>
  {#snippet actions()}
    <Layout kind="row">
      {#if s.draft}<Button variant="outline" disabled={!!s.busy} onclick={() => s.go('editor')}>
          <Icon name="ArrowLeft" />Back to copy
        </Button>{/if}
      {#if !history}<Button
          variant="outline"
          disabled={!!s.busy || !s.sources.some((x) => x.available)}
          onclick={() => s.refresh()}
        >
          <Icon name="RefreshCw" />Refresh all sources
        </Button>{/if}
    </Layout>
  {/snippet}
</PageHeader>
{#if s.stale && !history}<Button
    variant="outline"
    disabled={!!s.busy}
    onclick={() => s.run('Checking sources', () => s.library())}
  >
    Retry sources
  </Button>{/if}
{#if history}
  <Exchange {s} />
  {#if !s.backup && !s.ids}
    {#if current}
      <SearchPicker
        label="Local copy"
        searchLabel="Find a copy"
        options={s.heads.map((h) => ({
          value: h.id,
          label: h.name + ' · ' + h.origin,
          detail: stamp(h.savedAt),
        }))}
        disabled={!!s.busy}
        bind:value={
          () => current.id,
          (id) => {
            page = 0;
            const head = s.heads.find((h) => h.id === id);
            if (head) void s.history(head);
          }
        }
      />
      <Layout kind="scroll">
        {#each s.past as v (v.version)}
          <Layout kind="review">
            <LabelValue>Version {v.version} · {stamp(v.savedAt)} · {v.count} entries</LabelValue>
            <Layout kind="row">
              <Dialog
                trigger="Export .osdb"
                triggerLabel={'Export .osdb · Version ' + v.version}
                variant="outline"
                title={'Export ' + v.name + ' · Version ' + v.version + '?'}
                description={'This v8 minimal backup keeps the saved name and all ' +
                  v.count +
                  ' MD5 hashes in order, including repeats and missing maps. Other apps may remove repeats or reorder entries.'}
                disabled={!!s.busy}
                confirm="Choose folder"
                onconfirm={() =>
                  s.run('Exporting version ' + v.version, async () => {
                    s.progress = 'Preparing .osdb';
                    s.exchanging = true;
                    const file = await s.api.exportOsdb(v.id, v.version);
                    if (file) s.note = 'Backup saved as ' + file + '.';
                  })}
              >
                <Note>
                  Unsaved changes, version history, map files, metadata and source links are
                  excluded. Choose a folder outside osu! to create a new file.
                </Note>
              </Dialog>
              {#if v.version === s.past[0]?.version}<Note>Current save</Note>{:else}
                <Button
                  variant="outline"
                  disabled={!!s.busy}
                  onclick={() => {
                    page = 0;
                    void s.inspect(v);
                  }}
                >
                  Preview version {v.version}
                </Button>{/if}
            </Layout>
          </Layout>
        {/each}
      </Layout>
      {#if s.past.length <= 1}<Note>
          Save a change to make the previous version available for restore.
        </Note>{/if}
      {#if chosen && s.draft}
        {@const d = s.draft}
        <Panel compact title={'Restore ' + chosen.name + ' · Version ' + chosen.version}>
          <Note>
            {stamp(chosen.savedAt)} · {current.count} → {chosen.count} entries. Toolbox backs up the current
            local copy before restoring. {d.dirty ? 'Save or discard the open draft first.' : ''}
          </Note>
          <Layout kind="row">
            <Button disabled={!!s.busy || d.dirty} onclick={() => s.save(d, chosen)}>
              Restore local copy
            </Button>
            <Button variant="outline" disabled={!!s.busy} onclick={() => (s.snapshot = undefined)}>
              Cancel
            </Button>
          </Layout>
        </Panel>
      {/if}
    {:else}<StateView
        title="No backups yet"
        description="Import a backup or create a local copy in Game collections."
      />{/if}
  {/if}
{:else if !s.sources.length}
  <StateView
    title="Choose your game folders"
    description="Add a stable or lazer installation in Global Settings. You can use both offline."
  >
    {#snippet action()}<Button onclick={() => s.go('settings')}>
        Manage game folders
      </Button>{/snippet}
  </StateView>
{:else if !s.lists.length}
  <StateView
    title={s.indexed ? 'No game collections found' : 'Index your game collections'}
    description={s.indexed
      ? 'The indexed installations have no collections. Add another installation or refresh after creating one in game.'
      : 'Refresh all sources to read game collections and installed beatmaps.'}
  />
{:else}
  <Layout kind="field-action">
    <SearchPicker
      label="Game collection"
      searchLabel="Find a game collection"
      disabled={!!s.busy}
      {options}
      bind:value={
        () => s.chosen,
        (v) => {
          s.chosen = v;
          s.source = undefined;
        }
      }
    />
    <Button
      variant="outline"
      disabled={!s.chosen || !!s.busy || s.stale}
      onclick={() => {
        page = 0;
        void s.previewSource();
      }}
    >
      Preview collection
    </Button>
  </Layout>
  {#if s.source}
    {@const entries = s.source.entries}
    {@const start = entries.page * entries.size}
    <Panel title={s.source.name + ' · ' + s.source.total + ' entries'} compact>
      <Note>
        {s.source.origin} · Numbers show entry positions. The copy keeps the original order, repeats and
        missing hashes.
      </Note>
      <Layout kind="field-action">
        <Field
          label="Local copy name"
          bind:value={s.name}
          error={valid ? undefined : 'Enter a name up to 256 UTF-8 bytes.'}
        />
        <Button disabled={!valid || !!s.busy} onclick={() => s.create()}>Create local copy</Button>
      </Layout>
    </Panel>
    {#each entries.view.visible.slice(start, start + entries.size) as { row, pos, map } (row.key)}
      <Track
        api={s.api}
        hash={row.hash}
        {pos}
        {map}
        {preview}
        media={{
          id: 'source-' + row.key,
          label: 'Entry ' + pos + ' · ' + map?.title + ' · ' + map?.difficulty,
        }}
      >
        {#snippet actions()}<GroupToggle {entries} {row} />{/snippet}
      </Track>
    {:else}<Note>This collection has no entries.</Note>{/each}
    {#if entries.view.visible.length > entries.size}
      <Pager
        page={entries.page}
        total={entries.view.visible.length}
        size={entries.size}
        change={async (n) => {
          entries.page = n;
        }}
      />
    {/if}
  {/if}
{/if}
{#if history && hashes && !s.backup && !s.ids}
  {@const offset = page * 20}
  {#each hashes.slice(offset, offset + 20) as hash, i (i)}
    {@const pos = page * 20 + i}
    <Track
      api={s.api}
      {hash}
      pos={pos + 1}
      map={s.inspecting[hash]}
      detail={history && s.draft?.saved.hashes[pos] !== hash ? 'Changed position' : ''}
    />
  {:else}<Note>This collection has no entries.</Note>{/each}
  {#if hashes.length > 20}<Pager
      {page}
      total={hashes.length}
      size={20}
      change={async (n) => {
        page = n;
      }}
    />{/if}
{/if}
