<script lang="ts">
  import { tick } from 'svelte';
  import { Button, Field, Layout, Note, Pager, Panel, SearchPicker } from '@osu-toolbox/ui';
  import { Draft } from './draft.svelte';
  import type { Session } from './session.svelte';
  import IdImport from './IdImport.svelte';
  import Track from './Track.svelte';

  let { s }: { s: Session } = $props();
  let field = $state<HTMLInputElement | null>(null);
  let trigger = $state<HTMLButtonElement | null>(null);
  let idTrigger = $state<HTMLButtonElement | null>(null);
  let page = $state(0);
  const selected = $derived(s.backup?.[Number(s.backupIndex)]);
  const hashes = $derived(selected?.hashes ?? []);
  const repeats = $derived(hashes.length - new Set(hashes).size);
  const unknown = $derived(hashes.filter((h) => !s.backupMaps?.[h]).length);
  const valid = $derived(
    !!s.backupName.trim() &&
      !/\p{Cc}/u.test(s.backupName) &&
      new TextEncoder().encode(s.backupName).length <= 256,
  );

  async function select(index: string) {
    const row = s.backup?.[Number(index)];
    if (!row) return;
    s.backupIndex = index;
    s.backupName = row.name;
    s.backupMaps = undefined;
    s.backupReady = false;
    page = 0;
    try {
      s.backupMaps = await s.metadata(row.hashes, '');
      s.backupReady = true;
    } catch {
      // The catalog is optional. Keep exact revisions even on a first launch.
      s.backupMaps = {};
    }
    if (s.stopped) clear();
  }
  function clear() {
    s.backup = undefined;
    s.backupMaps = undefined;
    s.backupName = '';
    s.backupReady = false;
  }
  async function choose(index?: string) {
    await s.run('Reading collection backup', async () => {
      if (index === undefined) {
        s.exchanging = true;
        s.progress = 'Checking file';
        const rows = await s.api.previewOsdb();
        s.exchanging = false;
        s.progress = '';
        if (!rows?.length || s.stopped) return;
        s.backup = rows;
        index = '0';
      }
      await select(index);
    });
    await tick();
    field?.focus();
  }
  async function cancel() {
    clear();
    s.error = '';
    await tick();
    trigger?.focus();
  }
  async function create() {
    if (!valid || !s.backupMaps || !selected) return;
    await s.run('Creating a new Toolbox copy', async () => {
      const copy = await s.api.createFromHashes(s.backupName, hashes);
      const draft = new Draft(copy);
      draft.maps = s.backupMaps ?? {};
      draft.ready = s.backupReady;
      clear();
      s.install(draft);
      s.note = 'New Toolbox copy created. Existing copies and game collections are unchanged.';
      await tick();
      document.getElementById('main')?.focus();
    });
  }
</script>

{#if s.ids}
  <IdImport
    {s}
    list={s.ids}
    cancel={async () => {
      s.ids = undefined;
      s.error = '';
      await tick();
      idTrigger?.focus();
    }}
  />
{:else if s.backup && selected}
  <Panel compact title="Preview collection backup">
    {#if s.backup.length > 1}
      <SearchPicker
        label="Collection in backup"
        searchLabel="Find a collection"
        disabled={!!s.busy}
        options={s.backup.map((row, i) => ({
          value: String(i),
          label: i + 1 + ' · ' + (row.name || 'Unnamed'),
          detail: row.hashes.length + ' entries',
        }))}
        bind:value={() => s.backupIndex, (v) => void choose(v)}
      />
    {/if}
    <Note live>
      {hashes.length}
      {hashes.length === 1 ? 'entry' : 'entries'} · {repeats}
      {repeats === 1 ? 'repeat' : 'repeats'} · {s.backupReady
        ? unknown + ' unresolved'
        : s.backupMaps
          ? 'Catalog unavailable'
          : 'Checking local maps…'}
    </Note>
    {#if s.backupReady}
      <Note>
        {hashes.length - unknown} installed · {unknown} missing. Matching uses the exact MD5.
      </Note>
    {/if}
    <Note>
      Only the name and ordered MD5 hashes are copied, including repeats and missing maps. Comments,
      map details and online IDs are omitted.
    </Note>
    <Field
      label="New copy name"
      bind:ref={field}
      bind:value={s.backupName}
      disabled={!!s.busy}
      error={valid ? undefined : 'Use a name up to 256 UTF-8 bytes without control characters.'}
    />
    <Layout kind="row">
      <Button disabled={!valid || !!s.busy || !s.backupMaps} onclick={create}>
        Create new Toolbox copy
      </Button>
      <Button variant="outline" disabled={!!s.busy} onclick={cancel}>Cancel import</Button>
    </Layout>
  </Panel>
  {#each hashes.slice(page * 20, page * 20 + 20) as hash, i (i)}
    <Track
      api={s.api}
      {hash}
      pos={page * 20 + i + 1}
      map={s.backupMaps?.[hash]}
      ready={s.backupReady}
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
{:else}
  <Layout kind="row">
    <Button bind:ref={trigger} variant="outline" disabled={!!s.busy} onclick={() => choose()}>
      Import backup
    </Button>
    <Button
      bind:ref={idTrigger}
      variant="outline"
      disabled={!!s.busy}
      onclick={() => {
        s.error = '';
        s.ids = {
          text: '',
          source: s.sources.find((item) => item.available)?.id ?? '',
          name: 'Imported difficulties',
          page: 0,
        };
      }}
    >
      Import ID list
    </Button>
    <Note>Preview a CollectionManager v8 .osdb or osu!stable collection.db file.</Note>
  </Layout>
{/if}
