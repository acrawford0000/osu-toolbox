<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    songTitle,
    Badge,
    Button,
    Dialog,
    Field,
    FileButton,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    Pager,
    Panel,
    RailGroup,
    RailItem,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import type { Copy, Mapping, Preview, Snapshot } from './desktop';
  import { stamp } from './time';
  import Timing from './Timing.svelte';

  function displayName({ song, copy }: Snapshot) {
    if (!song) return copy.title;
    const title = songTitle({ ...song, titleReading: song.titleReading ?? undefined });
    return song.difficulty ? title + ' [' + song.difficulty + ']' : title;
  }

  let {
    visible = true,
    backToToolbox,
    mapping,
  }: {
    visible?: boolean;
    backToToolbox?: string;
    mapping?: Mapping;
  } = $props();
  type View = 'transform' | 'history' | 'settings' | 'open';
  let view = $state<View>('open');
  let snapshot = $state.raw<Snapshot>();
  let inspection = $state.raw<Snapshot>();
  let retryVersion = $state<number>();
  let preview = $state.raw<Preview>();
  let copies = $state.raw<Copy[]>([]);
  let field = $state<HTMLInputElement | null>(null);
  let offset = $state('+12');
  let selected = $state(0);
  let busy = $state('');
  let failure = $state('');
  let notice = $state('');
  let cancelled = $state(false);
  const pageSize = 6;
  const start = $derived(Math.floor(selected / pageSize) * pageSize);
  const total = $derived(snapshot?.times.length ?? 0);
  const inspecting = $derived(!!inspection && view === 'history');
  const versionChanges = $derived.by(() => {
    if (!snapshot || !inspection || !inspecting) return;
    let starts = 0,
      ends = 0,
      objects = 0;
    for (let i = 0; i < inspection.times.length; i++) {
      const startChanged = inspection.times[i] !== snapshot.times[i];
      const endChanged =
        inspection.kinds[i] !== 'circle' && inspection.ends[i] !== snapshot.ends[i];
      if (startChanged) starts++;
      if (endChanged) ends++;
      if (startChanged || endChanged) objects++;
    }
    return { starts, ends, objects };
  });
  const rows = $derived(
    (inspecting ? inspection : snapshot)?.times.slice(start, start + pageSize) ?? [],
  );
  const shifted = $derived(preview?.times.slice(start, start + pageSize));
  const invalid = $derived(
    !/^[+-]?\d+$/.test(offset.trim()) ||
      !Number.isSafeInteger(Number(offset)) ||
      Math.abs(Number(offset)) > 21_600_000 ||
      Number(offset) === 0,
  );
  const cancellable = $derived(busy === 'Validating file' || busy === 'Previewing changes');
  const changed = $derived(preview && Number(offset) !== preview.offset);
  const previous = $derived(snapshot?.history[1]);
  const last = $derived(snapshot?.history[0]?.label ?? '');

  function objectName(source: Snapshot, index: number) {
    const kind = source.kinds[index] ?? 'object';
    return kind.charAt(0).toUpperCase() + kind.slice(1) + ' ' + (index + 1);
  }

  // Home remounts this screen. Restore the last field or hit object after the launcher focuses main.
  let returnTo = '';
  let caret: [number, number] | undefined;
  function remember(event: FocusEvent) {
    if (!visible || view !== 'transform') return;
    const control = event.target;
    if (control === field) returnTo = 'offset';
    else if (control instanceof HTMLElement) {
      if (control.dataset.hitObject) returnTo = 'object';
      else if (control.dataset.mappingAction) returnTo = control.dataset.mappingAction;
    }
  }
  function rememberCaret() {
    if (field && document.activeElement === field) {
      caret = [field.selectionStart ?? 0, field.selectionEnd ?? 0];
    }
  }
  $effect(() => {
    if (!visible) return;
    const frame = requestAnimationFrame(() => {
      if (view !== 'transform') return;
      if (returnTo === 'offset' && field) {
        field.focus({ preventScroll: true });
        if (caret) field.setSelectionRange(...caret);
      } else if (returnTo) {
        const action = document.querySelector<HTMLElement>(
          `[data-mapping-action="${returnTo}"]:enabled`,
        );
        const row = document.querySelector<HTMLElement>(`[data-hit-object="${selected + 1}"]`);
        const target = action ?? row;
        target?.focus({ preventScroll: true });
        target?.scrollIntoView({ block: 'nearest' });
      }
    });
    return () => cancelAnimationFrame(frame);
  });

  async function navigate(next: View) {
    view = next;
    await tick();
    if (!visible) return;
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }

  async function run(label: string, operation: (api: Mapping) => Promise<void>) {
    if (busy || !mapping) return;
    busy = label;
    cancelled = false;
    notice = failure = '';
    retryVersion = undefined;
    try {
      await operation(mapping);
    } catch (error) {
      if (!cancelled) failure = error instanceof Error ? error.message : String(error);
    } finally {
      if (cancelled) notice = label + ' cancelled.';
      busy = '';
      await tick();
      if (visible && view !== 'settings') {
        if (failure) document.getElementById('mapping-error')?.focus();
        else if (
          cancelled ||
          ['Restoring copy', 'Reading copy', 'Creating working copy', 'Validating file'].includes(
            label,
          )
        ) {
          if (view === 'transform') field?.focus();
          else if (view === 'history')
            document.querySelector<HTMLElement>(`[data-hit-object="${selected + 1}"]`)?.focus();
          else document.getElementById('main')?.focus();
        }
      }
    }
  }

  async function cancel() {
    if (!mapping || !cancellable) return;
    cancelled = true;
    try {
      await mapping.cancel();
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
    }
  }

  function list() {
    return run('Loading copies', async (api) => {
      copies = await api.list();
    });
  }

  function remove(copy: Copy) {
    if (preview) return;
    return run('Removing copy', async (api) => {
      await api.remove(copy);
      if (snapshot?.copy.id === copy.id) {
        snapshot = undefined;
        inspection = undefined;
        selected = 0;
        offset = '+12';
        returnTo = '';
        caret = undefined;
      }
      copies = copies.filter((entry) => entry.id !== copy.id);
      notice = `Removed copy #${copy.id} and all its saved versions.`;
      copies = await api.list();
    });
  }
  $effect(() => {
    if (visible && mapping && view === 'open') untrack(list);
  });

  async function show(next: Snapshot, message = '') {
    if (next.copy.id !== snapshot?.copy.id) {
      selected = Math.min(2, next.times.length - 1);
      offset = '+12';
    }
    snapshot = next;
    inspection = undefined;
    preview = undefined;
    notice = message;
    returnTo = 'offset';
    if (view !== 'transform') await navigate('transform');
  }

  function open(file?: File) {
    return run(file ? 'Validating file' : 'Opening example', async (api) => {
      if (file) {
        if (!file.name.toLowerCase().endsWith('.osu') || file.size > 8 * 1024 * 1024) {
          throw new Error('Choose a .osu file up to 8 MiB.');
        }
        await api.validate(file);
        if (cancelled) return;
        busy = 'Creating working copy';
      }
      const next = await api.open(file);
      await show(next);
      if (!file) {
        offset = '+12';
        await compare(api, next);
      }
    });
  }

  function read(id: number, version?: number) {
    return run('Reading copy', async (api) => {
      if (version === undefined) {
        await show(await api.read(id));
        return;
      }
      inspection = undefined;
      try {
        const next = await api.read(id, version);
        const current = snapshot;
        if (
          !current ||
          next.copy.id !== current.copy.id ||
          next.copy.version !== current.copy.version ||
          next.shown !== version
        )
          throw new Error('The copy changed. Reload it before restoring.');
        if (
          next.times.length !== current.times.length ||
          next.ends.length !== current.ends.length ||
          next.kinds.length !== current.kinds.length ||
          next.kinds.some((kind, i) => kind !== current.kinds[i])
        )
          throw new Error(
            'The object lists no longer match. Reload the copy before comparing versions.',
          );
        inspection = next;
      } catch (error) {
        retryVersion = version;
        throw new Error(
          `Could not inspect v${version}. ${error instanceof Error ? error.message : String(error)}`,
        );
      }
    });
  }

  async function compare(api: Mapping, source: Snapshot) {
    if (invalid)
      throw new Error('Enter a nonzero whole number of milliseconds, such as +12 or -8.');
    busy = 'Previewing changes';
    const result = await api.preview(source.copy, Number(offset));
    if (!cancelled) preview = result;
  }

  async function discard() {
    preview = undefined;
    failure = '';
    notice = 'Preview discarded. The copy is unchanged.';
    await tick();
    if (visible)
      (
        field ??
        document.querySelector<HTMLElement>('#main button:enabled') ??
        document.getElementById('main')
      )?.focus();
  }

  async function review(source: Snapshot) {
    await run('Previewing changes', (api) => compare(api, source));
    await tick();
    if (!visible || view !== 'transform' || cancelled || failure) return;
    document.querySelector<HTMLElement>(`[data-hit-object="${selected + 1}"]`)?.focus();
  }

  async function apply(source: Snapshot, draft: Preview) {
    await run('Saving copy', async (api) => {
      const next = await api.apply(source.copy, draft);
      await show(
        next,
        `Applied ${draft.offset > 0 ? '+' : ''}${draft.offset} ms to v${next.shown}. Backup v${source.shown} is available.`,
      );
    });
    await tick();
    if (!visible || view !== 'transform' || failure) return;
    document.querySelector<HTMLElement>('#main button[aria-label^="Undo last shift"]')?.focus();
  }

  function restore(source: Snapshot, version: number) {
    return run('Restoring copy', async (api) => {
      const next = await api.restore(source.copy, version);
      await show(
        next,
        `Restored v${version} as v${next.shown}. Backup v${source.copy.version} is available.`,
      );
    });
  }
