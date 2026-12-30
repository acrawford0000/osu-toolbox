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
    screenHistory,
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
  import { difficulty } from './model';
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
  let screen = $state<'scores' | 'beatmaps' | 'downloads' | 'settings'>('scores');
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
  const positions = { main: 0, side: 0 };
  let board = $state(false);
  const browsing = $derived(screen === 'scores' || screen === 'beatmaps');
  function snapshot() {
    return {
      input,
      mode,
      player,
      searched,
      scores,
      selected,
      current,
      page,
      error,
      offset,
      scroll: { ...positions },
    };
  }
  let other = snapshot();
  function switchPage(to: typeof screen) {
    if ((to === 'scores' || to === 'beatmaps') && board !== (to === 'beatmaps')) {
      stop();
      const saved = snapshot();
      ({ input, mode, player, searched, scores, selected, current, page, error, offset } = other);
      Object.assign(positions, other.scroll);
      other = saved;
      board = to === 'beatmaps';
      focusId = returnId = '';
    }
    screen = to;
  }
  const pop = screenHistory({
    active: () => visible,
    read: () => ({ page: screen }),
    restore: (entry) => switchPage(entry.page),
  });
  let queryInput = $state<HTMLInputElement | null>(null);
  const queue = new Downloads();
  const size = 25;
  const eligible = $derived(scores.filter((s) => s.hasReplay));
  const chosen = $derived(Object.values(selected));
  const busy = $derived(queue.running || queue.pending > 0);
  const shown = $derived(scores.slice(page * size, (page + 1) * size));
  const range = $derived(
    board
      ? 'Global leaderboard'
      : category === 'best'
        ? 'Best'
        : category === 'pinned'
          ? 'Pinned'
          : '#1s',
  );
  const summary = $derived(
    queue.items.filter((i) => i.status === 'Saved').length +
      ' saved · ' +
      (queue.items.some((i) => i.status === 'Sent')
        ? queue.items.filter((i) => i.status === 'Sent').length + ' sent · '
        : '') +
      (queue.partial ? queue.partial + ' partial · ' : '') +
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
    switchPage(to);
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
      if (board || name.toLowerCase() !== searched.toLowerCase()) selected = {};
      positions.main = positions.side = 0;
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
        if (board) {
          const { id } = difficulty(name);
          const boardRequest = downloader.leaderboard(id, Number(mode));
          searchReady = boardRequest.then(
            () => {},
            () => {},
          );
          const rows = await boardRequest;
          if (run !== generation) return;
          scores = rows;
          current = rows[0];
          offset = null;
          break;
        }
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
  function lookup() {
    if (board) {
      try {
        const parsed = difficulty(input);
        mode = parsed.mode ?? mode;
        void load(String(parsed.id));
      } catch (e) {
        stop();
        searched = '';
        current = undefined;
        selected = {};
        scores = [];
        error = message(e);
        offset = null;
      }
    } else void load(input.trim());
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
    positions.side = 0;
    current = score;
    focusId = 'inspect-' + score.id;
    await tick();
    document.getElementById('score-details')?.focus();
  }
  function watch(score: Score) {
    returnId = 'inspect-' + score.id;
    watchReplay(score.id);
  }
  $effect(() => {
    if (!visible || !browsing) return;
    if (returnId) {
      const id = returnId;
      returnId = '';
      requestAnimationFrame(() => {
        if (visible && browsing) document.getElementById(id)?.focus({ preventScroll: true });
      });
    } else if (!searched) void tick().then(() => queryInput?.focus());
  });
  $effect(() => {
    const selectedScore = current;
    const hash = selectedScore?.checksum;
    if (queue.folder?.game && queue.running) {
      mapStatus = 'Checking map after import';
      return;
    }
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
        mapStatus = local
          ? 'Beatmap available in Toolbox'
          : 'Save & watch will look for the exact chart';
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
  let autoplayRequested = $state(false);
  let opener: HTMLElement | null = null;
  let choosing = $state(false);
  let loadingGames = $state(false);
  const stable = $derived(destinations.find((s) => s.kind === 'stable'));
  const lazer = $derived(destinations.find((s) => s.kind === 'lazer'));
  const both = $derived(stable?.available && lazer?.available);
  const selectedStable = $derived(target === 'both' || target === stable?.id);
  const selectedLazer = $derived(target === 'both' || target === lazer?.id);
  async function choose(batch: Score[], autoplay = false) {
    if (!folders || busy || loadingGames) return;
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const request = generation;
    loadingGames = true;
    try {
      const sources = (await folders.sources()).filter((s) => s.scoreDestination !== false);
      // Preserve registry order, including an offline first database. Never
      // silently switch writes to an archive when the main drive is missing.
      destinations = sources.filter(
        (s, i) =>
          (s.kind === 'lazer' || navigator.userAgent.includes('Windows')) &&
          i === sources.findIndex((item) => item.kind === s.kind),
      );
      if (
        !visible ||
        !browsing ||
        busy ||
        generation !== request ||
        (autoplay && current?.id !== batch[0]?.id)
      )
        return;
      target = stable?.available ? stable.id : lazer?.available ? lazer.id : '';
      pendingBatch = batch;
      autoplayRequested = autoplay;
      if (sources.length !== 1) choosing = true;
      else if (target) install(autoplay);
      else
        queue.error = destinations.length
          ? 'Your game installation is unavailable. Reconnect the drive or check Settings.'
          : 'Importing into stable requires Windows.';
    } catch {
      queue.error = 'Cannot read game installations. Check Settings.';
    } finally {
      loadingGames = false;
    }
  }
  function install(autoplay = false) {
    const dest = target === 'both' ? stable : destinations.find((s) => s.id === target);
    if (!dest?.available || !downloader || (target === 'both' && !both)) return;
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
            if (visible && browsing && current?.id === score.id) watch(score);
          }
        : undefined,
    );
  }
  async function download(batch: Score[]) {
    if (!downloader || busy) return;
    await queue.start(downloader, batch);
  }
  function keys(event: KeyboardEvent) {
    if (!visible || !browsing || event.defaultPrevented) return;
    if (event.key === 'Escape' && focusId) document.getElementById(focusId)?.focus();
  }
</script>

<svelte:window onpopstate={pop} onkeydown={keys} />
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="UserRound" current={screen === 'scores'} onclick={() => navigate('scores')}>
      Player scores
    </RailItem>
    <RailItem icon="Map" current={screen === 'beatmaps'} onclick={() => navigate('beatmaps')}>
      Beatmaps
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
          ? ' · Finishing active transfers and imports'
          : queue.wait
            ? ' · Next request in ' + queue.wait + 's'
            : ' · ' + queue.active.length + ' active'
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
        {:else if queue.retryable}<Button
            onclick={() => downloader && queue.resume(downloader, true)}
          >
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
        <Panel title={'Save to ' + queue.folder?.name}>
          {@render progress()}
          <Note>
            Up to 3 downloads at once · 10 replay requests per minute. Game installs run one at a
            time.
          </Note>
        </Panel>
        {#each queue.items as item (item.score.id)}
          <Layout kind="list-row">
            <strong>
              {item.score.username ? item.score.username + ' · ' : ''}{item.score.title} · {item
                .score.version}
            </strong><LabelValue
              tone={item.status === 'Failed' || item.status === 'Partial' ? 'negative' : 'normal'}
            >
              {item.status}
              {item.detail}
            </LabelValue>
          </Layout>
        {/each}
      {:else}<StateView
          title="No downloads yet"
          description="Choose scores from Player scores or Beatmaps."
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
        returnFocus={() => opener}
      >
        <Layout kind="inset">
          {#if stable && !stable.available}
            <Note>
              Your first stable installation is unavailable. Reconnect {stable.path} or check Settings.
              Other stable databases will be left alone.
            </Note>
          {/if}
          {#if stable?.available || lazer?.available}
            <Select
              label="Game installation"
              options={[
                ...(stable?.available ? [{ label: 'osu!stable', value: stable.id }] : []),
                ...(lazer?.available ? [{ label: 'osu!lazer', value: lazer.id }] : []),
                ...(both ? [{ label: 'Both games', value: 'both' }] : []),
              ]}
              bind:value={target}
            />
            {#if selectedStable && stable}
              <Note>Stable · {stable.path}{stable.path.includes('\\') ? '\\' : '/'}scores.db</Note>
              <Note>
                Close osu!stable first. Toolbox backs up scores.db. Lazer-only replays cannot be
                added to stable.
              </Note>
            {/if}
            {#if selectedLazer && lazer}
              <Note>Lazer · {lazer.path}</Note>
              <Note>
                Use the launcher for this installation. Toolbox waits for lazer to confirm the map
                before sending the replay.
              </Note>
            {/if}
            <Note>Missing mapsets download first. Score Explorer refreshes after import.</Note>
            <Button onclick={() => install(autoplayRequested)}>
              Import {pendingBatch.length} into game
            </Button>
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
          lookup();
        }}
      >
        <Layout kind="field-action">
          <Layout kind="search">
            <Field
              label={board ? 'Beatmap ID or link' : 'Player name'}
              compact
              type="search"
              placeholder={board ? 'Difficulty ID or osu! beatmap URL' : 'Enter an osu! username'}
              clearable
              bind:value={input}
              bind:ref={queryInput}
            />
            <Select label="Game mode" compact options={modes} bind:value={() => mode, changeMode} />
          </Layout><Button type="submit" disabled={!input.trim() || !downloader}>
            {board ? 'Load leaderboard' : 'Look up'}
          </Button>
        </Layout>
      </form>
      {#if queue.error}<Note live>{queue.error}</Note>{/if}
      {#if queue.items.length}
        {@render progress()}
        {#each queue.active.filter((i) => i.score.id !== current?.id && i.detail
              .toLowerCase()
              .includes('map')) as item (item.score.id)}
          <Note live>{item.score.title} · {item.detail}</Note>
        {/each}
        {#if queue.items.length > 1 && queue.issue}
          <Note live>
            {queue.issue.score.title} · {queue.issue.detail} Open Downloads for individual results.
          </Note>
        {/if}
      {/if}
      <Layout kind="between">
        <Layout kind="row">
          {#if board}
            <strong>
              Global leaderboard{scores.length ? ' · ' + scores.length + ' scores' : ''}
            </strong>
          {:else}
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
          {/if}
        </Layout>
        {#if loading}<Button variant="outline" onclick={stop}>Stop lookup</Button>
        {:else if scores.length}
          <Layout kind="row">
            <Note>{scores.length - eligible.length} unavailable</Note>
            <Button
              variant="ghost"
              disabled={busy || (!chosen.length && (!eligible.length || offset !== null))}
              onclick={() => download(chosen.length ? chosen : eligible)}
            >
              {chosen.length ? 'Export selected .osr' : 'Export all .osr'}
            </Button>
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
              <Button onclick={() => (board ? lookup() : load(searched, offset !== null))}>
                Retry
              </Button><Button variant="outline" onclick={() => navigate('settings')}>
                Settings
              </Button>
            </Layout>{/snippet}
        </StateView>
      {:else if loading}
        <Note live>Loading {range} for {searched}… {scores.length} scores</Note>
      {:else if offset !== null}<Button onclick={() => load(searched, true)}>Resume lookup</Button>
      {:else if !searched}
        <StateView
          title={board ? 'Find a beatmap' : 'Find a player'}
          description={board
            ? 'Enter a difficulty ID or paste its osu! link to browse up to 100 global scores. Choose a mode for converts.'
            : 'Browse up to 200 best scores, pinned plays or first places in any mode. Connect osu! once in Settings.'}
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
          {positions}
          label={board ? 'Leaderboard results' : 'Player results'}
          sideLabel="Score details"
          resetKey={String(page) + searched + mode + category}
        >
          {#snippet heading()}<Note>{range} · {modes[Number(mode)]?.label}</Note>{/snippet}
          {#each shown as score, i (score.id)}
            <MediaRow
              compact
              selected={score.id === current?.id}
              src={cover(score)}
              heading={score.username ?? score.title}
              byline={board
                ? score.score.toLocaleString() + ' · ' + score.combo + '×'
                : score.artist + ' · ' + score.version}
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
                  aria-label={'Details for ' + (score.username ?? score.title)}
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
                positions.main = positions.side = 0;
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
                byline={score.username ? score.username + ' · ' + score.artist : score.artist}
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
                {@const transfer = queue.active.find((item) => item.score.id === score.id)}
                <Note live>{transfer?.detail || mapStatus}</Note>
                {#if !board}
                  <Button
                    variant="outline"
                    onclick={() => {
                      const ruleset = mode;
                      void navigate('beatmaps');
                      mode = ruleset;
                      input = String(score.beatmapId);
                      lookup();
                    }}
                  >
                    View leaderboard
                  </Button>
                {/if}
                <Button
                  disabled={!score.hasReplay || busy || loadingGames}
                  onclick={() => choose([score], true)}
                >
                  <Icon name="CirclePlay" />Save &amp; watch
                </Button>
                {#if queue.folder?.game && !transfer && queue.items.length === 1 && queue.items[0]?.score.id === score.id && queue.items[0]?.detail}<Note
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
