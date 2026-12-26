<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    screenHistory,
    PageHeader,
    Layout,
    Button,
    Icon,
    Select,
    SearchField,
    Note,
    Badge,
    RailGroup,
    RailItem,
    Pager,
    StateView,
    Dialog,
    playback,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import Results from './Results.svelte';
  import { labels, type Auditor, type Inventory, type Page } from './desktop';
  let {
    visible = true,
    backToToolbox,
    auditor,
  }: { visible?: boolean; backToToolbox?: string; auditor?: Auditor } = $props();

  const preference = 'beatmap-auditor.view.v1';
  let preferenceError = $state(false);
  function readPreference() {
    try {
      return localStorage.getItem(preference) === 'cards';
    } catch {
      preferenceError = true;
      return false;
    }
  }
  let cards = $state(readPreference());
  let settings = $state(false);
  let data = $state.raw<Inventory>();
  let report = $derived(data?.report);
  let result = $state.raw<Page>();
  let selected = $state('');
  let scope = $state('');
  let source = $state('');
  let search = $state('');
  let kind = $state('');
  let sort = $state('');
  let invalidSearch = $derived(
    new TextEncoder().encode(search).length > 1024 || (search.match(/\S+/g)?.length ?? 0) > 32,
  );
  let copyOffset = $state(0);
  let searchInput = $state<HTMLInputElement | null>(null);
  let page = $state(0);
  let size = $state(6);
  let job = $state('');
  let stopping = $state(false);
  let progress = $state('');
  let message = $state('');
  let failure = $state('');
  let pageError = $state('');
  let retryTarget = $state('');
  let session = 0;
  let request = 0;
  let pending = $state(false);
  const time = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const kinds = [
    { value: '', label: 'All findings' },
    ...Object.entries(labels).map(([value, label]) => ({ value, label })),
    { value: 'shared', label: 'Cross-installation matches' },
  ];
  const orders = [
    { value: '', label: 'By finding' },
    { value: 'title', label: 'Title A–Z' },
    { value: 'descending', label: 'Title Z–A' },
  ];
  let sources = $derived((data?.sources ?? []).map((value) => ({ value, label: value })));
  let partial = $derived(report && (report.unchecked > 0 || report.unavailable.length > 0));

  function clearResults() {
    request++;
    result = undefined;
    page = 0;
    copyOffset = 0;
    selected = '';
    pending = false;
    pageError = '';
  }
  async function load(next = page) {
    const id = ++request;
    if (!auditor || !report) return;
    if (invalidSearch) {
      pending = false;
      result = undefined;
      pageError = '';
      return;
    }
    const run = report.run;
    pending = true;
    pageError = '';
    try {
      const response = await auditor.page({
        run,
        detail: selected,
        copyOffset,
        offset: next * size,
        limit: size,
        search,
        kind,
        source,
        sort,
      });
      if (id !== request || run !== report?.run) return;
      if (next > 0 && !response.items.length) {
        await load(Math.max(0, Math.ceil(response.total / size) - 1));
        return;
      }
      page = next;
      result = response;
      if (!response.items.some((item) => item.id === selected))
        selected = cards ? (response.items[0]?.id ?? '') : '';
    } catch {
      if (id !== request) return;
      result = undefined;
      pageError = 'Results could not be read. Reload to check folder access and the current index.';
    } finally {
      if (id === request) pending = false;
    }
  }
  async function sync() {
    if (!auditor || !visible || settings || job) return;
    const id = ++session;
    try {
      const current = await auditor.state();
      if (id !== session) return;
      if (data?.token !== current.token || data?.report?.run !== current.report?.run) {
        if (data?.report && !current.report)
          message =
            'The index or game folders changed. Check files again. Previous findings may no longer be listed.';
        clearResults();
        source = '';
        scope = current.report?.scope ?? '';
        retryTarget = '';
        failure = '';
      }
      data = current;
      if (!retryTarget) failure = '';
      if (current.report) await load();
    } catch {
      if (id !== session) return;
      retryTarget = '';
      data = undefined;
      clearResults();
      failure = 'The shared library is unavailable. Check folder access and reload.';
    }
  }
  async function resume() {
    const restoreFocus = !!selected;
    if (report && !job) result = undefined;
    await sync();
    await tick();
    if (restoreFocus && visible && !settings && !job) {
      const node =
        document.getElementById('finding-' + selected) ??
        searchInput ??
        document.getElementById('check-files');
      node?.focus({ preventScroll: true });
      node?.scrollIntoView({ block: 'nearest' });
    }
  }
  const pop = screenHistory({
    active: () => visible,
    read: () => ({
      page: settings ? 'settings' : cards ? 'cards' : selected ? 'detail' : 'list',
      cards,
      selected,
      run: report?.run,
      search,
      kind,
      source,
      sort,
      index: page,
      size,
      copyOffset,
    }),
    restore: (entry) => {
      const returning = settings;
      settings = entry.page === 'settings';
      if (settings) return;
      cards = entry.cards;
      if (entry.run === report?.run) {
        selected = entry.selected;
        search = entry.search;
        kind = entry.kind;
        source = entry.source;
        sort = entry.sort;
        page = entry.index;
        size = entry.size;
        copyOffset = entry.copyOffset;
      }
      if (!returning && visible) void resume();
    },
    replace: (from, to) => from.page === 'detail' && to.page === 'list',
  });
  $effect(() => {
    if (visible && !settings && auditor) untrack(() => void resume());
    return () => {
      session++;
      request++;
    };
  });
  async function navigate(value: boolean) {
    settings = value;
    await tick();
    if (visible) {
      document.getElementById('main')?.focus();
      window.scrollTo(0, 0);
    }
  }
  async function view(value: boolean) {
    if (cards === value) return;
    if (!selected) {
      const anchor = result?.items.find((item) => {
        const rect = document.getElementById('finding-' + item.id)?.getBoundingClientRect();
        return rect && rect.bottom > 0 && rect.top < window.innerHeight;
      });
      selected = anchor?.id ?? result?.items[0]?.id ?? '';
    }
    cards = value;
    try {
      localStorage.setItem(preference, value ? 'cards' : 'list');
      preferenceError = false;
    } catch {
      preferenceError = true;
    }
    await tick();
    const node = document.getElementById('finding-' + selected);
    node?.focus({ preventScroll: true });
    node?.scrollIntoView({ block: 'nearest' });
  }
  function filters() {
    copyOffset = 0;
    selected = '';
    void load(0);
  }
  function reset() {
    kind = source = sort = search = '';
    filters();
    searchInput?.focus();
  }
  async function stop() {
    if (!job || !auditor || stopping) return;
    stopping = true;
    try {
      await (job === 'refresh' ? auditor.cancelRefresh() : auditor.cancel());
    } catch {
      stopping = false;
      message = 'Cancellation failed. Try again.';
    }
  }
  async function execute(target = '') {
    if (job || !auditor || !data) return;
    const service = auditor;
    const original = data;
    const refresh = target === 'refresh';
    const retry = !!target && !refresh;
    const before = selected;
    const position = result?.items.findIndex((item) => item.id === before) ?? -1;
    job = target || 'check';
    session++;
    request++;
    pending = false;
    failure = message = progress = retryTarget = '';
    stopping = false;
    let polling = false;
    const generation = session;
    const timer = setInterval(async () => {
      if (polling) return;
      polling = true;
      try {
        const stats = refresh ? await service.refreshProgress() : await service.progress();
        if (generation === session && job && stats)
          progress =
            stats.length === 3
              ? stats[0] + ' · ' + stats[1] + ' / ' + stats[2]
              : stats[1]
                ? stats[0] + ' / ' + stats[1]
                : 'Preparing inventory…';
      } catch {
        /* Completion still reports an authoritative result. */
      } finally {
        polling = false;
      }
    }, 350);
    try {
      if (refresh) {
        const updated = await service.refresh();
        playback.invalidate();
        message = updated.warnings
          ? 'Library refreshed with ' +
            updated.warnings +
            ' warnings. Check folder access before relying on coverage.'
          : 'Shared library refreshed. Check files against the updated index.';
      } else {
        const summary = await service.check(
          original.token,
          retry ? (original.report?.scope ?? '') : scope,
          target,
          original.report?.run ?? 0,
        );
        data = { ...original, report: summary };
        if (!target.startsWith('audio-')) copyOffset = 0;
        if (!retry) {
          clearResults();
          source = kind = sort = search = '';
        }
        message = retry ? 'Recheck complete. Other files retain their previous check times.' : '';
      }
    } catch (error) {
      if (stopping) message = 'Operation stopped. Check the last completed report below.';
      else {
        failure =
          typeof error === 'string' ? error : 'Could not finish. Check your folders and try again.';
        retryTarget = target || 'check';
      }
    } finally {
      clearInterval(timer);
      job = '';
      stopping = false;
      if (visible && !settings) {
        await sync();
        await tick();
        if (
          retry &&
          before &&
          result &&
          !result.items.some((i) => i.id === before) &&
          position >= 0
        ) {
          message = 'The previous finding is no longer in these results.';
          selected = result?.items[position]?.id ?? result?.items.at(-1)?.id ?? '';
        }
        if (retry) (document.getElementById('finding-' + selected) ?? searchInput)?.focus();
        else document.getElementById('check-files')?.focus({ preventScroll: true });
      }
    }
  }
