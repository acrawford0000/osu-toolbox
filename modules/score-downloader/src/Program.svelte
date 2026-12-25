<script lang="ts">
  import { tick, onDestroy } from 'svelte';
  import {
    AppShell,
    BeatmapStats,
    Modal,
    PageHeader,
    RailGroup,
    RailItem,
    Field,
    Select,
    Button,
    Layout,
    LabelValue,
    Note,
    SplitCollection,
    MediaRow,
    MediaCover,
    Panel,
    Pager,
    Checkbox,
    StateView,
    Icon,
  } from '@osu-toolbox/ui';
  import { playedDifficulty } from '@osu-toolbox/score-queries';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import {
    type PlayRating,
    type Category,
    type Downloader,
    type Score,
    type Page,
    accuracy,
    cover,
    mods,
    pp,
    message,
  } from './model';
  import { folders, type Source } from '@osu-toolbox/api-bridge/folders';
  import { Downloads } from './queue.svelte';

  let {
    visible = true,
    backToToolbox,
    downloader,
    watchReplay,
  }: {
    visible?: boolean;
    backToToolbox?: string;
    downloader?: Downloader;
    watchReplay: (id: string) => void;
  } = $props();
  const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'].map((label, i) => ({
    value: String(i),
    label,
  }));
  const categories = [
    ['best', 'Best 200'],
    ['pinned', 'Pinned'],
    ['firsts', '#1s'],
  ] as const;
  let screen = $state<'scores' | 'downloads' | 'settings'>('scores');
  let input = $state('');
  let mode = $state('0');
  let category = $state<Category>('best');
  let player = $state<Page['player']>();
  let searched = $state('');
  let scores = $state.raw<Score[]>([]);
  let selected = $state.raw<Record<string, Score>>({});
  let current = $state.raw<Score>();
  let page = $state(0);
  let loading = $state(false);
  let error = $state('');
  let offset = $state<number | null>(null);
  let generation = 0;
  let searchReady = Promise.resolve();
  let mapStatus = $state('');
  let rating = $state.raw<{ id: string; value: PlayRating }>();
  let focusId = '';
  let returnId = '';
  let listTop = 0;
  let queryInput = $state<HTMLInputElement | null>(null);
  const queue = new Downloads();
  const size = 25;
  const eligible = $derived(scores.filter((s) => s.hasReplay));
  const chosen = $derived(Object.values(selected));
  const busy = $derived(queue.running || queue.pending > 0);
  const shown = $derived(scores.slice(page * size, (page + 1) * size));
  const range = $derived(category === 'best' ? 'Best' : category === 'pinned' ? 'Pinned' : '#1s');
  const summary = $derived(
    queue.items.filter((i) => i.status === 'Saved').length +
      ' saved · ' +
      (queue.items.some((i) => i.status === 'Sent')
        ? queue.items.filter((i) => i.status === 'Sent').length + ' sent · '
        : '') +
      queue.failed +
      ' failed · ' +
      queue.pending +
      ' pending',
  );
  function toggle(score: Score, checked: boolean) {
    const next = { ...selected };
    if (checked) next[score.id] = score;
    else delete next[score.id];
    selected = next;
  }
  async function navigate(to: typeof screen) {
    screen = to;
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
  function stop() {
    generation++;
    loading = false;
  }
  onDestroy(() => {
    stop();
    queue.cancel();
  });
  async function load(name: string, retry = false) {
    if (!downloader || !name) return;
    const run = ++generation;
    if (!retry) {
      if (name.toLowerCase() !== searched.toLowerCase()) selected = {};
      searched = name;
      scores = [];
      current = undefined;
      player = undefined;
      page = 0;
      offset = 0;
    }
    const seen = new Set(scores.map((s) => s.id));
    loading = true;
    error = '';
    try {
      while (offset !== null) {
        const start: number = offset;
        await searchReady;
        if (run !== generation) return;
        const request = downloader.scores(name, Number(mode), category, start);
        searchReady = request.then(
          () => {},
          () => {},
        );
        const response: Page = await request;
        if (run !== generation) return;
        if (player && player.id !== response.player.id)
          throw Error('Player changed during lookup. Search again.');
        player = response.player;
        const extra = response.scores.filter((s) => {
          if (seen.has(s.id)) return false;
          seen.add(s.id);
          return true;
        });
        scores = [...scores, ...extra];
        current ??= scores[0];
        offset = response.nextOffset;
        if (offset !== null && (offset <= start || (!extra.length && start > 0)))
          throw Error('The score list stopped advancing. Look up the player again.');
      }
    } catch (e) {
      if (run === generation) error = message(e);
    } finally {
      if (run === generation) loading = false;
    }
  }
  function changeMode(value: string) {
    if (value === mode) return;
    mode = value;
    if (searched) void load(searched);
  }
  function changeList(value: Category) {
    if (category === value) return;
    category = value;
    if (searched) void load(searched);
  }
  async function inspect(score: Score) {
    current = score;
    focusId = 'inspect-' + score.id;
    await tick();
    document.getElementById('score-details')?.focus();
  }
  function watch(score: Score) {
    returnId = 'inspect-' + score.id;
    listTop = document.getElementById(returnId)?.closest('article')?.parentElement?.scrollTop ?? 0;
    watchReplay(score.id);
  }
  $effect(() => {
    if (!visible || screen !== 'scores') return;
    if (returnId) {
      const id = returnId;
      returnId = '';
      void tick().then(() => {
        const el = document.getElementById(id);
        const list = el?.closest('article')?.parentElement;
        if (list) list.scrollTop = listTop;
        el?.focus({ preventScroll: true });
      });
    } else if (!searched) void tick().then(() => queryInput?.focus());
  });
  $effect(() => {
    const selectedScore = current;
    const hash = selectedScore?.checksum;
    rating = undefined;
    if (!visible || !hash || !downloader) {
      mapStatus = 'Replay Viewer will check the map';
      return;
    }
    let active = true;
    mapStatus = 'Checking local beatmaps…';
    void downloader
      .map(hash, selectedScore.id)
      .then((local) => {
        if (!active) return;
        if (local?.rating) rating = { id: selectedScore.id, value: local.rating };
        mapStatus = local ? 'Beatmap installed' : 'Save & watch will look for the exact chart';
      })
      .catch(() => {
        if (active) mapStatus = 'Check map in Replay Viewer';
      });
    return () => {
      active = false;
    };
  });

  let pendingBatch = $state.raw<Score[]>([]);
  let destinations = $state.raw<Source[]>([]);
  let target = $state('');
  let choosing = $state(false);
  let loadingGames = $state(false);
  const stable = $derived(destinations.find((s) => s.kind === 'stable'));
  const lazer = $derived(destinations.find((s) => s.kind === 'lazer'));
  const both = $derived(stable && lazer);
  async function choose(batch: Score[], autoplay = false) {
    if (!folders || busy || loadingGames) return;
    const request = generation;
    loadingGames = true;
    try {
      destinations = (await folders.sources())
        .filter(
          (s) => s.available && (s.kind !== 'stable' || navigator.userAgent.includes('Windows')),
        )
        .filter(
          (s, i, list) => s.kind !== 'lazer' || i === list.findIndex((x) => x.kind === 'lazer'),
        );
      if (
        !visible ||
        screen !== 'scores' ||
        busy ||
        generation !== request ||
        (autoplay && current?.id !== batch[0]?.id)
      )
        return;
      if (!(target === 'both' && both) && !destinations.some((s) => s.id === target))
        target = both ? 'both' : (destinations[0]?.id ?? '');
      pendingBatch = batch;
      if (autoplay && target) install(true);
      else choosing = true;
    } catch {
      queue.error = 'Cannot read game installations. Check Settings.';
    } finally {
      loadingGames = false;
    }
  }
  function install(autoplay = false) {
    const dest = target === 'both' ? stable : destinations.find((s) => s.id === target);
    if (!dest || !downloader) return;
    choosing = false;
    const score = pendingBatch[0];
    void queue.start(
      downloader,
      pendingBatch,
      {
        name: target === 'both' ? 'stable + lazer' : dest.kind,
        token: dest.id,
        secondary: target === 'both' ? lazer?.id : undefined,
        game: true,
      },
      autoplay && score
        ? () => {
            if (visible && screen === 'scores' && current?.id === score.id) watch(score);
          }
        : undefined,
    );
  }
  async function download(batch: Score[]) {
    if (!downloader || busy) return;
    await queue.start(downloader, batch);
  }
  function keys(event: KeyboardEvent) {
    if (!visible || screen !== 'scores' || event.defaultPrevented) return;
    if (event.key === 'Escape' && focusId) document.getElementById(focusId)?.focus();
  }
</script>

<svelte:window onkeydown={keys} />
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="UserRound" current={screen === 'scores'} onclick={() => navigate('scores')}>
      Player scores
    </RailItem>
    <RailItem
      icon="Download"
      current={screen === 'downloads'}
      count={queue.items.length ? String(queue.items.length) : undefined}
      onclick={() => navigate('downloads')}
    >
      Downloads
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet stat(label: string, value: string)}
  <Layout kind="tight">
    <LabelValue size="large">{value}</LabelValue><LabelValue size="small" tone="muted">
      {label}
    </LabelValue>
  </Layout>
{/snippet}
{#snippet progress()}
  <Layout kind="between">
    <Note live>
      {summary}{queue.running
        ? queue.stopping
          ? ' · Stopping after this file'
          : queue.wait
            ? ' · Next request in ' + queue.wait + 's'
            : ' · Saving…'
        : ''}
    </Note>
    <Layout kind="actions">
      {#if queue.running}<Button
          variant="outline"
          disabled={queue.stopping}
          onclick={() => queue.cancel()}
        >
          Cancel
        </Button>
      {:else if downloader}
        {#if queue.pending}<Button onclick={() => downloader && queue.resume(downloader, false)}>
            Resume
          </Button>
          <Button
            variant="ghost"
            onclick={() => (queue.items = queue.items.filter((i) => i.status !== 'Pending'))}
          >
            Clear pending
          </Button>
        {:else if queue.failed}<Button onclick={() => downloader && queue.resume(downloader, true)}>
            Retry failed
          </Button>{/if}
      {/if}
      {#if screen !== 'downloads'}<Button variant="link" onclick={() => navigate('downloads')}>
          Show downloads
        </Button>{/if}
    </Layout>
  </Layout>
{/snippet}
{#if visible}
  <AppShell
    name="Score Downloader"
    {rail}
    {backToToolbox}
    settings={{ current: screen === 'settings', onclick: () => navigate('settings') }}
  >
    {#if screen === 'settings'}
      <PageHeader title="Settings" /><GlobalSettings />
    {:else if screen === 'downloads'}
      <PageHeader title="Downloads" />{#if queue.error}<Note live>{queue.error}</Note>{/if}
      {#if queue.items.length}
        <Panel title={'Save to ' + queue.folder?.name}>{@render progress()}</Panel>
        {#each queue.items as item (item.score.id)}
          <Layout kind="list-row">
            <strong>{item.score.title} · {item.score.version}</strong><LabelValue
              tone={item.status === 'Failed' ? 'negative' : 'normal'}
            >
              {item.status}
              {item.detail}
            </LabelValue>
          </Layout>
        {/each}
      {:else}<StateView
          title="No downloads yet"
          description="Choose a score or save a whole list from Player scores."
        >
          {#snippet action()}<Button onclick={() => navigate('scores')}>
              Find a player
            </Button>{/snippet}
        </StateView>{/if}
    {:else}
      <PageHeader title="Player scores" />
      <Modal
        title="Import replays"
        description={'Keep original player names on ' + pendingBatch.length + ' scores.'}
        bind:open={choosing}
      >
        <Layout kind="inset">
          {#if destinations.length}
            <Select
              label="Game installation"
              options={[
                ...(both
                  ? [{ label: 'Both games · ' + stable?.path + ' + lazer', value: 'both' }]
                  : []),
                ...destinations.map((s) => ({
                  label:
                    s.kind === 'lazer' ? 'lazer · configured launcher' : s.kind + ' · ' + s.path,
                  value: s.id,
                })),
              ]}
              bind:value={target}
            />
            <Note>
              {target === 'both' || destinations.find((s) => s.id === target)?.kind === 'stable'
                ? 'Close osu!stable. Toolbox backs up scores.db before importing compatible plays and their replays. Lazer-only files are skipped.'
                : 'The configured lazer launcher opens each recording. Lazer manages its own database. Check that the launcher uses this installation.'}
            </Note>
            <Note>
              Chart recovery excludes audio. Lazer needs the matching set installed. Score Explorer
              refreshes automatically.
            </Note>
            <Button onclick={() => install()}>Import {pendingBatch.length} into game</Button>
          {:else}<Note>Add a game folder in Settings first.</Note><Button
              onclick={() => {
                choosing = false;
                void navigate('settings');
              }}
            >
              Settings
            </Button>{/if}
          <Button
            variant="outline"
            onclick={() => {
              choosing = false;
              void download(pendingBatch);
            }}
          >
            Save as .osr files
          </Button>
        </Layout>
      </Modal>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void load(input.trim());
        }}
      >
        <Layout kind="field-action">
          <Layout kind="search">
            <Field
              label="Player name"
              compact
              type="search"
              placeholder="Enter an osu! username"
              clearable
              bind:value={input}
              bind:ref={queryInput}
            />
            <Select label="Game mode" compact options={modes} bind:value={() => mode, changeMode} />
          </Layout><Button type="submit" disabled={!input.trim() || !downloader}>Look up</Button>
        </Layout>
      </form>
      {#if queue.error}<Note live>{queue.error}</Note>{/if}
      {#if queue.items.length}{@render progress()}{/if}
      <Layout kind="between">
        <Layout kind="row">
          {#if player}<strong>{player.username}</strong>{/if}
          {#each categories as [value, label] (value)}
            <Button
              variant={category === value ? 'secondary' : 'ghost'}
              aria-pressed={category === value}
              onclick={() => changeList(value)}
            >
              {label}
            </Button>
          {/each}
        </Layout>
        {#if loading}<Button variant="outline" onclick={stop}>Stop lookup</Button>
        {:else if scores.length}
          <Layout kind="row">
            <Note>{scores.length - eligible.length} unavailable</Note>
            <Button
              variant="outline"
              disabled={busy || !eligible.length || offset !== null}
              onclick={() => choose(eligible)}
            >
              Download all ({eligible.length})
            </Button>
          </Layout>
        {/if}
      </Layout>
      {#if !downloader}
        <StateView
          title="Open Score Downloader on desktop"
          description="The desktop app uses your shared osu! connection to look up players and save replays."
        />
      {:else if error}
        <StateView
          kind="error"
          title={scores.length ? 'Only some scores loaded' : 'Could not load scores'}
          description={error}
        >
          {#snippet action()}<Layout kind="row">
              <Button onclick={() => load(searched, offset !== null)}>Retry</Button><Button
                variant="outline"
                onclick={() => navigate('settings')}
              >
                Settings
              </Button>
            </Layout>{/snippet}
        </StateView>
      {:else if loading}
        <Note live>Loading {range} for {searched}… {scores.length} scores</Note>
      {:else if offset !== null}<Button onclick={() => load(searched, true)}>Resume lookup</Button>
      {:else if !searched}
        <StateView
          title="Find a player"
          description="Browse up to 200 best scores, pinned plays or first places in any mode. Connect osu! once in Settings."
        >
          {#snippet action()}<Button variant="outline" onclick={() => navigate('settings')}>
              Connection settings
            </Button>{/snippet}
        </StateView>
      {:else if !scores.length}
        <StateView title="No scores here" description="Try a different mode or score list." />
      {/if}
      {#if scores.length}
        <SplitCollection
          inset
          label="Player results"
          sideLabel="Score details"
          resetKey={String(page) + searched + mode + category}
        >
          {#snippet heading()}<Note>{range} · {modes[Number(mode)]?.label}</Note>{/snippet}
          {#each shown as score, i (score.id)}
            <MediaRow
              compact
              selected={score.id === current?.id}
              src={cover(score)}
              heading={score.title}
              byline={score.artist + ' · ' + score.version}
              tag={score.hasReplay ? undefined : 'No replay'}
            >
              {#snippet leading()}<Checkbox
                  label={'#' + (page * size + i + 1)}
                  disabled={!score.hasReplay}
                  bind:checked={() => !!selected[score.id], (v) => toggle(score, v)}
                />{/snippet}
              {#snippet metrics()}<LabelValue size="small">{mods(score)}</LabelValue><LabelValue
                  size="small"
                >
                  {accuracy(score)}
                </LabelValue><LabelValue tone="accent">{pp(score)}</LabelValue>{/snippet}
              {#snippet actions()}<Button
                  variant="ghost"
                  size="sm"
                  id={'inspect-' + score.id}
                  aria-label={'Details for ' + score.title}
                  aria-pressed={score.id === current?.id}
                  onclick={() => inspect(score)}
                >
                  Details <Icon name="ChevronRight" />
                </Button>{/snippet}
            </MediaRow>
          {/each}
          {#snippet footer()}<Pager
              {size}
              {page}
              total={scores.length}
              noun="scores"
              change={async (n) => {
                page = n;
                current = scores[n * size];
                await tick();
              }}
            />{/snippet}
          {#snippet sideHeading()}<strong id="score-details" tabindex="-1">
              Score details
            </strong>{/snippet}
          {#snippet side()}
            {#if current}
              {@const score = current}
              {@const played = rating?.id === score.id ? rating.value : undefined}
              <MediaCover
                size="hero"
                src={cover(score)}
                heading={score.title}
                byline={score.artist}
                detail={score.version}
                rating={played?.stars.toFixed(2) ??
                  (score.stars != null ? 'Base ' + score.stars.toFixed(2) : undefined)}
                tag={score.rank}
              />
              <Layout kind="item">
                <Layout kind="small-grid">
                  {@render stat('Performance', pp(score))}{@render stat(
                    'Accuracy',
                    accuracy(score),
                  )}
                  {@render stat('Max combo', score.combo + '×')}{@render stat('Mods', mods(score))}
                  {@render stat('Score', score.score.toLocaleString())}{@render stat(
                    'Misses',
                    score.misses?.toString() ?? '—',
                  )}
                </Layout>
                {#if played}
                  <BeatmapStats
                    compact={{
                      ...played.base,
                      bpmMin: null,
                      bpmMax: null,
                      ssPp: null,
                      stars: null,
                    }}
                    adjust={(base) => playedDifficulty(base, played)}
                  />
                {/if}
                <Note>{new Date(score.endedAt).toLocaleString()}</Note>
                <LabelValue tone={score.hasReplay ? 'positive' : 'muted'}>
                  {score.hasReplay ? 'Replay available' : 'No replay available'}
                </LabelValue>
                <Note live>{mapStatus}</Note>
                <Button
                  disabled={!score.hasReplay || busy || loadingGames}
                  onclick={() => choose([score], true)}
                >
                  <Icon name="CirclePlay" />Save &amp; watch
                </Button>
                {#if queue.folder?.game && queue.items.length === 1 && queue.items[0]?.score.id === score.id && queue.items[0]?.detail}<Note
                    live
                  >
                    {queue.items[0]?.detail}
                  </Note>{/if}
                <Button
                  variant="outline"
                  disabled={!score.hasReplay || busy}
                  onclick={() => choose([score])}
                >
                  Import into game
                </Button>
                <Layout kind="row">
                  <Button
                    variant="outline"
                    disabled={!score.hasReplay || busy}
                    onclick={() => download([score])}
                  >
                    Save .osr
                  </Button>
                  <Button
                    variant="outline"
                    disabled={!score.hasReplay}
                    onclick={() => watch(score)}
                  >
                    <Icon name="CirclePlay" />View replay
                  </Button>
                </Layout>
              </Layout>
            {/if}
          {/snippet}
        </SplitCollection>
      {/if}
      {#if scores.length || chosen.length}
        <Layout kind="strip">
          <strong>{chosen.length} selected</strong>
          <Note>Import into a game or save as files</Note>
          <Button variant="ghost" disabled={!chosen.length} onclick={() => (selected = {})}>
            Clear selection
          </Button>
          <Button disabled={!chosen.length || busy} onclick={() => choose(chosen)}>
            <Icon name="Download" />Download selected ({chosen.length})
          </Button>
        </Layout>
      {/if}
    {/if}
  </AppShell>
{/if}
