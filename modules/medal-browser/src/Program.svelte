<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Checkbox,
    Button,
    Icon,
    LabelValue,
    Layout,
    matchWords,
    Note,
    PageHeader,
    Pager,
    RailGroup,
    RailItem,
    SearchField,
    screenHistory,
    Select,
    StateView,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import MedalOptions from './MedalOptions.svelte';
  import { awardHistory, byEarnedDate } from './comparison';
  import Results from './Results.svelte';
  import { fillPictures, type Pictures } from './pictures';
  import type { Catalog, Progress, OpenNearby } from './types';

  let {
    visible = true,
    backToToolbox,
    openNearby,
  }: { visible?: boolean; backToToolbox?: string; openNearby?: OpenNearby } = $props();
  const solutionKey = 'medal-browser.always-show-solution.v1';
  const key = 'medal-browser.view.v1';
  let settings = $state(false);
  const pop = screenHistory({
    active: () => visible,
    read: () => ({ page: settings ? 'settings' : 'medals' }),
    restore: (entry) => {
      focusUsername = false;
      settings = entry.page === 'settings';
    },
  });
  let alwaysShowSolution = $state(false);
  let solutionPreferenceError = $state(false);
  function saveSolutionPreference(enabled: boolean) {
    alwaysShowSolution = enabled;
    try {
      localStorage.setItem(solutionKey, String(enabled));
      solutionPreferenceError = false;
    } catch {
      solutionPreferenceError = true;
    }
  }
  let gallery = $state(false);
  let preferenceError = $state(false);
  let selected = $state<number | null>(null);
  let catalog = $state.raw<Catalog | null>(null);
  let snapshot = $state.raw<Progress | null>(null);
  let checking = $state(true);
  let progress = $derived(checking ? null : snapshot);
  let focusUsername = $state(false);
  let username = $state('');
  let pictures = $state<Pictures>({});
  let pictureMisses = $state(0);
  let pictureRetry = $state(0);
  let loading = $state(true);
  let downloading = $state(false);
  let refreshing = $state(false);
  let readingProgress = $state(false);
  let catalogError = $state('');
  let playerError = $state('');
  let linkError = $state('');
  let query = $state('');
  let category = $state('');
  let status = $state('');
  let search = $state<HTMLInputElement | null>(null);
  let page = $state(0);
  let size = $state(12);
  let playerRequest = 0;
  let nameRequest = 0;
  let catalogRequest = 0;
  const compare = awardHistory();
  let added = $state.raw<Set<number> | null>(null);
  let mode = $state('');
  let order = $state('');
  let medals = $derived(catalog?.medals ?? []);
  let solutions = $derived(medals.filter((m) => m.solution).length);
  let newCount = $derived(medals.filter((m) => added?.has(m.id)).length);
  let statuses = $derived([
    { value: '', label: 'All statuses' },
    { value: 'earned', label: 'Earned' },
    { value: 'remaining', label: 'Remaining' },
    ...(newCount ? [{ value: 'new', label: 'Newly earned' }] : []),
  ]);
  let categories = $derived([
    { value: '', label: 'All categories' },
    ...Array.from(new Set(medals.map((m) => m.category)))
      .sort()
      .map((value) => ({ value, label: value })),
  ]);
  let earned = $derived(new Set(progress?.awards.map((a) => a.id)));
  let count = $derived(medals.filter((m) => earned.has(m.id)).length);
  let matches = $derived.by(() => {
    const match = matchWords(query);
    return byEarnedDate(
      medals.filter(
        (m) =>
          (!category || m.category === category) &&
          (!mode || m.mode === 'Any' || m.mode === mode) &&
          (!progress ||
            !status ||
            (status === 'new' ? added?.has(m.id) : earned.has(m.id) === (status === 'earned'))) &&
          match([m.name, m.description, m.mode, m.category].join(' ')),
      ),
      progress,
      order,
    );
  });
  let shownPage = $derived(Math.min(page, Math.max(0, Math.ceil(matches.length / size) - 1)));
  let rows = $derived(matches.slice(shownPage * size, (shownPage + 1) * size));
  let matchedEarned = $derived(matches.filter((m) => earned.has(m.id)).length);
  function time(seconds: number) {
    return new Date(seconds * 1000).toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: 'short',
    });
  }
  function resetPage() {
    selected = null;
    page = 0;
    linkError = '';
  }
  function filter(value: string) {
    status = value;
    resetPage();
  }
  function reset() {
    query = category = mode = order = '';
    filter('');
    search?.focus();
  }
  function resize(next: number) {
    const anchor =
      selected === null ? shownPage * size : matches.findIndex((m) => m.id === selected);
    size = next;
    page = Math.floor(Math.max(0, anchor) / size);
  }
  async function view(next: boolean) {
    if (next === gallery) return;
    gallery = next;
    resize(next ? 9 : 12);
    try {
      localStorage.setItem(key, next ? 'gallery' : 'list');
      preferenceError = false;
    } catch {
      preferenceError = true;
    }
    await tick();
    if (selected !== null) document.getElementById('medal-' + selected)?.focus();
  }
  async function navigate(value: boolean, focus = false) {
    focusUsername = focus;
    settings = value;
    await tick();
    if (!visible) return;
    const target = value || selected !== null ? null : search;
    (target ?? document.getElementById('main'))?.focus();
    if (!target) window.scrollTo(0, 0);
  }
  function errorText(error: unknown, fallback: string) {
    return typeof error === 'string' ? error : fallback;
  }
  const day = 24 * 60 * 60 * 1000;
  let nextAttempt = 0;
  function checkCatalog() {
    if (!visible || settings || document.hidden || loading || downloading) return;
    const now = Date.now();
    if (now < nextAttempt) return;
    const age = catalog ? now - catalog.updated * 1000 : Infinity;
    if (age < 0 || age >= day || !solutions || !medals.some((m) => m.picture))
      void loadCatalog(true);
  }
  async function loadCatalog(refresh = false) {
    if (downloading) return;
    const request = ++catalogRequest;
    downloading = refresh;
    if (refresh) {
      catalogError = '';
      nextAttempt = Date.now() + 15 * 60 * 1000;
    }
    try {
      const value = await invoke<Catalog | null>('medal_catalog', { refresh });
      if (request !== catalogRequest) return;
      if (value) {
        if (refresh) nextAttempt = Date.now() + day;
        if (refresh || catalog?.updated !== value.updated) catalog = value;
        if (!categories.some((option) => option.value === category)) category = '';
        if (selected !== null && !checking) resize(size);
      } else if (refresh) catalogError = 'No catalog returned. Try again.';
    } catch (error) {
      if (request === catalogRequest)
        catalogError = errorText(error, 'Could not load medals. Try again.');
    } finally {
      if (request === catalogRequest) {
        loading = false;
        downloading = false;
        if (!refresh || nextAttempt === 0) checkCatalog();
      }
    }
  }
  function switchPlayer(name: string) {
    ++playerRequest;
    refreshing = false;
    readingProgress = false;
    username = name;
    snapshot = null;
    added = null;
    if (order) resetPage();
    order = '';
    playerError = '';
    if (status) filter('');
  }
  async function loadPlayer(refresh: boolean) {
    if (!username || refreshing) return;
    const request = ++playerRequest;
    const player = username;
    refreshing = refresh;
    readingProgress = !refresh;
    if (refresh) playerError = '';
    try {
      const value = await invoke<Progress | null>('medal_progress', { username: player, refresh });
      if (request !== playerRequest) return;
      const current = await invoke<string>('default_username');
      if (request !== playerRequest) return;
      if (current !== player) {
        switchPlayer(current);
        await loadPlayer(false);
        return;
      }
      if (value && value.username === player) {
        added = compare(value, refresh);
        snapshot = value;
        if (status === 'new' && !newCount) filter('');
        if (selected !== null && !matches.some((m) => m.id === selected)) selected = null;
        else if (selected !== null) resize(size);
      } else if (refresh || value)
        playerError = 'Could not verify this player. Check Global Settings.';
    } catch (error) {
      if (request === playerRequest)
        playerError = errorText(
          error,
          'Could not load player progress. Check Global Settings and retry.',
        );
    } finally {
      if (request === playerRequest) {
        refreshing = false;
        readingProgress = false;
      }
    }
  }
  async function syncPlayer(checkOnly = false) {
    if (!visible || settings) return;
    if (checkOnly && checking) return;
    const request = ++nameRequest;
    try {
      const name = await invoke<string>('default_username');
      if (request !== nameRequest) return;
      checking = false;
      if (name !== username) switchPlayer(name);
      else if (checkOnly) return;
      await loadPlayer(false);
    } catch {
      if (request !== nameRequest) return;
      checking = false;
      switchPlayer('');
      playerError = 'Could not read the default username. Check Global Settings.';
    }
  }
  async function activate(restoreFocus = false) {
    try {
      if (!solutionPreferenceError)
        alwaysShowSolution = localStorage.getItem(solutionKey) === 'true';
      const saved = localStorage.getItem(key) === 'gallery';
      if (saved !== gallery) {
        gallery = saved;
        resize(saved ? 9 : 12);
      }
    } catch {
      preferenceError = true;
    }
    checking = true;
    await Promise.all([loadCatalog(), syncPlayer()]);
    if (!restoreFocus || !visible || settings || selected === null) return;
    await tick();
    // The selected row can belong to a different page until the saved player filter is restored.
    if (document.activeElement === document.body || document.activeElement?.id === 'main') {
      (document.getElementById('medal-' + selected) ?? search)?.focus({ preventScroll: true });
    }
  }
  $effect(() => {
    if (!visible || settings) return;
    void untrack(() => activate(true));
    const daily = setInterval(checkCatalog, 60_000);
    const timer = setInterval(() => void syncPlayer(true), 3000);
    return () => {
      clearInterval(timer);
      clearInterval(daily);
      ++nameRequest;
      ++playerRequest;
      refreshing = false;
      readingProgress = false;
      checking = true;
    };
  });
  $effect(() => {
    if (!visible || settings || !catalog) return;
    const current = catalog;
    const controller = new AbortController();
    pictureMisses = 0;
    void pictureRetry;
    untrack(() => {
      for (const id of Object.keys(pictures)) {
        if (!current.medals.some((m) => m.id === Number(id) && m.picture === pictures[m.id]?.name))
          delete pictures[Number(id)];
      }
      void fillPictures(current.medals, pictures, controller.signal).then((misses) => {
        if (!controller.signal.aborted) pictureMisses = misses;
      });
    });
    return () => controller.abort();
  });
  async function openReference() {
    linkError = '';
    try {
      await invoke('open_medal_reference');
    } catch {
      linkError =
        'Could not open the reference. Visit https://inex.osekai.net/medals in your browser.';
    }
  }