</script>

<svelte:document onfocusin={remember} onselectionchange={rememberCaret} />

{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem
      icon="SlidersHorizontal"
      current={view === 'transform' || (view === 'open' && !snapshot)}
      onclick={() => navigate(snapshot ? 'transform' : 'open')}
    >
      Transform
    </RailItem>
    <RailItem icon="History" current={view === 'history'} onclick={() => navigate('history')}>
      Backups & restore
    </RailItem>
    {#if snapshot}
      <RailItem icon="FolderOpen" current={view === 'open'} onclick={() => navigate('open')}>
        Open copy
      </RailItem>
    {/if}
  </RailGroup>
{/snippet}

{#snippet picker()}
  <FileButton label="Open .osu" accept=".osu" select={open} disabled={!!busy || !!preview} />
{/snippet}

{#snippet restoreButton(source: Snapshot, version: number, undo = false)}
  {@const action = undo
    ? 'Undo last shift (' + last.replace(/^\S+ /, '') + ')'
    : 'Restore v' + version}
  <Dialog
    trigger={action}
    triggerLabel={action}
    icon={undo ? 'RotateCcw' : 'History'}
    variant={undo ? 'ghost' : 'default'}
    title={undo ? 'Undo the last shift?' : 'Restore v' + version + '?'}
    description={(preview && undo ? 'Undoing will discard this preview. ' : '') +
      `Save v${version} as v${source.copy.version + 1} of ${source.copy.title}. Toolbox keeps v${source.copy.version} in Backups & restore.`}
    confirm={undo ? 'Undo shift' : 'Restore copy'}
    onconfirm={() => restore(source, version)}
    disabled={!!busy || (!undo && !!preview)}
  />
{/snippet}

{#snippet history(source: Snapshot)}
  <PageHeader
    title="Backups & restore"
    description={displayName(source) + ' · Current copy v' + source.copy.version}
  >
    {#snippet actions()}
      <Button variant="outline" onclick={() => navigate('transform')}>Back to Transform</Button>
    {/snippet}
  </PageHeader>
  {#if preview}
    <Layout kind="review">
      <Note>Discard the preview before restoring a backup.</Note>
      <Button variant="outline" disabled={!!busy} onclick={discard}>Discard preview</Button>
    </Layout>
  {/if}
  <Layout kind="inspector">
    <Panel title="Saved versions" icon="History" compact>
      {#each source.history as item (item.version)}
        <Layout kind={source.shown === item.version ? 'selected' : 'item'}>
          <Layout kind="between">
            <Layout kind="tight">
              <strong>v{item.version} · {item.label}</strong>
              {#if item.created}<Note>{new Date(item.created).toLocaleString()}</Note>{/if}
            </Layout>
            {#if !item.created}
              <Badge>Unavailable</Badge>
            {:else if item.version === source.copy.version}
              <Badge>Current</Badge>
            {:else}
              <Button
                size="sm"
                variant="outline"
                disabled={!!busy}
                aria-pressed={source.shown === item.version}
                onclick={() => read(source.copy.id, item.version)}
              >
                Inspect v{item.version}
              </Button>
            {/if}
          </Layout>
        </Layout>
      {/each}
    </Panel>
    <Panel title={'Inspecting v' + source.shown} icon="Eye" compact>
      {#if inspecting}
        {#if versionChanges}
          <Note live>
            {versionChanges.objects} of {source.times.length} objects differ · {versionChanges.starts}
            start times · {versionChanges.ends} end times
          </Note>
          <Note>Compare saved timings in file order. Restore applies the entire backup.</Note>
        {/if}
        {@render objects(source)}
        {@render restoreButton(source, source.shown)}
      {:else}
        <Note>Inspect an earlier version to check its timing before restoring it.</Note>
      {/if}
    </Panel>
  </Layout>
{/snippet}

{#snippet objects(source: Snapshot)}
  <Table.Root aria-label="Hit objects" density="compact">
    <Table.Header>
      <Table.Row>
        <Table.Head>Object</Table.Head>
        {#if inspecting && snapshot}<Table.Head>Current (v{snapshot.shown})</Table.Head>{/if}
        <Table.Head>{inspecting ? 'Backup' : 'Current'} (v{source.shown})</Table.Head>
        {#if preview && !inspecting}<Table.Head>Preview</Table.Head>{/if}
      </Table.Row>
    </Table.Header>
    <Table.Body>
      {#each rows as time, i (start + i)}
        {@const id = start + i}
        {@const active = selected === id}
        <Table.Row data-state={active ? 'selected' : undefined}>
          <Table.Cell>
            <Button
              size="auto"
              variant="ghost"
              data-hit-object={id + 1}
              aria-pressed={active}
              onclick={() => (selected = id)}
            >
              <Icon name={active ? 'CircleDot' : 'CircleDashed'} />{objectName(source, id)}
            </Button>
          </Table.Cell>
          {#if inspecting && snapshot}
            <Table.Cell numeric>
              {stamp(snapshot.times[id])}
              {#if snapshot.kinds[id] !== 'circle'}<Note>End {stamp(snapshot.ends[id])}</Note>{/if}
            </Table.Cell>
          {/if}
          <Table.Cell numeric>
            {#if inspecting && time !== snapshot?.times[id]}
              <LabelValue tone="accent">{stamp(time)}</LabelValue>
            {:else}{stamp(time)}{/if}
            {#if inspecting && source.kinds[id] !== 'circle'}
              <Note>End {stamp(source.ends[id])}</Note>
            {/if}
          </Table.Cell>
          {#if preview && !inspecting}
            <Table.Cell numeric>
              <LabelValue tone="accent">{stamp(preview.times[id])}</LabelValue>
            </Table.Cell>
          {/if}
        </Table.Row>
      {/each}
    </Table.Body>
  </Table.Root>
  {#if source.times.length > pageSize}
    <Pager
      page={start / pageSize}
      size={pageSize}
      total={source.times.length}
      noun="objects"
      change={async (page) => {
        selected = page * pageSize;
      }}
    />
  {/if}
{/snippet}

{#if visible}
  <AppShell
    name="Mapping tools"
    {rail}
    {backToToolbox}
    settings={{ current: view === 'settings', onclick: () => navigate('settings') }}
  >
    {#if view === 'settings'}
      <PageHeader title="Settings" />
      <GlobalSettings />
    {:else if !mapping}
      <StateView
        title="Open Mapping tools in Toolbox"
        description="Desktop access is required for working copies."
      />
    {:else}
      {#if busy}
        <Layout kind="review">
          <Note live>{busy}…</Note>
          {#if cancellable}<Button variant="outline" disabled={cancelled} onclick={cancel}>
              Cancel
            </Button>{/if}
        </Layout>
      {/if}
      {#if failure}
        <Layout kind="review">
          <LabelValue tone="negative">
            <span role="alert" id="mapping-error" tabindex="-1">{failure}</span>
          </LabelValue>
          {#if snapshot && view === 'history' && retryVersion}
            <Button
              variant="outline"
              disabled={!!busy}
              onclick={() => read(snapshot!.copy.id, retryVersion)}
            >
              Retry v{retryVersion}
            </Button>
          {/if}
          {#if snapshot && view !== 'open'}
            <Button variant="outline" disabled={!!busy} onclick={() => read(snapshot!.copy.id)}>
              Reload copy
            </Button>
          {:else}
            <Button variant="outline" disabled={!!busy} onclick={list}>Refresh copies</Button>
          {/if}
        </Layout>
      {/if}
      {#if notice}<Note live>{notice}</Note>{/if}

      {#if view === 'open' || !snapshot}
        <PageHeader
          title={view === 'history' ? 'Backups & restore' : 'Mapping tools'}
          description="Shift hit object times on a Toolbox copy. The source stays read-only."
        />
        <Panel title="Property Transformer" icon="SlidersHorizontal">
          <Note>
            Try a +12 ms preview or open a saved difficulty from any mode. Choose a stable v1–14 or
            lazer v128 file up to 8 MiB.
          </Note>
          <Layout kind="row">
            <Button disabled={!!busy || !!preview} onclick={() => open()}>Try example</Button>
            {@render picker()}
            {#if snapshot}
              <Button variant="ghost" onclick={() => navigate('transform')}>
                Back to Transform
              </Button>
            {/if}
          </Layout>
          {#if preview}
            <Layout kind="between">
              <Note>Discard the preview to open a different copy.</Note>
              <Button variant="outline" disabled={!!busy} onclick={discard}>Discard preview</Button>
            </Layout>
          {/if}
        </Panel>
        {#if copies.length}
          <Panel title="Toolbox copies" icon="History" compact>
            {#each copies as copy (copy.id)}
              <Layout kind="list-row">
                <Layout kind="tight">
                  <strong>{copy.title}</strong>
                  <Note>Copy #{copy.id} · {copy.name} · v{copy.version}</Note>
                </Layout>
                <Layout kind="row">
                  <Button
                    variant="outline"
                    disabled={!!busy || !!preview}
                    aria-label={`Open copy ${copy.id} of ${copy.title}`}
                    onclick={() => read(copy.id)}
                  >
                    Open copy
                  </Button>
                  <Dialog
                    trigger="Remove copy"
                    triggerLabel={`Remove copy #${copy.id} of ${copy.title}`}
                    icon="Trash2"
                    variant="ghost"
                    title={`Remove copy #${copy.id}?`}
                    description={`Permanently delete ${copy.title} and all ${copy.version} saved ${copy.version === 1 ? 'version' : 'versions'} from Toolbox. This cannot be undone. The source file stays unchanged.`}
                    destructive
                    confirm="Remove copy"
                    disabled={!!busy || !!preview}
                    onconfirm={() => remove(copy)}
                  />
                </Layout>
              </Layout>
            {/each}
          </Panel>
        {/if}
      {:else if view === 'history'}
        {@render history(inspection ?? snapshot)}
      {:else}
        {@const source = snapshot}
        {@const current = 'Current (v' + source.shown + ')'}
        {#snippet timing(label: string, data: Snapshot | Preview, accent = false)}
          {@const hasEnd = source.kinds[selected] !== 'circle'}
          {@const tone = accent ? 'accent' : 'normal'}
          <Layout kind="tight">
            <Note>{label}{hasEnd ? ' · Start' : ''}</Note>
            <LabelValue size={hasEnd ? 'large' : 'headline'} {tone}>
              {stamp(data.times[selected])}
            </LabelValue>
            {#if hasEnd}
              <Note>End</Note>
              <LabelValue size="large" {tone}>{stamp(data.ends[selected])}</LabelValue>
            {/if}
          </Layout>
        {/snippet}
        <PageHeader
          title={displayName(source)}
          description={`Source · ${source.copy.name} · Read-only${preview ? ' · Discard preview to open another file.' : ''}`}
        >
          {#snippet actions()}
            <Layout kind="row">
              <Badge>Toolbox copy v{source.shown}</Badge>
              {#if previous?.created && /^(Shift|Offset) /.test(last)}
                {@render restoreButton(source, previous.version, true)}
              {/if}
              {@render picker()}
            </Layout>
          {/snippet}
        </PageHeader>
        <Layout kind="compact">
          <Layout kind="duo">
            <Layout kind="duo">
              <Select
                label="Tool"
                value="shift"
                options={[{ value: 'shift', label: 'Property Transformer' }]}
                disabled
              />
              <Select
                label="Scope"
                value="all"
                options={[{ value: 'all', label: `All ${total} hit objects` }]}
                disabled
              />
            </Layout>
            <Layout kind="stackable-field-action">
              <Field
                label="Time offset (ms)"
                bind:ref={field}
                bind:value={offset}
                disabled={!!busy}
                error={invalid
                  ? 'Use a nonzero whole number between −21600000 and +21600000.'
                  : undefined}
              />
              <Button
                variant="secondary"
                disabled={!!busy || invalid}
                data-mapping-action="preview"
                onclick={() => review(source)}
              >
                <Icon name="Eye" />Preview changes
              </Button>
            </Layout>
          </Layout>
        </Layout>
        <Panel
          compact
          title={(preview ? 'Timing comparison' : 'Current timing') +
            (total > pageSize ? ` · Objects ${start + 1}–${start + rows.length}` : '')}
          icon="ChartLine"
        >
          {#snippet action()}
            <Layout kind="row">
              {#if preview}
                <Badge>{total} changes</Badge><Badge variant="secondary">0 skipped</Badge>
              {:else}
                <Badge variant="secondary">{total} hit objects</Badge>
              {/if}
            </Layout>
          {/snippet}
          <Timing
            current={rows}
            preview={shifted}
            version={source.shown}
            {start}
            {selected}
            select={(index) => (selected = index)}
          />
        </Panel>
        <Layout kind="inspector">
          <Panel compact title="Hit objects" icon="List">
            {#snippet action()}<Note>{start + 1}–{start + rows.length} of {total}</Note>{/snippet}
            {@render objects(source)}
          </Panel>
          <Panel compact title={objectName(source, selected)} icon="CircleDot">
            {#snippet action()}
              <Layout kind="row">
                <Button
                  variant="outline"
                  size="icon-sm"
                  aria-label="Previous hit object"
                  disabled={selected <= 0}
                  onclick={() => selected--}
                >
                  <Icon name="ChevronLeft" />
                </Button>
                <Button
                  variant="outline"
                  size="icon-sm"
                  aria-label="Next hit object"
                  disabled={selected + 1 >= total}
                  onclick={() => selected++}
                >
                  <Icon name="ChevronRight" />
                </Button>
              </Layout>
            {/snippet}
            <Layout kind="between">
              {@render timing(current, source)}
              {#if preview}
                <Icon name="ArrowRight" />
                {@render timing('Preview', preview, true)}
              {/if}
            </Layout>
            {#if preview}
              {@const draft = preview}
              <Layout kind="tight">
                <strong>
                  All {total} hit objects move {Math.abs(draft.offset)} ms {draft.offset > 0
                    ? 'later'
                    : 'earlier'}.
                </strong>
                <Note>Timing points and bookmarks stay unchanged.</Note>
              </Layout>
              {#if changed}
                <Note live>The offset has changed. Preview again before applying.</Note>
              {:else}
                <Note>Toolbox will back up v{source.shown} before saving v{source.shown + 1}.</Note>
              {/if}
              <Layout kind="actions">
                <Button
                  variant="ghost"
                  data-mapping-action="discard"
                  disabled={!!busy}
                  onclick={discard}
                >
                  Discard preview
                </Button>
                <Button
                  disabled={!!busy || changed || invalid}
                  data-mapping-action="apply"
                  onclick={() => apply(source, draft)}
                >
                  <Icon name="Check" />Apply all {total} to copy
                </Button>
              </Layout>
            {:else}
              <Note>
                Preview changes to compare all {total} hit objects before applying a shift.
              </Note>
            {/if}
          </Panel>
        </Layout>
      {/if}
    {/if}
  </AppShell>
{/if}