</script>

<svelte:window onpopstate={pop} onfocus={() => void sync()} />
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="List" current={!settings} onclick={() => navigate(false)}>Findings</RailItem>
  </RailGroup>
{/snippet}
{#if visible}
  <AppShell
    name="Beatmap Auditor"
    {rail}
    {backToToolbox}
    settings={{ label: 'Global Settings', current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Global Settings">
        {#snippet actions()}<Button variant="outline" onclick={() => navigate(false)}>
            <Icon name="ArrowLeft" />Back to findings
          </Button>{/snippet}
      </PageHeader>
      <GlobalSettings />
    {:else}
      <Layout>
        <PageHeader title="File check" description="Game files read-only · Paths hidden">
          {#snippet actions()}
            <Layout kind="row">
              <Layout kind="group">
                <Button
                  aria-pressed={!cards}
                  variant={cards ? 'ghost' : 'default'}
                  size="sm"
                  onclick={() => view(false)}
                >
                  <Icon name="List" />List
                </Button>
                <Button
                  aria-pressed={cards}
                  variant={cards ? 'default' : 'ghost'}
                  size="sm"
                  onclick={() => view(true)}
                >
                  <Icon name="LayoutGrid" />Cards
                </Button>
              </Layout>
              {#if sources.length}
                <Select
                  label="Check scope"
                  compact
                  options={[{ value: '', label: 'All installations' }, ...sources]}
                  bind:value={
                    () => scope,
                    (v) => {
                      scope = v;
                      failure = retryTarget = '';
                    }
                  }
                  disabled={!!job}
                />
                <Dialog
                  trigger="Refresh library"
                  variant="outline"
                  icon="RefreshCw"
                  title="Refresh the shared library?"
                  description="Refresh updates the Toolbox index from available game folders. Missing files may disappear from the index. Check files first to review existing entries. Game files stay untouched."
                  confirm="Refresh library"
                  disabled={!!job}
                  onconfirm={() => execute('refresh')}
                />
                {#if job}
                  <Button disabled={stopping} onclick={stop}>
                    <Icon name="Square" />{stopping ? 'Stopping…' : 'Cancel'}
                  </Button>
                {:else if data?.token}
                  <Button id="check-files" onclick={() => execute()}>
                    <Icon name="Search" />Check files
                  </Button>
                {/if}
              {/if}
            </Layout>
          {/snippet}
        </PageHeader>
        {#if preferenceError}<Note live>
            View preference unavailable. This change may only last until exit.
          </Note>{/if}
        {#if job}<Note live>
            {job === 'refresh' ? 'Refreshing the shared library' : 'Checking indexed files'}… {progress}
            {report ? 'Showing previous results.' : ''}
          </Note>{/if}
        {#if message}<Note live>{message}</Note>{/if}
        {#if failure}<Layout kind="review">
            <Note live>{failure}</Note><Button
              disabled={!!job}
              onclick={() =>
                retryTarget && data ? execute(retryTarget === 'check' ? '' : retryTarget) : sync()}
            >
              {retryTarget && data ? 'Retry' : 'Reload'}
            </Button>
          </Layout>{/if}
        {#if !auditor}<StateView
            title="Open the desktop app"
            description="Checking local files requires a desktop installation of Toolbox or Beatmap Auditor."
          />
        {:else if !data}
          {#if !failure}<StateView kind="loading" title="Opening the shared library…" />{/if}
        {:else if !sources.length}
          <StateView
            title="Add a game folder"
            description="Choose a stable or lazer installation to check local beatmaps."
          >
            {#snippet action()}<Button onclick={() => navigate(true)}>
                Open Global Settings
              </Button>{/snippet}
          </StateView>
        {:else if !data.token}
          <StateView
            title="Refresh the library first"
            description="Use Refresh library to index approved folders without importing scores. A first index can reveal missing audio for existing maps. It cannot recover missing .osu entries."
          />
        {:else if !report}
          <StateView
            title="Check indexed files"
            description="Choose Check files to verify indexed .osu revisions and look for missing audio. Refresh library updates the shared index and can remove missing entries."
          />
        {:else}
          <Layout kind="review">
            <Layout kind="row">
              <Badge variant={partial ? 'warning' : 'success'}>
                <Icon name={partial ? 'TriangleAlert' : 'CircleCheck'} size={14} />{partial
                  ? 'Partial check'
                  : 'Check complete'}
              </Badge>
              <Note live>
                {time.format(report.time)} · {report.scope || 'All installations'} · {report.checked.toLocaleString()}
                maps checked · {report.unchecked.toLocaleString()} unchecked
              </Note>
            </Layout>
            {#if report.unchecked}<Button
                variant="secondary"
                disabled={!!job}
                onclick={() => execute('unchecked')}
              >
                <Icon name="RotateCcw" />Retry unchecked
              </Button>{/if}
          </Layout>
          {#if report.unavailable.length}<Note live>
              Incomplete coverage for {report.unavailable.join(', ')}. Reconnect or check
              overlapping game folders, then check files again. Refresh if the source has no index.
            </Note>{/if}
          <Layout kind="atlas-controls">
            <SearchField
              quick
              label="Search beatmaps"
              placeholder="Title, artist, difficulty, audio or revision"
              bind:ref={searchInput}
              bind:value={
                () => search,
                (v) => {
                  search = v;
                  filters();
                }
              }
            />
            <Select
              label="Finding"
              options={kinds}
              bind:value={
                () => kind,
                (v) => {
                  kind = v;
                  filters();
                }
              }
            />
            <Select
              label="Source"
              options={[
                { value: '', label: 'All sources' },
                ...sources.filter((x) => !report?.scope || x.value === report.scope),
              ]}
              bind:value={
                () => source,
                (v) => {
                  source = v;
                  filters();
                }
              }
            />
            <Layout kind="field-action">
              <Select
                label="Sort"
                options={orders}
                bind:value={
                  () => sort,
                  (v) => {
                    sort = v;
                    filters();
                  }
                }
              />
              <Button variant="outline" onclick={reset}>
                <Icon name="FilterX" />Clear filters
              </Button>
            </Layout>
          </Layout>
          {#if invalidSearch}<Note live>
              Shorten the search to 32 words and 1,024 bytes or fewer.
            </Note>
          {:else if pageError}<StateView
              kind="error"
              title="Reload findings"
              description={pageError}
            >
              {#snippet action()}<Button onclick={sync}>Reload</Button>{/snippet}
            </StateView>
          {:else if result}
            {#if result.items.length}
              <Results
                items={result.items}
                {selected}
                select={(id) => {
                  selected = id;
                  copyOffset = 0;
                }}
                changeCopies={async (id, n) => {
                  selected = id;
                  copyOffset = n * 16;
                  await load();
                }}
                {cards}
                busy={!!job || pending}
                recheck={(id) => execute(id)}
              />
              <Pager
                {page}
                {size}
                total={result.total}
                noun="findings"
                change={async (n) => {
                  copyOffset = 0;
                  selected = '';
                  await load(n);
                }}
                pageSize={{
                  choices: [6, 15, 30, 50],
                  change: (n) => {
                    const pos =
                      page * size +
                      Math.max(0, result?.items.findIndex((i) => i.id === selected) ?? 0);
                    size = n;
                    void load(Math.floor(pos / n));
                  },
                }}
              />
            {:else if search || source || kind}
              <StateView
                title="No matching findings"
                description="Try another search or clear the filters."
              />
            {:else}
              <StateView
                title={partial
                  ? 'Coverage incomplete'
                  : report.checked
                    ? 'No issues found in checked files'
                    : 'No indexed files'}
                description={partial
                  ? 'Review the sources above. Unavailable files cannot be confirmed missing.'
                  : report.checked
                    ? 'Choose Cross-installation matches to compare copies between installations.'
                    : 'Check your game folders and refresh the shared library.'}
              />
            {/if}
          {:else if pending}<Note live>Loading findings…</Note>{/if}
        {/if}
      </Layout>
    {/if}
  </AppShell>
{/if}
