<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Button,
    Field,
    FileButton,
    Icon,
    LabelValue,
    Layout,
    Note,
    PageHeader,
    Panel,
    RailGroup,
    RailItem,
    Select,
    StateView,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import Results from './Results.svelte';
  import {
    combine,
    difficultyLink,
    modes,
    rank,
    readPool,
    type Candidate,
    type Player,
    type Pool,
    type Recommender,
  } from './model';
  import { sampleMaps, samplePlayer } from './sample';
  let {
    visible = true,
    backToToolbox,
    recommender,
  }: { visible?: boolean; backToToolbox?: string; recommender?: Recommender } = $props();
  const browser = !untrack(() => recommender);
  let demo = $state(browser);
  let section = $state('recommend');
  let name = $state(browser ? 'Nori' : '');
  let mode = $state('0');
  let loadedMode = $state(0);
  let player = $state.raw<Player | undefined>(browser ? samplePlayer() : undefined);
  let playerDate = $state(browser ? 'Dec 30' : '');
  let local = $state.raw<Candidate[]>(browser ? sampleMaps() : []);
  let pool = $state.raw<Pool>();
  let libraryDate = $state(browser ? 'Dec 28' : '');
  let scope = $state(browser ? 'both' : 'all');
  let selected = $state('');
  let table = $state(false);
  let scenario = $state('0');
  let request = 0;
  let cancellable = $state(false);
  let work = $state('');
  let error = $state('');
  let status = $state('');
  let feedback = $state.raw<{ target: string; message: string }>();
  let input = $state<HTMLInputElement | null>(null);
  const positions = { main: 0, side: 0 };
  const day = () => new Date().toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  const modeOptions = modes.map((label, i) => ({ label, value: String(i) }));
  const scopes = [
    { label: 'All maps', value: 'all' },
    { label: 'Installed only', value: 'both' },
    { label: 'Installed in stable', value: 'stable' },
    { label: 'Installed in lazer', value: 'lazer' },
    { label: 'Not installed', value: 'missing' },
  ];
  const activePool = $derived(!demo && pool?.mode === loadedMode ? pool : undefined);
  const ranked = $derived(rank(combine(local, activePool), player, activePool?.players ?? 0));
  const rows = $derived(
    ranked.filter(({ map }) => {
      if (scope === 'all') return true;
      if (scope === 'missing') return !!libraryDate && !map.clients.length;
      return scope === 'both' ? map.clients.length > 0 : map.clients.some((c) => c === scope);
    }),
  );
  const current = $derived(rows.find((row) => row.map.revision === selected) ?? rows[0]);
  function changeScope(next: string) {
    const previous = current?.map.revision;
    scope = next;
    selected =
      rows.find((row) => row.map.revision === previous)?.map.revision ??
      rows[0]?.map.revision ??
      '';
    positions.main = 0;
    positions.side = 0;
  }
  const historyChange = screenHistory({
    active: () => visible,
    read: () => ({ page: section }),
    restore: (s) => (section = s.page),
  });
  const busy = $derived(!!work);
  const sampleInfo = 'Fictional sample';
  let visited = false;
  $effect(() => {
    if (!visible) return;
    const id = requestAnimationFrame(() => {
      if (section !== 'recommend') return;
      const row =
        visited && current ? document.getElementById('pick-' + current.map.revision) : null;
      (row || input)?.focus({ preventScroll: true });
      visited = true;
    });
    return () => cancelAnimationFrame(id);
  });
  async function navigate(next: string) {
    section = next;
    await tick();
    if (!visible) return;
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
  function resetFilters() {
    changeScope('all');
  }
  function clearResults() {
    local = [];
    player = undefined;
    selected = '';
    libraryDate = '';
    playerDate = '';
    error = '';
    status = '';
    feedback = undefined;
    scenario = '0';
    positions.main = 0;
    positions.side = 0;
    resetFilters();
  }
  function example() {
    clearResults();
    demo = true;
    loadedMode = 0;
    mode = '0';
    name = 'Nori';
    player = samplePlayer();
    playerDate = 'Dec 30';
    local = sampleMaps();
    libraryDate = 'Dec 28';
    scope = 'both';
    void navigate('recommend');
  }
  function leaveExample() {
    clearResults();
    demo = false;
    name = '';
    mode = String(pool?.mode ?? 0);
    loadedMode = Number(mode);
    void navigate('recommend');
  }
  function cancel() {
    ++request;
    work = '';
    status = 'Cancelled. Previous results kept.';
    if (!demo)
      void recommender?.cancel().catch(() => {
        status = 'Stopped waiting for the request.';
      });
  }
  function begin(message: string, canCancel = true) {
    cancellable = canCancel;
    error = '';
    status = '';
    feedback = undefined;
    work = message;
    return ++request;
  }
  function fail(e: unknown) {
    return typeof e === 'string'
      ? e
      : e instanceof Error
        ? e.message
        : 'Request failed. Try again.';
  }
  async function refresh(target = loadedMode) {
    if (busy) return;
    const token = begin('Checking indexed beatmaps…');
    try {
      if (demo) {
        local = sampleMaps();
        libraryDate = day();
        status = 'Fictional pool refreshed.';
        return;
      }
      if (!recommender) throw new Error('Use Toolbox desktop to read an installed library.');
      const hashes = pool?.mode === target ? pool.maps.map((m) => m.revision) : [];
      const maps = await recommender.pool(target, hashes);
      if (token !== request) return;
      if (target !== loadedMode) {
        clearResults();
        loadedMode = target;
      }
      local = maps;
      libraryDate = day();
      status = maps.length
        ? maps.length + ' local difficulties checked.'
        : 'No supported indexed charts in this mode. Refresh the library in Beatmap Explorer.';
    } catch (e) {
      if (token === request) error = fail(e);
    } finally {
      if (token === request) work = '';
    }
  }
  async function lookup() {
    if (busy) return;
    const query = name.trim();
    if (!query) {
      error = 'Enter a player name or ID.';
      input?.focus();
      return;
    }
    const target = Number(mode);
    const token = begin('Looking up public top plays…');
    try {
      let result: Player;
      if (demo) {
        if (target !== 0 || !['nori', 'rei'].includes(query.toLowerCase()))
          throw new Error(
            'Sample players are Nori and Rei in osu!standard. Use Toolbox desktop for public lookups.',
          );
        result = samplePlayer(query.toLowerCase() === 'rei' ? 'Rei' : 'Nori');
      } else if (recommender) result = await recommender.player(query, target);
      else throw new Error('Public lookup requires Toolbox desktop.');
      if (request !== token) return;
      if (target !== loadedMode) {
        clearResults();
        loadedMode = target;
      }
      player = result;
      playerDate = day();
      name = result.name;
      selected = '';
      positions.main = 0;
      if (!libraryDate && !demo) {
        work = '';
        await refresh(target);
      }
    } catch (e) {
      if (request === token) error = fail(e);
    } finally {
      if (request === token) work = '';
    }
  }
  async function importFile(file: File) {
    if (busy) return;
    const token = begin('Validating pool…');
    try {
      const next = await readPool(file);
      if (request !== token) return;
      if (demo || next.mode !== loadedMode) {
        clearResults();
        name = '';
      }
      demo = false;
      loadedMode = next.mode;
      mode = String(next.mode);
      selected = '';
      positions.main = 0;
      // A prior check covered the old pool's hashes, not this replacement.
      libraryDate = '';
      pool = next;
      status =
        'Imported ' +
        next.maps.length +
        (next.maps.length === 1 ? ' difficulty.' : ' difficulties.');
      if (recommender) {
        work = '';
        await refresh(next.mode);
      }
    } catch (e) {
      if (token === request)
        error = (e instanceof SyntaxError ? 'Invalid JSON.' : fail(e)) + ' Previous pool kept.';
    } finally {
      if (request === token) work = '';
    }
  }
  async function action(map: Candidate, copy: boolean) {
    const target = map.revision;
    if (busy || current?.map.revision !== target) return;
    const token = begin(copy ? 'Copying…' : 'Sending difficulty…', false);
    let message = '';
    try {
      if (demo)
        message = copy
          ? 'Sample only. Fictional difficulties have no public link.'
          : 'Sample only. No game was opened.';
      else if (copy) {
        await navigator.clipboard.writeText(difficultyLink(map));
        message = 'Difficulty link copied.';
      } else if (!recommender) message = 'Open this pool in Toolbox desktop to launch osu!.';
      else {
        await recommender.open(
          map.id,
          map.set,
          map.clients.length ? map.revision : null,
          scope === 'stable' || scope === 'lazer' ? scope : 'both',
        );
        message = 'Request sent to your default osu! client.';
      }
    } catch (e) {
      message = copy ? 'Copy this link manually — ' + difficultyLink(map) : fail(e);
    }
    if (request === token) {
      work = '';
      feedback = { target, message };
    }
  }
</script>

<svelte:window onpopstate={historyChange} />
{#snippet rail()}
  <RailGroup label="Discover">
    <RailItem
      icon="Sparkles"
      current={section === 'recommend'}
      onclick={() => navigate('recommend')}
    >
      Recommendations
    </RailItem>
    <RailItem icon="Layers" current={section === 'pool'} onclick={() => navigate('pool')}>
      Map pool
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet refreshButton()}
  <Button
    variant="outline"
    size="sm"
    disabled={busy}
    onclick={() => refresh(demo ? loadedMode : Number(mode))}
  >
    <Icon name="RefreshCw" />Refresh pool
  </Button>
{/snippet}
{#snippet notices()}
  {#if work}<Layout kind="row">
      <Note live>
        {work}
      </Note>{#if cancellable}<Button size="sm" variant="outline" onclick={cancel}>
          Cancel
        </Button>{/if}
    </Layout>{/if}
  {#if error}<Layout kind="row">
      <Note live>{error}</Note><Button size="sm" variant="ghost" onclick={() => (error = '')}>
        Dismiss
      </Button>
    </Layout>
  {:else if status}<Note live>{status}</Note>{/if}
{/snippet}
{#if visible}
  <AppShell
    name="PP Recommender"
    {rail}
    {backToToolbox}
    settings={{ current: section === 'settings', onclick: () => navigate('settings') }}
  >
    {#if section === 'settings'}
      <PageHeader title="Settings" /><GlobalSettings />
    {:else if section === 'pool'}
      <PageHeader title="Map pool" />
      {@render notices()}
      <Panel title="Installed difficulties" icon="HardDrive">
        <Note>
          {demo ? 'Fictional library' : modes[loadedMode]} · {local.filter((m) => m.clients.length)
            .length} installed · {libraryDate || 'Not checked'}
        </Note>
        <Note>
          Refresh pool checks a sample of up to 96 indexed charts and matching imported revisions.
          To update the index, refresh the library in Beatmap Explorer. Local rankings are
          unverified.
        </Note>
        <Layout kind="row">
          {@render refreshButton()}<Button href="#beatmap-explorer" variant="outline">
            Beatmap Explorer
          </Button>
        </Layout>
      </Panel>
      <Panel title="Community pool" icon="Layers">
        <Note>
          Choose a trusted PP pool JSON file for one mode. Import replaces the session pool after
          validation. Import a newer file to update community results.
        </Note>
        {#if activePool}<Note>
            {activePool.date} · {modes[activePool.mode]} · {activePool.players} players · {activePool
              .maps.length} difficulties
          </Note>{/if}
        <Layout kind="row">
          <FileButton label="Import pool" accept=".json" select={importFile} disabled={busy} />
          {#if pool}<Button
              variant="outline"
              disabled={busy}
              onclick={() => {
                pool = undefined;
                status = 'Community pool removed.';
              }}
            >
              Remove pool
            </Button>{/if}
          <Button variant="secondary" onclick={() => navigate('recommend')}>
            View recommendations
          </Button>
        </Layout>
      </Panel>
      <Panel title="Scoring and examples" icon="Calculator">
        <Note>
          Play PP uses stable scoring and the selected preset. The closest attainable accuracy is
          shown. Mods are estimates only. Your account PP gain depends on weighting.
        </Note>
        <Note>Use Nori or Rei to compare fictional top plays. Sample actions never open osu!.</Note>
        <Layout kind="row">
          {#if demo && !browser}<Button disabled={busy} onclick={leaveExample}>
              Leave sample
            </Button>{:else}<Button disabled={busy} variant="outline" onclick={example}>
              Load sample
            </Button>{/if}
        </Layout>
      </Panel>
    {:else}
      <PageHeader title="Recommendations">
        {#snippet actions()}<Layout kind="row">
            <LabelValue size="small" tone="muted">
              Map pool · {activePool?.date || libraryDate || 'Not loaded'}
            </LabelValue>{@render refreshButton()}
          </Layout>{/snippet}
      </PageHeader>
      <Layout kind="between">
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void lookup();
          }}
        >
          <Layout kind="stackable-field-action">
            <Layout kind="search">
              <Field
                bind:ref={input}
                label="Player"
                type="search"
                clearable
                bind:value={name}
                placeholder="Name or ID"
                disabled={busy}
              />
              <Select label="Game mode" bind:value={mode} options={modeOptions} disabled={busy} />
            </Layout>
            <Button type="submit" variant="outline" disabled={busy}>
              <Icon name="Search" />Look up
            </Button>
          </Layout>
        </form>
        <Layout kind="row">
          <Select label="Installation" options={scopes} bind:value={() => scope, changeScope} />
          <Button size="sm" variant="secondary" onclick={resetFilters}>Reset filters</Button>
        </Layout>
      </Layout>
      <Layout kind="between">
        <LabelValue size="small" tone="muted">
          {#if player}<strong>{player.name}</strong> · {modes[loadedMode]} · {player.plays.length} public
            top plays · {playerDate}{:else}Browsing {modes[loadedMode]} · Look up a player to personalize
            results.{/if}
        </LabelValue>
        {#if demo}<Layout kind="line">
            <LabelValue size="small" tone="muted">{sampleInfo}</LabelValue>{#if !browser}<Button
                variant="link"
                disabled={busy}
                size="sm"
                onclick={leaveExample}
              >
                Leave sample
              </Button>{/if}
          </Layout>{/if}
      </Layout>
      {@render notices()}
      {#if player && !player.plays.some((p) => p.pp !== null && p.pp > 0)}<Note live>
          No usable public PP scores. Showing the pool without personalization.
        </Note>{/if}
      {#if rows.length}
        <Results
          {rows}
          bind:selected
          bind:table
          bind:scenario
          {positions}
          open={(m) => action(m, false)}
          copy={(m) => action(m, true)}
          desktop={demo ? undefined : recommender}
          feedback={feedback?.target === current?.map.revision ? (feedback?.message ?? '') : ''}
          {busy}
        />
      {:else if scope === 'missing' && !busy}
        <StateView
          title={!activePool && !demo
            ? 'No community pool for this mode'
            : !libraryDate
              ? 'Library not checked'
              : 'No missing maps'}
          description={!activePool && !demo
            ? 'Import a community pool to find maps outside your library.'
            : !libraryDate
              ? 'Refresh the pool in Toolbox desktop to check these difficulties against your library.'
              : 'Every difficulty in this pool has an exact match in the checked library.'}
        >
          {#snippet action()}<Layout kind="row">
              {#if !activePool && !demo}
                <FileButton
                  label="Import pool"
                  accept=".json"
                  select={importFile}
                  disabled={busy}
                />
              {:else if !libraryDate && recommender}
                <Button onclick={() => refresh(loadedMode)}>Retry library check</Button>
              {/if}
              <Button variant="outline" onclick={resetFilters}>Show all maps</Button>
            </Layout>{/snippet}
        </StateView>
      {:else if scope !== 'all' && ranked.length && !busy}
        <StateView
          title={libraryDate ? 'No installed matches' : 'Library not checked'}
          description="Change the installation or show the full pool."
        >
          {#snippet action()}<Button onclick={resetFilters}>Show all maps</Button>{/snippet}
        </StateView>
      {:else if !busy}
        <StateView
          title="Find your next difficulty"
          description="Look up a player with your shared osu! connection, refresh the installed pool or import a community pool."
        >
          {#snippet action()}<Layout kind="row">
              <Button onclick={() => navigate('pool')}>Map pool</Button><Button
                variant="outline"
                onclick={() => navigate('settings')}
              >
                Connection settings
              </Button><Button variant="ghost" onclick={example}>Try sample</Button>
            </Layout>{/snippet}
        </StateView>
      {/if}
    {/if}
  </AppShell>
{/if}
