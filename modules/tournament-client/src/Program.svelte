<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    AppShell,
    Scoreboard,
    LabelValue,
    PageHeader,
    RailGroup,
    RailItem,
    Button,
    Dialog,
    Modal,
    Field,
    Select,
    Layout,
    Panel,
    Note,
    Badge,
    Table,
    Icon,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';

  import {
    blank,
    fresh,
    key,
    layouts,
    formats,
    restore,
    resultReport,
    series,
    snapshot,
    validNames,
    winner,
    score,
    type Pair,
    type Side,
    type Round,
  } from './match';
  import { connect } from './link';
  import { isTauri } from '@tauri-apps/api/core';
  import SharePlay from './SharePlay.svelte';
  import PoolTools from './PoolTools.svelte';
  import type { MapCard } from './studio';
  let preparation = $state<{ pool: MapCard[] }>({ pool: [] });
  import Lobby from './Lobby.svelte';
  import Gameplay from './Gameplay.svelte';
  let {
    viewer,
    visible = true,
    backToToolbox,
    popout,
  }: {
    viewer: import('@osu-toolbox/module-replay-viewer/spectator').Viewer;
    visible?: boolean;
    backToToolbox?: string;
    popout?: (id: string, session: string) => Promise<void>;
  } = $props();
  let sharing = $state(false);
  $effect(() => {
    if (!visible) sharing = false;
    if (settings) untrack(() => gameplay?.releaseWindows());
  });
  async function toggleSharing() {
    sharing = !sharing;
    if (!sharing) return;
    await tick();
    const main = document.getElementById('main');
    (
      main?.querySelector<HTMLInputElement>('[role="group"][aria-label="Operator link"] input') ??
      main
    )?.focus();
    window.scrollTo(0, 0);
  }
  let help = $state(false);
  let lobby = $state<Lobby>();
  async function importRoster(roster: Pair<string[]>, teams: Pair<string>, room: number) {
    if (
      damaged ||
      (board && !roster.flat().some((name) => name.trim())) ||
      roster.some((side) => side.length > 16)
    )
      return false;
    if (!board) {
      if (!validNames(match.names)) match.names = validNames(teams) ? teams : ['Left', 'Right'];
      start();
      await tick();
    }
    return gameplay?.lineup(roster, room) ?? false;
  }
  let gameplay = $state<Gameplay>();
  let settings = $state(false);
  const pop = screenHistory({
    active: () => visible,
    read: () => ({ page: settings ? 'settings' : 'match' }),
    restore: (s) => (settings = s.page === 'settings'),
  });
  async function navigate(next: boolean) {
    settings = next;
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
  const sessions = new WeakMap<
    object,
    import('./profiles').Profile & { expectedRoom: number; flip: boolean }
  >();
  let match = $state(fresh());
  let damaged = $state(false);
  let unsaved = $state(false);
  let ready = $state(false);
  let notice = $state('');
  let connection = $state('Closed');
  let link = $state.raw<ReturnType<typeof connect>>();
  let outputError = $state('');
  let first = $state<HTMLInputElement | null>(null);
  let heading = $state<HTMLHeadingElement>();
  let editing = $state(false);
  let edit = $state(blank());
  let index = $state(0);
  let trigger: HTMLElement | null = null;
  let renaming = $state(false);
  let names = $state<Pair<string>>(['', '']);
  let width = $state(0);
  const order = $derived<Pair<Side>>(match.swapped ? [1, 0] : [0, 1]);
  const result = $derived(series(match));
  const board = $derived(snapshot(match));
  const finished = $derived(result.champion !== null);
  const locked = $derived(finished || match.paused);
  const dirty = $derived(match.draft.title || match.draft.scores.some(Boolean));
  const layoutOptions = layouts.map((label) => ({ label, value: label }));
  let leftTeam = $state<HTMLInputElement | null>(null);
  let divergent = $state(false);
  let reportUrl = $state('');
  $effect(() => {
    if (!visible || settings || damaged || !match.started || !match.rounds.length) {
      reportUrl = '';
      return;
    }
    const json = JSON.stringify(resultReport(match, result, order), null, 2);
    const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    reportUrl = url;
    return () => URL.revokeObjectURL(url);
  });
  let lastSaved: string | null = null;
  const initial = JSON.stringify(fresh());
  function load() {
    try {
      const raw = localStorage.getItem(key);
      lastSaved = raw;
      match = raw === null ? fresh() : restore(raw);
      damaged = false;
      notice = '';
      divergent = false;
      unsaved = false;
    } catch {
      damaged = true;
    }
  }
  function replaceSaved() {
    try {
      lastSaved = localStorage.getItem(key);
      save();
    } catch {
      unsaved = true;
    }
  }
  function save() {
    try {
      if (
        match.names.some((n) => n.length > 128) ||
        match.draft.title.length > 128 ||
        match.draft.scores.some((n) => n.length > 128)
      )
        throw Error();
      const data = JSON.stringify(match);
      if (data !== (lastSaved ?? initial)) {
        if (localStorage.getItem(key) !== lastSaved) {
          divergent = true;
          return;
        }
        localStorage.setItem(key, data);
        lastSaved = data;
      }
      divergent = false;
      unsaved = false;
    } catch {
      unsaved = true;
    }
  }
  onMount(() => {
    load();
    function changed(event: StorageEvent) {
      if (event.key === key && event.newValue !== lastSaved) divergent = true;
    }
    window.addEventListener('storage', changed);
    ready = true;
    try {
      link = connect((s) => {
        connection = s;
        if (s === 'Connected') outputError = '';
        if (s === 'Disconnected')
          outputError = 'Scoreboard disconnected. Open the scoreboard again to reconnect.';
      });
    } catch {
      outputError = 'This window does not support a linked scoreboard.';
    }
    return () => {
      link?.close();
      window.removeEventListener('storage', changed);
    };
  });
  $effect(() => {
    if (ready && !damaged) save();
  });
  $effect(() => {
    link?.publish(board);
  });
  async function show() {
    if (!link || !popout) return;
    outputError = '';
    try {
      await popout('scoreboard', link.id);
      if (connection !== 'Connected') link.opening();
    } catch {
      outputError = 'Could not open the scoreboard. Check window permissions and try again.';
    }
  }
  async function closeBoard() {
    if (!link || !viewer.closePopout) return;
    try {
      await viewer.closePopout('scoreboard', link.id);
      connection = 'Closed';
      outputError = '';
    } catch {
      outputError = 'Could not close the scoreboard. Try closing the output window directly.';
    }
  }
  function reset() {
    preparation = { pool: [] };
    match = fresh(match.layout);
    damaged = false;
    notice = '';
    save();
    void tick().then(() => leftTeam?.focus());
  }
  async function focusEntry() {
    await tick();
    if (finished) heading?.focus();
    else first?.focus();
  }
  function start() {
    if (!validNames(match.names)) return;
    match.names = [match.names[0].trim(), match.names[1].trim()];
    match.started = true;
    void focusEntry();
  }
  function valid(r: Round) {
    return r.title.length <= 128 && r.scores.every(score);
  }
  function projection(r: Round) {
    const side = winner(r);
    return side === null ? 'Draft tie · replay this map' : 'Draft winner · ' + match.names[side];
  }
  function announce(action: string) {
    notice =
      action +
      ' · ' +
      match.names[0] +
      ' ' +
      result.points[0] +
      ' – ' +
      result.points[1] +
      ' ' +
      match.names[1];
  }
  function record() {
    if (locked || !valid(match.draft)) return;
    const row = match.draft;
    match.rounds.push(row);
    const side = winner(row);
    match.draft = blank(side === null ? row.title : '');
    announce(side === null ? 'Tie recorded. Replay this map' : 'Map recorded');
    void focusEntry();
  }
  function undo() {
    if (!match.rounds.length || match.paused) return;
    match.draft = match.rounds.pop()!;
    announce('Last result removed');
    void focusEntry();
  }
  function correct(i: number, button: HTMLElement) {
    trigger = button;
    index = i;
    edit = $state.snapshot(match.rounds[i]!);
    editing = true;
  }
  const conflict = $derived.by(() => {
    if (!editing || !valid(edit)) return false;
    try {
      const updated = series({
        ...match,
        rounds: match.rounds.map((r, i) => (i === index ? edit : r)),
      });
      return !!dirty && updated.champion !== null && !finished;
    } catch {
      return true;
    }
  });
  function apply() {
    if (conflict || !valid(edit)) return;
    match.rounds[index] = edit;
    editing = false;
    announce('Result corrected');
  }
</script>

<svelte:window onpopstate={pop} bind:innerWidth={width} />
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="Trophy" current={!settings} onclick={() => navigate(false)}>Match</RailItem>
    {#if board}
      <RailItem
        icon="Users"
        onclick={async () => {
          if (settings) await navigate(false);
          await gameplay?.openScene(true);
        }}
      >
        Teams
      </RailItem>
      <RailItem
        icon="Music"
        onclick={async () => {
          if (settings) await navigate(false);
          await gameplay?.openScene();
        }}
      >
        Mappool
      </RailItem>{/if}
    <RailItem
      icon="Users"
      onclick={async () => {
        if (settings) await navigate(false);
        await lobby?.open();
      }}
    >
      Lobby
    </RailItem>
    <RailItem icon="BookOpen" onclick={() => (help = true)}>How to use</RailItem>
  </RailGroup>
{/snippet}
{#snippet fields(row: Round, disabled: boolean)}
  <Field
    label="Beatmap (optional)"
    bind:value={row.title}
    {disabled}
    error={row.title.length > 128 ? 'Use up to 128 characters.' : undefined}
  />
  <Layout kind="duo">
    {#each order as id, i (id)}
      <div>
        {#if i === 0 && !editing}
          <Field
            label={match.names[id] + ' total'}
            bind:value={row.scores[id]}
            bind:ref={first}
            {disabled}
            error={row.scores[id] && !score(row.scores[id]) ? 'Enter 1–12 digits.' : undefined}
          />
        {:else}
          <Field
            label={match.names[id] + ' total'}
            bind:value={row.scores[id]}
            {disabled}
            error={row.scores[id] && !score(row.scores[id]) ? 'Enter 1–12 digits.' : undefined}
          />
        {/if}
      </div>
    {/each}
  </Layout>
{/snippet}
{#snippet teamFields(pair: Pair<string>)}
  <Layout kind="duo">
    <Field bind:ref={leftTeam} label="Left team" bind:value={pair[0]} />
    <Field label="Right team" bind:value={pair[1]} />
  </Layout>
  {#if !validNames(pair)}<Note>Enter two different names, up to 40 characters each.</Note>{/if}
{/snippet}
{#if visible}
  <AppShell
    name="Tournament Client"
    {rail}
    {backToToolbox}
    settings={{ current: settings, onclick: () => navigate(true) }}
  >
    <Modal bind:open={help} title="How to use" description="Run a match from setup to broadcast.">
      <Layout kind="inset">
        <LabelValue>1 · Set up the match</LabelValue>
        <p>
          Enter both team names and the best-of, then start the match. Open the borderless
          scoreboard or start the local OBS browser source. Set OBS to 1920 × 1080.
        </p>
        <LabelValue>2 · Open Lobby</LabelValue>
        <p>
          Paste a match or room link. Only the broadcaster runs Toolbox. For stable, the creator
          adds your account with !mp addref Your_Name. Send commands in the game or your own IRC
          client. Check the slots against !mp settings.
        </p>
        <p>
          For lazer, the tournament room host must add your OAuth client owner. Connect as referee
          here first, then join in lazer and choose Spectate. Keep this app open. Leaving can
          disconnect the game spectator. Spectating alone needs no Toolbox credentials.
        </p>
        <LabelValue>Choose the official spectator</LabelValue>
        <p>
          In stable, open osu!tourney and arrange the spectator slots. In lazer, spectate the
          multiplayer room. Set your skin in the game. Under Gameplay, choose Set up capture. Share
          a single spectator window, or select Player windows and assign each side. Everything
          inside a shared window is visible.
        </p>
        <LabelValue>3 · Prepare the broadcast</LabelValue>
        <p>
          Manage mappool before starting, or choose Mappool during the series. Paste difficulty
          links, save the round and check maps against an installation. Use Export for a player ZIP
          or collection and Host setup for the separate stable client. A lobby map selection only
          prepares the command.
        </p>
        <p>
          Choose a layout group and players per side. Each format keeps its own layout. Use Teams
          for seeds and names. Add artwork, motion or song details under Controls. Edit layout lets
          you drag and resize layers. Save layout stores layouts, artwork, manual names and the pool
          locally. Audio and window permissions stay in this session.
        </p>
        <LabelValue>4 · Check the scores</LabelValue>
        <p>
          Under Scores enter combined totals, or run tosu locally and connect to its V2 feed.
          Confirm red and blue assignments, player names and PP. Show chat only with permission. If
          the feed stops, reconnect and check the preview again.
        </p>
        <LabelValue>5 · Go on air</LabelValue>
        <p>
          Choose a scene, then show it. Manage scenes adds title screens for breaks or duplicates a
          layout. Under Branding or Gradients, customize one scene or edit the shared look. Update
          output applies preview edits. Hide chat now and On-air layers act immediately across
          scenes. Restore chat before allowing live messages again. Capture app audio in OBS once.
          Show scoreboard hides the video. Stop capture releases shared windows. Use Record result
          only for a counted game. A tie replays the map. Choose Post-game to review the last
          recorded scores and series points. Check them again after corrections before showing the
          scene.
        </p>
      </Layout>
    </Modal>
    {#if sharing}
      <Panel title="Share play" compact><SharePlay /></Panel>
    {/if}
    {#if settings}
      <PageHeader title="Settings" /><GlobalSettings />
    {/if}
    <div hidden={settings}>
      <Layout kind="stack">
        <PageHeader
          title={board ? 'Match' : 'Match setup'}
          description={board ? undefined : 'Connect a lobby or start a local series manually.'}
        >
          {#snippet actions()}
            {#if board}
              <Layout kind="row">
                <Button
                  variant="secondary"
                  onclick={(event) => {
                    trigger = event.currentTarget;
                    names = [match.names[order[0]], match.names[order[1]]];
                    renaming = true;
                  }}
                >
                  Edit teams
                </Button>
                <Dialog
                  trigger="New match"
                  title="Clear this match?"
                  description="Remove all results and draft scores from this device and the linked scoreboard. Keep the layout. Disconnect the current referee session and clear lobby drafts."
                  destructive
                  confirm="Clear match"
                  onconfirm={reset}
                />
                <Button variant="outline" onclick={show} disabled={!link || !popout}>
                  <Icon name="Monitor" />Open scoreboard
                </Button>
                {#if connection === 'Connected' && isTauri() && viewer.closePopout}
                  <Button variant="ghost" onclick={closeBoard}>Close scoreboard</Button>
                {/if}
              </Layout>
            {/if}
          {/snippet}
        </PageHeader>
        {#if divergent}
          <Layout kind="row">
            <span role="alert">Another window changed this match. This window is not saving.</span>
            <Dialog
              trigger="Load saved match"
              title="Replace this window’s match?"
              description="Disconnect the current lobby, discard changes in this window and load the latest local save."
              confirm="Load match"
              onconfirm={load}
            />
            <Dialog
              trigger="Keep this match"
              title="Replace the other save?"
              description="Overwrite the local save with this window’s match."
              destructive
              confirm="Replace save"
              onconfirm={replaceSaved}
            />
          </Layout>
        {/if}
        {#if unsaved}<Layout kind="row">
            <span role="alert">Unsaved changes. Check input lengths and local storage.</span><Button
              variant="outline"
              onclick={save}
            >
              Retry
            </Button>
          </Layout>{/if}
        {#if !damaged}
          {#key match}<Lobby
              bind:this={lobby}
              {viewer}
              feedMap={(room) => gameplay?.roomRevision(room)}
              onstage={(media) => void gameplay?.stageSong(media)}
              pool={gameplay?.poolCards() ?? preparation.pool}
              started={!!board}
              onapply={importRoster}
              onshare={toggleSharing}
              {sharing}
            />{/key}
        {/if}
        {#if damaged}
          <Panel title="Could not restore the match">
            <Note>The saved match is unreadable or local storage is unavailable.</Note>
            <Dialog
              trigger="Start fresh"
              title="Discard saved match?"
              description="This replaces any unreadable match on this device."
              confirm="Discard and continue"
              destructive
              onconfirm={reset}
            />
          </Panel>
        {:else if !board}
          <Panel title="Teams and format" icon="Trophy">
            {@render teamFields(match.names)}
            <Layout kind="row">
              <PoolTools studio={preparation} /><Note>
                {preparation.pool.length} maps · Prepare before starting the series.
              </Note>
            </Layout>
            <Select
              label="Series"
              bind:value={match.best}
              options={formats.map((value) => ({
                value,
                label: 'Best of ' + value + ' · First to ' + (Number(value) + 1) / 2,
              }))}
            />
            <Layout kind="between">
              <Note>Higher totals win a map. Ties replay without a point.</Note><Button
                disabled={!validNames(match.names)}
                onclick={start}
              >
                Start match
              </Button>
            </Layout>
          </Panel>
        {:else}
          {#if outputError}<p role="alert">{outputError}</p>{/if}
          <section aria-label="Series">
            <Layout kind="review">
              <Badge variant={match.paused ? 'warning' : 'success'}>
                {finished ? 'Final' : board.phase}
              </Badge>
              {#each board.teams as team, i (team.id)}
                {#if i === 1}<Note>Best of {board.best} · First to {board.target}</Note>{/if}
                <Layout kind="row">
                  {#if i === 0}<LabelValue size="large">{team.name}</LabelValue>{/if}
                  <LabelValue size="headline" tone="accent">{team.points}</LabelValue>
                  {#if i === 1}<LabelValue size="large">{team.name}</LabelValue>{/if}
                </Layout>
              {/each}
              <Layout kind="row">
                {#if !finished}<Button
                    variant="outline"
                    onclick={() => {
                      match.paused = !match.paused;
                      if (!match.paused) void focusEntry();
                    }}
                  >
                    {match.paused ? 'Resume' : 'Pause'}
                  </Button>{/if}
                <Button variant="secondary" onclick={() => (match.swapped = !match.swapped)}>
                  Swap sides
                </Button>
              </Layout>
            </Layout>
          </section>
          <Layout kind="inspector">
            <Panel title={board.next} icon="Trophy">
              {#if finished}
                <h2 tabindex="-1" bind:this={heading}>
                  <LabelValue size="headline">{board.phase}</LabelValue>
                </h2>
                <Note>Series complete. Undo the last result or correct a map below.</Note>
              {:else}
                {@render fields(match.draft, locked)}
                <Layout kind="between">
                  <div>
                    <Note live>
                      <LabelValue>
                        {match.paused
                          ? 'Intermission · resume to score'
                          : valid(match.draft)
                            ? projection(match.draft)
                            : 'Draft totals stay private until recorded.'}
                      </LabelValue>
                    </Note>
                  </div>
                  <Button disabled={locked || !valid(match.draft)} onclick={record}>
                    Record result
                  </Button>
                </Layout>
              {/if}
            </Panel>
            <Panel title="Scoreboard" icon="Monitor" compact>
              {#snippet action()}<Badge
                  variant={connection === 'Connected' ? 'success' : 'secondary'}
                >
                  {link && popout ? connection : 'Window unavailable'}
                </Badge>{/snippet}
              <Scoreboard {board} />
              <Select label="Layout" options={layoutOptions} bind:value={match.layout} />
            </Panel>
          </Layout>
          {#key match}
            {@const owner = match}
            <Gameplay
              {viewer}
              bind:this={gameplay}
              lobbyMedia={lobby?.installedMap()}
              initialPool={preparation.pool}
              session={sessions.get(owner)}
              remember={(p) => sessions.set(owner, p)}
              {board}
              {link}
              connected={connection === 'Connected'}
              openOutput={popout && link ? show : undefined}
            />
          {/key}
          <Panel title="Results" compact>
            {#snippet action()}
              <Layout kind="row">
                {#if reportUrl}
                  <Button
                    variant="outline"
                    href={reportUrl}
                    download="Match results.json"
                    onclick={() => (notice = 'Results download requested.')}
                  >
                    <Icon name="Download" />Download results (JSON)
                  </Button>
                {/if}
                {#if dirty && match.rounds.length}
                  <Dialog
                    trigger="Undo last"
                    disabled={match.paused}
                    title="Replace this draft?"
                    description="Return the last result to the score fields and discard the current draft."
                    confirm="Undo result"
                    onconfirm={undo}
                  />
                {:else}<Button
                    variant="secondary"
                    disabled={!match.rounds.length || match.paused}
                    onclick={undo}
                  >
                    Undo last
                  </Button>{/if}
              </Layout>
            {/snippet}
            <div>
              <Note live>
                <LabelValue>
                  {divergent || unsaved
                    ? 'Results and downloads reflect this window only.'
                    : notice ||
                      (match.rounds.length
                        ? 'Saved results on this device.'
                        : 'Record a map to see its result here.')}
                </LabelValue>
              </Note>
            </div>
            {#if match.rounds.length}
              {#if width < 740}<Note>Scroll right for winners and corrections.</Note>{/if}
              <Table.Root aria-label="Map results">
                <Table.Header>
                  <Table.Row>
                    <Table.Head>Map</Table.Head>{#each order as id (id)}<Table.Head>
                        {match.names[id]}
                      </Table.Head>{/each}<Table.Head>Winner</Table.Head><Table.Head>
                      Action
                    </Table.Head>
                  </Table.Row>
                </Table.Header>
                <Table.Body>
                  {#each result.rows.slice().reverse() as row (row.index)}
                    <Table.Row>
                      <Table.Cell wrap>
                        {row.map}　{row.title}
                      </Table.Cell>
                      {#each order as id (id)}<Table.Cell numeric>
                          {Number(row.scores[id]).toLocaleString('en-US')}
                        </Table.Cell>{/each}
                      <Table.Cell wrap>
                        {row.side === null ? 'Tie' : match.names[row.side]}
                      </Table.Cell>
                      <Table.Cell>
                        <Button
                          variant="ghost"
                          size="sm"
                          aria-label={'Correct result ' +
                            (row.index + 1) +
                            ', map ' +
                            row.map +
                            ' ' +
                            row.title}
                          disabled={match.paused}
                          onclick={(e) => correct(row.index, e.currentTarget)}
                        >
                          Correct
                        </Button>
                      </Table.Cell>
                    </Table.Row>
                  {/each}
                </Table.Body>
              </Table.Root>
            {/if}
          </Panel>
          <Modal
            bind:open={editing}
            title="Correct result"
            description="Recalculate the series from the corrected totals."
            returnFocus={() => trigger}
          >
            <Layout kind="inset">
              {@render fields(edit, false)}
              {#if conflict}<p role="alert">
                  This change would end the series before a later result or draft. Undo later
                  results or clear the draft first.
                </p>{:else if valid(edit)}<Note>{projection(edit)}</Note>{/if}
              <Button disabled={!valid(edit) || conflict} onclick={apply}>Save correction</Button>
            </Layout>
          </Modal>
          <Modal
            bind:open={renaming}
            returnFocus={() => trigger}
            title="Edit teams"
            description="Names change throughout the series."
          >
            <Layout kind="inset">
              {@render teamFields(names)}
              <Note>Names change on all results and the scoreboard.</Note>
              <Button
                disabled={!validNames(names)}
                onclick={() => {
                  match.names[order[0]] = names[0].trim();
                  match.names[order[1]] = names[1].trim();
                  notice = '';
                  renaming = false;
                }}
              >
                Save names
              </Button>
            </Layout>
          </Modal>
        {/if}
      </Layout>
    </div>
  </AppShell>
{/if}
