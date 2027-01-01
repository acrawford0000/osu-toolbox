<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Badge,
    Button,
    ComparisonPanel,
    PlayedFilters,
    FilterPanel,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    Pager,
    RailGroup,
    RailItem,
    screenHistory,
    SearchField,
    ClientSelect,
    Select,
    Collection,
    Modal,
    StateView,
  } from '@osu-toolbox/ui';
  import {
    numericInput,
    recordingFields,
    modSelection,
    modOptions,
    modPatch,
  } from '@osu-toolbox/score-queries';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import type { Manager, Recording, Inventory, RecordingLists, ListEdit } from './desktop';
  import {
    allModes,
    appendBatch,
    matchingCopy,
    listSection,
    defaults,
    orders,
    results,
    sections,
    sources,
    title,
    type Filters,
    type Section,
  } from './library';
  import ReplayCard from './ReplayCard.svelte';
  import ReplayTable from './ReplayTable.svelte';
  import Lists from './Lists.svelte';
  import Details from './Details.svelte';

  let {
    manager,
    visible = true,
    backToToolbox,
    preview,
  }: {
    manager: Manager;
    visible?: boolean;
    backToToolbox?: string;
    preview: (key: string, copy: string) => Promise<void>;
  } = $props();

  const viewKey = 'replay-manager.view.v1';
  let settings = $state(false);
  let cards = $state(false);
  let preferenceError = $state(false);
  let inspecting = $state(false);

  async function view(next: boolean) {
    if (next === cards) return;
    const top = Math.max(0, region()?.getBoundingClientRect().top ?? 0);
    const first = rows.findIndex((_, i) => {
      const bounds = document.getElementById('replay-row-' + i)?.getBoundingClientRect();
      return bounds && bounds.bottom > top;
    });
    const anchor = active ? rows.indexOf(active) : Math.max(0, first);
    inspecting = false;
    cards = next;
    try {
      localStorage.setItem(viewKey, next ? 'cards' : 'table');
      preferenceError = false;
    } catch {
      preferenceError = true;
    }
    await tick();
    const target = document.getElementById('replay-row-' + anchor);
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: active ? 'nearest' : 'start' });
  }
  let section = $state.raw<Section>(sections[0]);
  let filters = $state.raw<Filters>(defaults);
  let more = $state(false);
  let search = $state<HTMLInputElement | null>(null);
  let inventory = $state.raw<Inventory>();
  let error = $state('');
  let canceled = $state(false);
  let busy = $state(false);
  let canceling = $state(false);
  let page = $state(0);
  let size = $state(12);
  let selected = $state('');
  let copy = $state('');
  let opening = $state(false);
  let openError = $state('');
  let saving = $state(false);
  let undo = $state.raw<Recording>();
  let notice = $state('');
  let conflict = $state(false);
  let generation = 0;
  let foundCount = $state(0);
  let restore: { panel: number; window: number; id: string } | undefined;
  const library = $derived(inventory?.rows ?? []);
  const installations = $derived.by(() => {
    const names = new Set([
      ...(inventory?.unavailableInstallations ?? []),
      ...library.flatMap((row) => row.copies.map((item) => item.installation)),
    ]);
    if (filters.installation) names.add(filters.installation);
    return [
      { value: '', label: 'All installations' },
      ...Array.from(names)
        .sort()
        .map((value) => ({ label: value, value })),
    ];
  });
  let snapshot = $state.raw<RecordingLists>();
  let listError = $state('');
  let listNotice = $state('');
  let listBusy = $state(false);
  let lists = $state<Lists>();
  let marks = $state.raw<ReadonlySet<string>>(new Set());
  const listId = $derived('id' in section ? section.id : '');
  const current = $derived(snapshot?.lists.find((list) => list.id === listId));
  const members = $derived(listId ? new Set(current?.keys) : undefined);
  const matches = $derived(results(library, filters, section, members));
  const unavailable = $derived.by(() => {
    if (!current || !inventory || busy || error || canceled) return [];
    const found = new Set(library.map((row) => row.key));
    return current.keys.filter((key) => !found.has(key));
  });

  function resolveSection(target: Section): Section {
    if (!('id' in target)) return target;
    const list = snapshot?.lists.find((item) => item.id === target.id);
    return list ? listSection(list) : sections[0];
  }

  function clearMarks() {
    listNotice = marks.size ? 'Selection cleared.' : '';
    marks = new Set();
  }

  function reconcileMarks() {
    if (!marks.size) return;
    const remaining = new Set(matches.filter((row) => marks.has(row.key)).map((row) => row.key));
    if (remaining.size !== marks.size) {
      listNotice = 'Recordings outside the results were deselected.';
      marks = remaining;
    }
  }

  function setLists(next: RecordingLists) {
    snapshot = next;
    if (listId && !current) {
      void navigate(sections[0]);
      listNotice = 'This list no longer exists. Showing all recordings.';
    } else if (current) {
      section = listSection(current);
      if (selected && !members?.has(selected)) clearSelection();
      reconcileMarks();
    }
  }

  async function reloadLists() {
    if (listBusy) return;
    listBusy = true;
    try {
      setLists(await manager.lists());
      listError = '';
    } catch {
      listError = 'Could not load lists. Check Toolbox storage and reload lists.';
    } finally {
      listBusy = false;
    }
  }

  async function saveList(edit: ListEdit) {
    if (!snapshot || listBusy) return false;
    listBusy = true;
    listError = '';
    try {
      const next = await manager.lists({ edit, revision: snapshot.revision });
      const id = edit.kind === 'create' ? next.lists.at(-1)?.id : edit.id;
      const before = snapshot.lists.find((item) => item.id === id);
      const after = next.lists.find((item) => item.id === id);
      if ('keys' in edit) marks = new Set();
      setLists(next);
      if (edit.kind === 'delete')
        listNotice = 'Deleted list “' + before?.name + '”. Recordings are unchanged.';
      else if (edit.kind === 'rename') listNotice = 'Renamed list to “' + after?.name + '”.';
      else if (edit.kind === 'remove')
        listNotice = 'Removed ' + edit.keys.length + ' from “' + before?.name + '”.';
      else if (after) {
        if (!edit.keys.length) void navigate(listSection(after));
        const added = after.keys.length - (before?.keys.length ?? 0);
        const skipped = edit.keys.length - added;
        listNotice =
          (edit.keys.length ? 'Added ' + added + ' to “' : 'Created “') +
          after.name +
          '”.' +
          (skipped ? ' Already in list: ' + skipped + '.' : '');
      }
      return true;
    } catch (reason) {
      listError =
        reason === 'Lists changed. Reload lists.'
          ? 'Lists changed in another window. Reload lists and review the change.'
          : 'Could not save the list. Check Toolbox storage, refresh recordings or reload lists and try again.';
      return false;
    } finally {
      listBusy = false;
    }
  }
  const currentPage = $derived(Math.max(0, Math.min(page, Math.ceil(matches.length / size) - 1)));
  const rows = $derived(matches.slice(currentPage * size, (currentPage + 1) * size));
  const active = $derived(rows.find((row) => row.key === selected));
  const pageKey = $derived(JSON.stringify([filters, section.value, currentPage, size]));
  const filtered = $derived(
    Object.entries(filters).some(
      ([field, value]) => field !== 'order' && field !== 'modMatch' && !!value,
    ),
  );
  const unavailableFavorites = $derived(
    Math.max(0, (inventory?.favoriteCount ?? 0) - library.filter((row) => row.favorite).length),
  );

  const pop = screenHistory({
    active: () => visible,
    read: () => ({
      page: settings
        ? 'settings'
        : section.value + (inspecting ? '/detail' : selected ? '/inspect' : ''),
      inspecting,
      section,
      settings,
      filters,
      index: page,
      size,
      selected,
      copy,
      offset: region()?.scrollTop ?? 0,
    }),
    restore: (screen) => {
      lists?.dismiss();
      // Back from a card dismisses the dialog just like Escape. The earlier
      // grid entry may still name a different recording and scroll position.
      if (
        visible &&
        cards &&
        inspecting &&
        !screen.inspecting &&
        !screen.settings &&
        screen.section.value === section.value &&
        screen.index === page
      ) {
        inspecting = false;
        return;
      }
      settings = screen.settings;
      const target = resolveSection(screen.section);
      if (target.value !== section.value || screen.filters !== filters) clearMarks();
      section = target;
      filters = screen.filters;
      page = screen.index;
      size = screen.size;
      inspecting = cards && screen.inspecting;
      selected = screen.selected;
      copy = screen.copy;
      if (
        target.value !== screen.section.value ||
        (selected && current && !members?.has(selected))
      ) {
        page = 0;
        clearSelection();
      }
      openError = '';
      void tick().then(() => region()?.scrollTo(0, screen.offset));
    },
    focus: () =>
      document.getElementById('replay-row-' + rows.findIndex((row) => row.key === selected)) ??
      search,
    replace: (from, to) =>
      from.page === to.page + '/inspect' ||
      (from.inspecting && !to.inspecting && from.selected === to.selected),
  });
  function region() {
    const results = document.querySelector<HTMLElement>('section[aria-label="Replay results"]');
    return results;
  }
  function remember() {
    const focused = document.activeElement?.id;
    restore = { panel: region()?.scrollTop ?? 0, window: window.scrollY, id: focused || '' };
  }
  function restorePosition() {
    if (!restore || !visible || settings) return;
    region()?.scrollTo(0, restore.panel);
    window.scrollTo(0, restore.window);
    const previous = document.getElementById(restore.id);
    const inspectButton = document.getElementById(
      'replay-row-' + rows.findIndex((row) => row.key === selected),
    );
    const target =
      previous && !previous.matches(':disabled')
        ? previous
        : ((inspecting
            ? document.querySelector<HTMLElement>('#replay-details button:enabled')
            : inspectButton) ?? search);
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: 'nearest' });
    restore = undefined;
  }
  function clearSelection() {
    inspecting = false;
    selected = copy = openError = '';
  }
  function change(patch: Partial<Filters>) {
    inspecting = false;
    if (Object.keys(patch).some((key) => key !== 'order')) clearMarks();
    filters = { ...filters, ...patch };
    page = 0;
    clearSelection();
  }
  function reset() {
    change(defaults);
    search?.focus();
  }
  async function navigate(target?: Section) {
    if (!target) remember();
    else if (section.value !== target.value) {
      clearMarks();
      section = target;
      page = 0;
      clearSelection();
      restore = undefined;
    }
    settings = !target;
    await tick();
    if (!visible) return;
    if (settings || !restore) (settings ? document.getElementById('main') : search)?.focus();
  }
  async function inspect(row: Recording) {
    const index = rows.indexOf(row);
    if (cards && selected === row.key) {
      inspecting = true;
      return;
    }
    const close = selected === row.key;
    clearSelection();
    if (!close) {
      selected = row.key;
      copy = matchingCopy(filters)(row)?.id ?? '';
    }
    if (cards) {
      inspecting = true;
      return;
    }
    await tick();
    const button = document.getElementById('replay-row-' + index);
    button?.focus({ preventScroll: !close });
    if (!close) {
      const details = document.getElementById('replay-details');
      const previewAction = document.getElementById('replay-preview');
      const action = previewAction?.matches(':enabled')
        ? previewAction
        : (details?.querySelector<HTMLElement>('button:enabled') ?? button);

      details?.scrollIntoView({ block: 'nearest' });
      action?.scrollIntoView({ block: 'nearest' });
      if (window.innerWidth < 1000) action?.focus({ preventScroll: true });
    }
  }

  function escape(event: KeyboardEvent) {
    if (
      cards ||
      event.defaultPrevented ||
      event.key !== 'Escape' ||
      !active ||
      !visible ||
      settings
    )
      return;
    if (
      event.target instanceof Element &&
      (region()?.contains(event.target) ||
        document.getElementById('replay-details')?.contains(event.target))
    )
      void inspect(active);
  }

  async function open(row: Recording) {
    if (opening || busy || saving || error || canceled || !copy) return;
    remember();
    opening = true;
    openError = '';
    const id = copy;
    try {
      await preview(row.key, id);
    } catch {
      if (selected === row.key && copy === id)
        openError =
          'Could not open this copy. Check the installation, try another copy or refresh exports.';
      restore = undefined;
    } finally {
      opening = false;
    }
  }

  async function scan(refresh = false) {
    if (saving || canceling || lists?.editing()) return;
    void reloadLists();
    const request = ++generation;
    busy = true;
    canceled = false;
    error = '';
    try {
      foundCount = 0;
      const found = new Map<string, Recording>();
      let batch: Inventory;
      let cursor: string | undefined;
      do {
        batch = await manager.scan(refresh && !cursor, cursor);
        if (request !== generation) return;
        appendBatch(found, batch.rows);
        foundCount = found.size;
        cursor = batch.next ?? undefined;
        if (batch.indexing !== !!cursor) throw Error('Missing scan continuation');
      } while (cursor);
      const next = { ...batch, rows: Array.from(found.values()) };
      inventory = next;
      reconcileMarks();
      if (conflict) {
        notice = 'Favorites reloaded.';
        conflict = false;
        undo = undefined;
      }
      if (
        undo &&
        !next.rows.some((row) => row.key === undo?.key && row.favorite === undo.favorite)
      ) {
        notice = 'Favorites changed. The previous change is no longer available to undo.';
        undo = undefined;
      }
      busy = false;
      if (selected) {
        const index = matches.findIndex((row) => row.key === selected);
        if (index < 0 || !matches[index]?.copies.length) {
          clearSelection();
          notice = 'The selected recording is no longer available.';
        } else {
          page = Math.floor(index / size);
          if (!matches[index]?.copies.some((item) => item.id === copy)) copy = '';
        }
      }
    } catch {
      if (request !== generation) return;
      busy = false;
      error =
        'Could not read recordings. Retry after library updates finish or check installations in Settings.';
    } finally {
      if (request === generation && !busy && restore) await tick().then(restorePosition);
    }
  }
  async function cancel() {
    if (canceling) return;
    ++generation;
    canceling = true;
    try {
      await manager.cancel();
      canceled = true;
    } catch {
      error = 'Could not confirm cancellation. Refresh to check the library.';
    } finally {
      busy = canceling = false;
    }
  }

  $effect(() => {
    if (!visible || settings) return;
    untrack(() => {
      try {
        cards = localStorage.getItem(viewKey) === 'cards';
      } catch {
        preferenceError = true;
      }
      void scan();
    });
    return () => {
      ++generation;
      if (busy) void manager.cancel().catch(() => {});
      busy = false;
    };
  });

  async function favorite(row: Recording, reverting = false) {
    if (!inventory || busy || saving || error || canceled) return;
    const snapshot = inventory;
    const value = !row.favorite;
    const index = rows.indexOf(row);
    saving = true;
    notice = '';
    conflict = false;
    try {
      const revision = await manager.favorite(row.key, value, snapshot.revision);
      inventory = {
        ...snapshot,
        revision,
        favoriteCount: snapshot.favoriteCount + (value ? 1 : -1),
        rows: snapshot.rows.map((item) =>
          item.key === row.key ? { ...item, favorite: value } : item,
        ),
      };
      reconcileMarks();
      undo = reverting ? undefined : { ...row, favorite: value };
      notice = (value ? 'Added to Favorites: ' : 'Removed from Favorites: ') + title(row);
      if (section.value === 'favorites' && !value && selected === row.key) {
        clearSelection();
        await tick();
        (
          document.getElementById('replay-row-' + Math.min(index, rows.length - 1)) ?? search
        )?.focus();
      } else if (reverting) {
        await tick();
        (document.getElementById('replay-favorite') ?? search)?.focus();
      }
    } catch {
      conflict = true;
      notice =
        'Could not save this change. Reload favorites to check for changes in another window.';
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window
  onpopstate={pop}
  onkeydown={escape}
  onfocus={() => {
    if (visible && !settings && !busy && !saving && !listBusy && !lists?.editing()) void scan();
  }}
/>

{#snippet rail()}
  <RailGroup label="Library">
    {#each sections as item (item.value)}
      <RailItem
        icon={item.icon}
        current={!settings && item.value === section.value}
        onclick={() => navigate(item)}
      >
        {item.label}
      </RailItem>
    {/each}
  </RailGroup>
  <RailGroup label="Lists">
    <RailItem
      icon="ListPlus"
      onclick={async () => {
        if (settings) await navigate(section);
        lists?.create();
      }}
    >
      New list
    </RailItem>
    {#each snapshot?.lists ?? [] as item (item.id)}
      <RailItem
        icon="List"
        current={!settings && item.id === listId}
        count={String(item.keys.length)}
        onclick={() => navigate(listSection(item))}
      >
        {item.name}
      </RailItem>
    {/each}
  </RailGroup>
  <RailGroup label="Installations">
    {#each installations.slice(1) as item (item.value)}
      <RailItem
        icon="Monitor"
        onclick={() => {
          change({ installation: filters.installation === item.value ? '' : item.value });
          void navigate(section);
        }}
      >
        {item.label}
        {#if filters.installation === item.value}<Icon name="Check" />{/if}
      </RailItem>
    {:else}
      <RailItem icon="FolderOpen" onclick={() => navigate()}>Game installations</RailItem>
    {/each}
  </RailGroup>
{/snippet}

{#snippet mark(row: Recording)}
  <Button
    size="icon-sm"
    variant={marks.has(row.key) ? 'default' : 'ghost'}
    aria-label={'Select ' + title(row) + ' by ' + row.attempt.player + ' ' + row.attempt.date}
    aria-pressed={marks.has(row.key)}
    disabled={!snapshot || busy || listBusy || !!error || canceled}
    onclick={() => {
      const next = new Set(marks);
      if (!next.delete(row.key)) next.add(row.key);
      marks = next;
      listNotice = '';
    }}
  >
    <Icon name={marks.has(row.key) ? 'Check' : 'Square'} />
  </Button>
{/snippet}

{#snippet details(row: Recording)}
  {#key row.key}
    <Details
      {row}
      {copy}
      {cards}
      {manager}
      {opening}
      error={openError}
      saving={saving || busy || !!error || canceled}
      choose={(id) => {
        copy = id;
        openError = '';
      }}
      favorite={() => favorite(row)}
      open={() => open(row)}
    />
  {/key}
{/snippet}

{#snippet controls()}
  <SearchField
    compact
    quick
    label="Search beatmap or player"
    placeholder="Search beatmap or player"
    bind:value={() => filters.query, (query) => change({ query })}
    bind:ref={search}
  />
  <Select
    compact
    label="Installation"
    options={installations}
    bind:value={() => filters.installation, (installation) => change({ installation })}
  />
  <Select
    compact
    label="Source"
    options={sources}
    bind:value={() => filters.origin, (origin) => change({ origin })}
  />
  <Select
    compact
    label="Order"
    options={orders}
    bind:value={() => filters.order, (order) => change({ order })}
  />
{/snippet}

{#snippet feedback()}
  {#if notice}
    <Layout kind="row">
      <Note live>{notice}</Note>
      {#if conflict}
        <Button size="sm" variant="outline" disabled={busy} onclick={() => scan()}>
          Reload favorites
        </Button>
      {:else if undo}
        <Button
          size="sm"
          variant="outline"
          disabled={saving || busy || !!error || canceled}
          onclick={() => undo && favorite(undo, true)}
        >
          Undo
        </Button>
      {/if}
    </Layout>
  {/if}
{/snippet}

{#snippet scanStatus()}
  {#if busy}
    <Note live>{canceling ? 'Stopping…' : 'Checking recordings…'}</Note>
    {#if foundCount && !canceling}<LabelValue size="small">
        {foundCount.toLocaleString()} found
      </LabelValue>{/if}
    <Button size="sm" variant="outline" disabled={canceling} onclick={cancel}>Cancel</Button>
  {:else if error || canceled || inventory?.partial || inventory?.unavailable}
    {#if error}<Note live>{error}</Note>
    {:else if canceled}<Badge variant="warning">Canceled</Badge>
    {:else}<Layout kind="line">
        <Icon name="TriangleAlert" />
        <LabelValue size="small">
          Partial results · {inventory?.unavailable
            ? 'Unavailable: ' + (inventory.unavailableInstallations?.join(', ') || 'some sources')
            : 'Some files could not be verified'}
        </LabelValue>
      </Layout>{/if}
    <Button size="sm" variant="secondary" onclick={() => scan(true)}>Retry</Button>
  {/if}
{/snippet}

{#snippet summary()}
  <FilterPanel
    bind:open={more}
    size="sm"
    variant="outline"
    active={!!(
      filters.client ||
      filters.mode ||
      filters.mod ||
      filters.anyFun ||
      recordingFields.some(([key]) => numericInput.read(filters.query, key))
    )}
  >
    {#snippet toolbar(toggle)}
      <Layout kind="between">
        <Layout kind="row">
          {@render toggle()}
          <Button size="sm" variant="ghost" onclick={reset}>Reset filters</Button>
        </Layout>
        <Layout kind="row">
          <LabelValue size="small" tone="muted">
            {matches.length.toLocaleString()}
            {matches.length === 1 ? 'recording' : 'recordings'}{inventory?.partial ? ' so far' : ''} ·
            UTC
          </LabelValue>
          {#if !inspecting}{@render scanStatus()}{/if}
        </Layout>
      </Layout>
    {/snippet}
    {#snippet children(close)}
      <Layout kind="filter-grid">
        <ClientSelect bind:value={() => filters.client, (client) => change({ client })} />
        <Select
          label="Mode"
          options={allModes}
          bind:value={() => filters.mode, (mode) => change({ mode })}
        />
      </Layout>

      <PlayedFilters
        mods={modOptions([], filters.anyFun ? () => change({ anyFun: false }) : undefined)}
        bind:selection={
          () => modSelection(filters.mod, filters.modMatch, filters.anyFun),
          (value) => change(modPatch(value))
        }
        fields={recordingFields}
        model={numericInput}
        bind:query={() => filters.query, (query) => change({ query })}
      /><Layout kind="actions"><Button variant="outline" onclick={close}>Done</Button></Layout>
    {/snippet}
  </FilterPanel>
  {#if inventory?.partial && inventory.unavailable}
    <Note>Some recording or beatmap files could not be verified.</Note>
  {/if}
  {#if !inspecting}{@render feedback()}{/if}
  <Lists
    bind:this={lists}
    {current}
    {snapshot}
    {unavailable}
    {rows}
    {marks}
    {search}
    disabled={busy || !!error || canceled || saving}
    loading={listBusy}
    failure={listError}
    notice={listNotice}
    save={saveList}
    reload={reloadLists}
    select={(keys) => {
      marks = keys;
      listNotice = '';
    }}
  />
  {#if section.value === 'favorites' && unavailableFavorites}
    <Note live>
      {unavailableFavorites} saved {unavailableFavorites === 1 ? 'favorite is' : 'favorites are'} currently
      unavailable. Reconnect the installation and refresh exports.
    </Note>
  {/if}
{/snippet}

{#snippet pagination()}
  <Pager
    page={currentPage}
    {size}
    total={matches.length}
    noun={matches.length === 1 ? 'recording' : 'recordings'}
    change={async (next) => {
      page = next;
      inspecting = false;
      clearSelection();
      await tick();
    }}
    pageSize={{
      choices: [12, 24, 48],
      change: (next) => {
        const anchor = active ? matches.indexOf(active) : currentPage * size;
        page = Math.floor(anchor / next);
        size = next;
      },
    }}
  />
{/snippet}

{#if visible}
  <AppShell
    name="Replay Manager"
    {rail}
    {backToToolbox}
    settings={{ current: settings, onclick: () => navigate() }}
  >
    {#if settings}
      <PageHeader title="Settings">
        {#snippet actions()}
          <Button variant="outline" onclick={() => navigate(section)}>
            <Icon name="ArrowLeft" />Back to recordings
          </Button>
        {/snippet}
      </PageHeader>
      <Note>
        Refresh exports checks stable Replays and lazer exports. For stable Data/r and linked lazer
        recordings, scan scores in Score Explorer. Favorites are saved in Toolbox.
      </Note>
      <GlobalSettings />
    {:else}
      <PageHeader title={current ? 'Recording list' : section.label}>
        {#snippet actions()}
          <Layout kind="group">
            <Button
              size="sm"
              variant={cards ? 'ghost' : 'default'}
              aria-pressed={!cards}
              onclick={() => view(false)}
            >
              <Icon name="Table2" />Table
            </Button>
            <Button
              size="sm"
              variant={cards ? 'default' : 'ghost'}
              aria-pressed={cards}
              onclick={() => view(true)}
            >
              <Icon name="LayoutGrid" />Cards
            </Button>
          </Layout>
          <Button variant="outline" disabled={busy || saving} onclick={() => scan(true)}>
            <Icon name="RefreshCw" />Refresh exports
          </Button>
        {/snippet}
      </PageHeader>
      {#if preferenceError}<Note live>Could not save the view preference on this device.</Note>{/if}
      <ComparisonPanel label="Replay results" {controls} {summary} {pagination} {pageKey}>
        {#if cards && rows.length}
          <Collection>
            {#each rows as row, index (row.key)}
              <ReplayCard
                {mark}
                {row}
                {manager}
                {index}
                selected={selected === row.key}
                {inspect}
              />
            {/each}
          </Collection>
        {:else if rows.length}
          <ReplayTable {mark} {rows} {selected} {inspect} {details} order={filters.order} />
        {:else if busy}
          <StateView kind="loading" title="Looking for local recordings…" />
        {:else if error}
          <StateView kind="error" title="Could not load recordings" description={error} />
        {:else if filtered}
          <StateView title="No matching recordings">
            {#snippet action()}{#if !more}<Button variant="outline" onclick={reset}>
                  Reset filters
                </Button>{/if}{/snippet}
          </StateView>
        {:else if section.value !== 'all'}
          <StateView
            title={current
              ? unavailable.length
                ? 'No available recordings'
                : 'This list is empty'
              : 'No recordings in ' + section.label}
            description={section.value === 'favorites'
              ? 'Inspect a recording and choose Favorite to save it in Toolbox.'
              : current
                ? 'Select recordings in All recordings and choose Add to list.'
                : undefined}
          >
            {#snippet action()}<Button variant="outline" onclick={() => navigate(sections[0])}>
                All recordings
              </Button>{/snippet}
          </StateView>
        {:else}
          <StateView
            title="No recordings found"
            description="Add a game installation and refresh exports. Scan scores in Score Explorer for stable Data/r and linked lazer recordings."
          >
            {#snippet action()}<Button onclick={() => navigate()}>
                Game installations
              </Button>{/snippet}
          </StateView>
        {/if}
      </ComparisonPanel>
      {#if cards && active}
        <Modal
          bind:open={inspecting}
          title={title(active)}
          description="Choose a recording copy, save a favorite or open Replay Viewer."
          returnFocus={() =>
            document.getElementById(
              'replay-row-' + rows.findIndex((item) => item.key === selected),
            ) ?? search}
        >
          <section id="replay-details" aria-label="Selected recording">
            <Layout kind="inset">
              {#if busy || error || canceled}
                <Layout kind="row">{@render scanStatus()}</Layout>
              {/if}
              {@render details(active)}
              {@render feedback()}
            </Layout>
          </section>
        </Modal>
      {/if}
    {/if}
  </AppShell>
{/if}