</script>

<svelte:window
  onpopstate={pop}
  ononline={() => {
    // A reconnect can arrive before the old request rejects. Retry once it settles.
    if (catalogError || downloading) nextAttempt = 0;
    checkCatalog();
    if (pictureMisses) pictureRetry++;
  }}
  onfocus={() => {
    if (visible && !settings) void activate();
  }}
/>

{#snippet rail()}
  <RailGroup label="Catalog">
    <RailItem
      icon="Trophy"
      count={catalog ? String(medals.length) : undefined}
      current={!settings && !status}
      onclick={() => {
        if (settings) void navigate(false);
        else filter('');
      }}
    >
      All medals
    </RailItem>
    {#if progress && catalog}
      <RailItem
        icon="CircleCheck"
        count={String(count)}
        current={!settings && status === 'earned'}
        onclick={() => {
          filter('earned');
          void navigate(false);
        }}
      >
        Earned
      </RailItem>
      <RailItem
        icon="CircleDashed"
        count={String(medals.length - count)}
        current={!settings && status === 'remaining'}
        onclick={() => {
          filter('remaining');
          void navigate(false);
        }}
      >
        Remaining
      </RailItem>
    {/if}
  </RailGroup>
{/snippet}

{#snippet pagination()}
  <Pager
    page={shownPage}
    {size}
    total={matches.length}
    noun={matches.length === 1 ? 'medal' : 'medals'}
    change={async (index) => {
      page = index;
      selected = null;
      await tick();
    }}
    pageSize={{ choices: [9, 12, 24, 48], change: resize }}
  />
{/snippet}

{#if visible}
  <AppShell
    name="Medal Browser"
    {rail}
    {backToToolbox}
    settings={{ label: 'Global Settings', current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Global Settings">
        {#snippet actions()}<Button variant="outline" onclick={() => navigate(false)}>
            <Icon name="ArrowLeft" />Back to medals
          </Button>{/snippet}
      </PageHeader>
      <GlobalSettings {focusUsername} />
    {:else}
      <Layout>
        <PageHeader title="Medals">
          {#snippet actions()}
            <Layout kind="row">
              <Checkbox
                label="Always show solution"
                bind:checked={() => alwaysShowSolution, saveSolutionPreference}
              />
              <Layout kind="group">
                <Button
                  size="sm"
                  variant={!gallery ? 'default' : 'ghost'}
                  aria-pressed={!gallery}
                  onclick={() => view(false)}
                >
                  <Icon name="List" />List
                </Button>
                <Button
                  size="sm"
                  variant={gallery ? 'default' : 'ghost'}
                  aria-pressed={gallery}
                  onclick={() => view(true)}
                >
                  <Icon name="LayoutGrid" />Gallery
                </Button>
              </Layout>
            </Layout>
          {/snippet}
        </PageHeader>
        {#if solutionPreferenceError}<Note live>
            Could not save the solution preference. It applies to this session only.
          </Note>{/if}
        {#if preferenceError}<Note live>
            View preference unavailable. This change may only last until exit.
          </Note>{/if}
        {#if checking}<Note live>Checking default player…</Note>{:else}
          <Layout kind="review">
            <Layout kind="tight">
              <Layout kind="row">
                <LabelValue size="large">{username || 'No player selected'}</LabelValue>
                <Button variant="link" size="sm" onclick={() => navigate(true, true)}>
                  {username ? 'Global Settings' : 'Set username'}
                </Button>
              </Layout>
              <LabelValue tone="muted" size="small">
                {progress
                  ? 'Progress saved ' + time(progress.updated)
                  : readingProgress
                    ? 'Reading saved progress…'
                    : 'Progress unknown'}
              </LabelValue>
            </Layout>
            {#if catalog && progress}
              <Layout kind="row">
                <LabelValue tone="positive" size="large">{count} earned</LabelValue>
                <LabelValue size="large">{medals.length - count} remaining</LabelValue>
                <LabelValue tone="muted">{medals.length} total</LabelValue>
                {#if newCount}
                  <Button
                    size="sm"
                    variant={status === 'new' ? 'default' : 'outline'}
                    aria-pressed={status === 'new'}
                    onclick={() => {
                      if (status === 'new') filter('');
                      else {
                        query = category = mode = '';
                        filter('new');
                      }
                    }}
                  >
                    {newCount}
                    {added && added.size > newCount ? 'new in catalog' : 'newly earned'}
                  </Button>
                {/if}
              </Layout>
            {/if}
            {#if username}
              <Layout kind="tight">
                <Button disabled={refreshing || readingProgress} onclick={() => loadPlayer(true)}>
                  <Icon name="RefreshCw" />{refreshing ? 'Refreshing…' : 'Refresh progress'}
                </Button>
                <LabelValue size="tiny" tone="muted">
                  Sends username to osu! · Saves results locally
                </LabelValue>
              </Layout>
            {/if}
          </Layout>
          {#if progress && (added || (catalog && earned.size > count))}
            <Note live>
              {#if added}
                {added.size
                  ? added.size + ' newly earned since the previous refresh.'
                  : 'No newly earned medals.'}
              {/if}
              {#if catalog && earned.size > count}
                {earned.size - count}
                {earned.size - count === 1 ? 'award is' : 'awards are'} outside this catalog{added &&
                added.size > newCount
                  ? ', including ' + (added.size - newCount) + ' new'
                  : ''}. New medals are checked daily.
              {/if}
            </Note>
          {/if}
          {#if playerError}<Note live>
              {playerError}
              {progress ? 'Showing saved progress.' : 'Progress unknown.'}
            </Note>{/if}
        {/if}
        {#if catalogError}<Note live>
            {catalogError}
            {catalog ? 'Showing the saved catalog.' : ''}
          </Note>{/if}
        {#if catalog}
          <Layout kind="filters">
            <SearchField
              compact
              quick
              label="Search medals"
              placeholder="Search medals"
              bind:ref={search}
              bind:value={
                () => query,
                (v) => {
                  query = v;
                  resetPage();
                }
              }
            />
            <Select
              compact
              label="Status"
              options={statuses}
              disabled={!progress}
              bind:value={() => status, filter}
            />
            <Select
              compact
              label="Category"
              options={categories}
              bind:value={
                () => category,
                (v) => {
                  category = v;
                  resetPage();
                }
              }
            />
            <MedalOptions
              known={!!progress}
              bind:mode={
                () => mode,
                (v) => {
                  mode = v;
                  resetPage();
                }
              }
              bind:order={
                () => order,
                (v) => {
                  order = v;
                  resetPage();
                }
              }
            />
            <Button variant="outline" size="sm" onclick={reset}>Reset filters</Button>
          </Layout>
          <Layout kind="between">
            <Note live>
              {matches.length}
              {matches.length === 1 ? 'match' : 'matches'}{progress
                ? ' · ' +
                  matchedEarned +
                  ' earned · ' +
                  (matches.length - matchedEarned) +
                  ' remaining'
                : ''}
            </Note>
            <Layout kind="row">
              <LabelValue tone="muted" size="small">
                Osekai Inex · Saved {time(catalog.updated)} · {solutions}
                {solutions === 1 ? 'solution' : 'solutions'} · Checks daily
              </LabelValue>
              <Button
                variant="outline"
                size="sm"
                disabled={downloading}
                onclick={() => loadCatalog(true)}
              >
                <Icon name="RefreshCw" />{downloading ? 'Downloading…' : 'Refresh catalog'}
              </Button>
            </Layout>
          </Layout>
          {#if pictureMisses}
            <Layout kind="row">
              <Note live>Some medal pictures are unavailable. Showing category icons.</Note>
              <Button variant="outline" size="sm" onclick={() => pictureRetry++}>
                Retry pictures
              </Button>
            </Layout>
          {/if}
          {#if Object.values(pictures).some((image) => image && !image.saved)}
            <Note live>
              Some pictures are available for this session only. Check local storage before
              restarting.
            </Note>
          {/if}
          {#if linkError}<Note live>{linkError}</Note>{/if}
          <Results
            {rows}
            {pictures}
            {gallery}
            {alwaysShowSolution}
            {selected}
            select={(id) => {
              selected = id;
              linkError = '';
            }}
            {progress}
            {openReference}
            {openNearby}
            {pagination}
          >
            {#snippet empty()}
              <StateView
                title="No matching medals"
                description="Try a different search or reset your filters."
              >
                {#snippet action()}<Button onclick={reset}>Clear filters</Button>{/snippet}
              </StateView>
            {/snippet}
          </Results>
        {:else if loading || downloading}
          <StateView
            kind="loading"
            title={downloading ? 'Downloading medals…' : 'Reading saved medals…'}
          />
        {:else}
          <StateView
            kind={catalogError ? 'error' : 'empty'}
            title="No saved medal catalog"
            description="Download names, categories, hints and solutions from Osekai Inex. Solutions stay hidden until you reveal them. Missing pictures are saved automatically from osu! when you open Medal Browser. No username is sent for pictures."
          >
            {#snippet action()}<Button onclick={() => loadCatalog(true)}>
                <Icon name="Download" />{catalogError ? 'Retry download' : 'Download catalog'}
              </Button>{/snippet}
          </StateView>
        {/if}
      </Layout>
    {/if}
  </AppShell>
{/if}
