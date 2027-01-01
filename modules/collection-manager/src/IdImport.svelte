<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    Button,
    Field,
    FileButton,
    LabelValue,
    Layout,
    Note,
    Pager,
    Panel,
    Select,
    TextEditor,
  } from '@osu-toolbox/ui';
  import { Draft } from './draft.svelte';
  import { checkList, limit } from './ids';
  import type { Session, ImportList } from './session.svelte';

  let { s, list, cancel }: { s: Session; list: ImportList; cancel: () => void } = $props();
  let editor = $state<HTMLTextAreaElement>();
  let field = $state<HTMLInputElement | null>(null);
  const sources = $derived(
    s.sources.flatMap((x, i) =>
      x.available ? [{ value: x.id, label: x.kind + ' ' + (i + 1) }] : [],
    ),
  );
  const available = $derived(sources.some((x) => x.value === list.source));
  const rows = $derived(list.preview ?? []);
  const repeats = $derived(rows.length - new Set(rows.map((row) => row.id)).size);
  const unresolved = $derived(rows.filter((row) => !row.matched).length);
  const required = $derived(rows.filter((row) => !row.hash).length);
  const blocked = $derived(rows.find((row) => !row.hash));
  const valid = $derived(
    !!list.name.trim() &&
      !/\p{Cc}/u.test(list.name) &&
      new TextEncoder().encode(list.name).length <= 256,
  );
  let editButton = $state<HTMLButtonElement | null>(null);

  onMount(() => {
    editor?.focus();
  });

  async function edit() {
    const line = blocked?.line;
    list.preview = undefined;
    await tick();
    editor?.focus();
    if (line && editor) {
      const lines = list.text.split('\n');
      const start = lines.slice(0, line - 1).reduce((n, x) => n + x.length + 1, 0);
      editor.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0));
    }
  }

  async function read(file: File) {
    await s.run('Reading ID list', async () => {
      if (file.size > limit) throw Error('Choose a UTF-8 list up to 64 KiB.');
      const content = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
      if (!s.stopped) list.text = content.replace(/\r\n?/g, '\n');
    });
    if (!s.error) editor?.focus();
  }

  async function check(save = false) {
    const { source, text, preview, name } = list;
    if (!available || (save && (!preview || blocked || !valid))) return;
    await s.run('Checking installation', async () => {
      const checked = await checkList(s.api, source, text, (progress) => {
        s.progress = progress;
        return !s.stopped;
      });
      s.progress = '';
      if (list.source !== source || list.text !== text || s.ids !== list) return;
      if (!checked || s.stopped) {
        s.note = 'ID check cancelled. Your list is unchanged. No copy was created.';
        return;
      }
      list.page = 0;
      list.preview = checked;
      if (!save || !preview) return;
      if (
        checked.some((row, i) => row.hash !== preview[i]?.hash || row.detail !== preview[i]?.detail)
      ) {
        s.note = 'Matches changed. Review the updated list before creating a copy.';
        return;
      }
      s.busy = 'Creating a new Toolbox copy';
      const draft = new Draft(
        await s.api.createFromHashes(
          name,
          checked.map((row) => row.hash),
        ),
      );
      s.ids = undefined;
      s.install(draft);
      s.busy = 'Copy saved. Loading map details';
      await s.resolve(draft);
      s.note = s.stopped
        ? 'New Toolbox copy created. Map details stopped. Use Refresh & recheck to load them.'
        : 'New Toolbox copy created. Existing copies and game collections are unchanged.';
    });
    await tick();
    if (s.error) return;
    if (s.stopped && s.ids === list && !list.preview) {
      editor?.focus();
      return;
    }
    if (s.draft && s.screen === 'editor') document.getElementById('main')?.focus();
    else if (blocked) editButton?.focus();
    else field?.focus();
  }
</script>

<Panel compact title="Import ID list">
  {#if sources.length}
    <Select
      label="Check against"
      options={sources}
      disabled={!!s.busy}
      bind:value={
        () => (available ? list.source : ''),
        (value) => {
          list.source = value;
          list.preview = undefined;
        }
      }
    />
  {:else}
    <Note>Choose an available installation in Global Settings, then refresh Game collections.</Note>
  {/if}
  {#if !list.preview}
    <Note>
      Enter one difficulty ID per line. Add a space and an exact MD5 to keep that revision. Up to
      512 entries and 64 KiB.
    </Note>
    <FileButton label="Open text list" accept=".txt,.csv,.tsv" select={read} disabled={!!s.busy} />
    <TextEditor
      label="Difficulty IDs"
      bind:ref={editor}
      bind:value={list.text}
      disabled={!!s.busy}
    />
  {:else}
    <Note live>
      {rows.length} entries · {repeats} repeated {repeats === 1 ? 'ID' : 'IDs'} · {unresolved} unresolved
    </Note>
    <Note>
      The copy keeps ordered MD5 hashes, including supplied hashes that could not be verified here.
      IDs are omitted.
    </Note>
    {#if blocked}
      <Note live>
        {required}
        {required === 1 ? 'entry needs' : 'entries need'} an MD5, starting at line {blocked.line}.
        Edit the list or check a different installation.
      </Note>
    {:else}
      <Field
        label="New copy name"
        bind:ref={field}
        bind:value={list.name}
        disabled={!!s.busy}
        error={valid ? undefined : 'Use a name up to 256 UTF-8 bytes without control characters.'}
      />
    {/if}
  {/if}
  <Layout kind="row">
    {#if list.preview}
      <Button disabled={!valid || !!blocked || !available || !!s.busy} onclick={() => check(true)}>
        Create new Toolbox copy
      </Button>
      <Button variant="outline" disabled={!!s.busy} bind:ref={editButton} onclick={edit}>
        Edit list
      </Button>
    {/if}
    <Button
      variant={list.preview ? 'outline' : 'default'}
      disabled={!!s.busy || !available || !list.text.trim()}
      onclick={() => check()}
    >
      Check installation
    </Button>
    <Button variant="outline" disabled={!!s.busy} onclick={cancel}>Cancel import</Button>
  </Layout>
</Panel>
{#each rows.slice(list.page * 20, list.page * 20 + 20) as row (row.line)}
  <Layout kind="review">
    <LabelValue>Line {row.line} · ID {row.id} · {row.detail}</LabelValue>
    <Note>
      {row.hash ? (row.matched ? 'MD5 ' : 'Supplied MD5 kept · ') + row.hash : 'MD5 required'}
    </Note>
  </Layout>
{/each}
{#if rows.length > 20}
  <Pager
    page={list.page}
    total={rows.length}
    size={20}
    change={async (n) => {
      list.page = n;
    }}
  />
{/if}
