<script lang="ts">
  import PoolEntry from './PoolEntry.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    Button,
    Field,
    Layout,
    Select,
    Modal,
    Note,
    LabelValue,
    TextEditor,
    Checkbox,
    Dialog,
    Table,
  } from '@osu-toolbox/ui';
  import { groups, choices, type Studio, type MapCard } from './studio';
  import { difficulty, slots, sheet, append, readiness, type ResultMap, type Source } from './pool';
  import { saveRound, loadRound, deleteRound, roundNames } from './profiles';

  let { studio }: { studio: Pick<Studio, 'pool'> } = $props();
  let open = $state(false);
  let trigger = $state<HTMLButtonElement | null>(null);
  let tab = $state('Round');
  let name = $state('');
  let saved = $state('');
  let names = $state<string[]>([]);
  let text = $state('');
  let group = $state('NM');
  let selection = $state('');
  let replacement = $state('');
  let sources = $state<Source[]>([]);
  let source = $state('');
  let checked = $state.raw<Record<number, ResultMap>>({});
  let status = $state('');
  let busy = $state('');
  let acronym = $state('');
  let size = $state('4');
  let ipc = $state(false);
  let skin = $state(false);
  let output = $state('zip');
  let receipt = $state('');
  const list = $derived(slots(studio.pool));
  const rows = $derived(sheet(text, studio.pool, group));
  const selected = $derived(list.find((row) => row.card.id === selection));
  const ids = $derived([
    ...new Set(studio.pool.flatMap((c) => (c.beatmapId ? [c.beatmapId] : []))),
  ]);
  const named = $derived(name.trim());
  const labeled = $derived(list.length > 0 && list.every((s) => !!s.card.beatmapId));
  const report = $derived(
    list.map(({ slot, card }) => ({
      slot,
      card,
      check: readiness(card, checked[card.beatmapId ?? 0]),
    })),
  );
  const problems = $derived(report.filter((r) => r.check !== 'Ready'));
  const missing = $derived([
    ...new Set(
      problems
        .filter((p) => p.check !== 'Unchecked' && p.card.beatmapId)
        .map((p) => 'https://osu.ppy.sh/beatmaps/' + p.card.beatmapId),
    ),
  ]);
  const target = $derived(sources.find((s) => s.id === source));
  const playable = $derived(labeled && !!source && !problems.length);
  const canCollect = $derived(
    labeled && !!source && problems.every((p) => p.check === 'Missing audio'),
  );
  const external = $derived(tab === 'Export' && (output === 'charts' || output === 'files'));
  const canExport = $derived(
    !!named &&
      name.length <= 64 &&
      (output === 'charts' || output === 'files'
        ? labeled
        : output === 'zip'
          ? playable
          : canCollect),
  );
  const map = $derived(difficulty(replacement));
  const options = [
    { value: 'zip', label: 'Player ZIP · installed beatmaps' },
    { value: 'files', label: 'Player ZIP · choose .osz files' },
    { value: 'charts', label: 'Download difficulty files · ZIP without audio' },
    { value: 'collection', label: 'Collection for stable or lazer' },
    { value: 'toolbox', label: 'Toolbox Collection Manager' },
  ];

  function countMaps(n: number) {
    return n === 1 ? '1 unique difficulty' : n + ' unique difficulties';
  }
  function reset() {
    checked = {};
    selection = replacement = receipt = status = '';
  }
  async function task(label: string, action: () => Promise<void>) {
    if (busy) return;
    busy = label;
    status = receipt = '';
    try {
      await action();
    } catch (err) {
      status =
        typeof err === 'string'
          ? err
          : 'Could not finish. Check storage and try again in the desktop app.';
    } finally {
      busy = '';
    }
  }
  async function show() {
    open = true;
    if (busy) return;
    await task('Reading rounds…', async () => {
      names = await roundNames();
      sources = await invoke<Source[]>('score_sources').catch(() => []);
      const next =
        sources.find((s) => s.id === source && s.available) ?? sources.find((s) => s.available);
      if (next?.id !== source) checked = {};
      source = next?.id ?? '';
    });
  }
  function save(replace: boolean) {
    void task('Saving…', async () => {
      await saveRound(named, studio.pool, replace);
      saved = named;
      names = await roundNames();
      status = 'Saved ' + saved + ' with its map slots, artwork and statuses.';
    });
  }
  function load() {
    void task('Opening…', async () => {
      const pool = await loadRound(saved);
      studio.pool = pool;
      name = saved;
      reset();
      status = 'Opened ' + saved + '. Check the installation before export.';
    });
  }
  function clearResults() {
    studio.pool.forEach((c) => (c.state = 'Available'));
    status = 'Every slot is available. Save the round to keep these changes.';
  }
  function applyRows() {
    if (!rows.valid.length || rows.errors.length) return;
    studio.pool = append(studio.pool, rows.valid);
    text = '';
    reset();
    tab = 'Round';
    status = 'Added slots. Look up details online or use the IDs as they are.';
  }
  function replace() {
    if (!selected || !map) return;
    const card = selected.card;
    if (card.beatmapId !== undefined && card.beatmapId !== map.beatmapId) {
      card.title = 'Beatmap #' + map.beatmapId;
      card.stats = '';
      card.cover = undefined;
      card.state = 'Available';
    }
    Object.assign(card, map, { revision: undefined });
    reset();
    status = 'Slot updated. Recheck this difficulty before exporting.';
  }
  function match(card: MapCard, record: ResultMap) {
    card.revision = record.revision;
    card.rulesetId = record.rulesetId;
    if (card.title === 'Beatmap #' + card.beatmapId)
      card.title = (record.artist + ' – ' + record.title + ' [' + record.difficulty + ']').slice(
        0,
        128,
      );
  }
  function online() {
    const pending = [...ids];
    void task('Reading public difficulties…', async () => {
      const failed: number[] = [];
      for (const [i, id] of pending.entries()) {
        if (!open) break;
        busy = 'Looking up ' + (i + 1) + ' of ' + pending.length + '…';
        try {
          const record = await invoke<ResultMap>('tournament_details', { beatmapId: id });
          if (!open) break;
          if (record.beatmapId !== id || !record.revision) throw Error();
          for (const c of studio.pool.filter((c) => c.beatmapId === id)) {
            if (c.revision && c.revision !== record.revision) {
              failed.push(id);
              continue;
            }
            match(c, record);
          }
        } catch {
          failed.push(id);
        }
        if (i < pending.length - 1) await new Promise((resolve) => setTimeout(resolve, 1100));
      }
      status = failed.length
        ? 'Unavailable or changed · ' +
          [...new Set(failed)].map((i) => '#' + i).join(', ') +
          '. Saved IDs retained.'
        : 'Public map details updated. Save the round to keep them.';
    });
  }
  function check(refresh = false) {
    const current = source;
    const keys = ids;
    checked = {};
    void task(refresh ? 'Refreshing all approved folders…' : 'Checking difficulties…', async () => {
      if (refresh) await invoke('beatmap_refresh');
      const maps = await invoke<ResultMap[]>('tournament_check', { source: current, ids: keys });
      if (current !== source || keys.join() !== ids.join()) return;
      checked = Object.fromEntries(maps.map((r) => [r.beatmapId, r]));
      for (const c of studio.pool) {
        const r = checked[c.beatmapId ?? 0];
        if (r?.revision && (!c.revision || r.revision === c.revision)) match(c, r);
      }
      status = problems.length
        ? problems.length + ' slots need attention.'
        : 'Matched all slots in this installation.';
    });
  }
  async function copy(links: string[]) {
    try {
      await navigator.clipboard.writeText(links.join('\n'));
      status = 'Copied ' + links.length + ' links.';
    } catch {
      status = 'Clipboard unavailable. Select the links in the report.';
    }
  }
  function run(kind: string) {
    const action =
      kind === 'host' ? { kind, acronym: acronym.trim(), size: Number(size), skin, ipc } : { kind };
    const request = {
      name: named,
      action,
      source,
      slots: list.map(({ slot, card }) => ({
        slot,
        beatmapId: card.beatmapId,
        revision: card.revision,
      })),
    };
    const hints: Record<string, string> = {
      collection:
        target?.kind === 'lazer'
          ? 'In lazer, open Import from stable, select the new folder and enable Collections.'
          : 'Merge collection.db with a collection manager. Never overwrite an existing game database.',
      host: 'Copy the prepared files into your separate, signed-in client while it is closed. Read Host setup.txt before launch.',
      toolbox: 'Open Collection Manager and select Toolbox copies.',
      files:
        'Extract this ZIP and open the .osz files in Songs. Only the chosen difficulties were included.',
      zip: 'Extract the ZIP and open the .osz files in Songs. Share only files you have permission to distribute.',
      charts:
        'Only difficulty files, the collection and links are included. Audio is required for playback.',
    };
    void task(
      kind === 'charts' ? 'Downloading difficulty files…' : 'Preparing export…',
      async () => {
        const result = await invoke<{ unique: number; slots: number; output: string } | null>(
          'tournament_export',
          { request },
        );
        if (!result) {
          status = 'Cancelled. No export saved.';
          return;
        }
        receipt =
          result.output +
          ' · ' +
          (result.slots === 1 ? '1 slot' : result.slots + ' slots') +
          ' · ' +
          countMaps(result.unique) +
          '. ' +
          hints[kind];
      },
    );
  }
</script>

<Button bind:ref={trigger} onclick={show}>Manage mappool</Button>
<Modal
  bind:open
  title="Manage mappool"
  description="Prepare rounds, share selected difficulties or set up the broadcast PC."
  returnFocus={() => trigger}
>
  <Layout kind="inset">
    <Layout kind="row">
      {#each ['Round', 'Paste links', 'Export', 'Host setup'] as t (t)}
        <Button
          variant={tab === t ? 'default' : 'outline'}
          aria-pressed={tab === t}
          disabled={!!busy}
          onclick={() => {
            tab = t;
            status = receipt = '';
          }}
        >
          {t}
        </Button>
      {/each}
    </Layout>
    {#if tab !== 'Paste links'}
      <Layout kind="duo">
        <Field
          label="Round name"
          bind:value={name}
          disabled={!!busy}
          error={name.length > 64 ? 'Use up to 64 characters.' : undefined}
        />
        {#if tab === 'Round'}
          <Select
            label="Saved round"
            bind:value={saved}
            disabled={!!busy}
            options={[{ label: 'Choose a round', value: '' }, ...choices(names)]}
          />
        {:else if !external}
          <Select
            label="Map installation"
            options={[
              { label: 'Select a folder', value: '' },
              ...sources
                .filter((s) => s.available)
                .map((s) => ({ value: s.id, label: s.kind + ' · ' + s.path })),
            ]}
            disabled={!!busy}
            bind:value={
              () => source,
              (v) => {
                source = v;
                reset();
              }
            }
          />
        {/if}
      </Layout>
      <Note>
        {list.length}/32 slots · {countMaps(ids.length)} · {list.length -
          list.filter((r) => r.card.beatmapId).length} without IDs
      </Note>
    {/if}
    {#if busy || status || receipt}<Note live>{busy || status || receipt}</Note>{/if}
    {#if tab === 'Round'}
      {#if !busy}<PoolEntry
          {studio}
          compact
          onadd={() => {
            reset();
            status = 'Added a difficulty. Look up titles online or keep the ID.';
          }}
        />{/if}
      {#if ids.length}<Layout kind="row">
          <Button variant="outline" disabled={!!busy} onclick={online}>
            Look up titles online
          </Button>
          <Note>Get difficulty names and revisions from osu.ppy.sh without installing maps.</Note>
        </Layout>{/if}
      <Layout kind="row">
        {#if names.includes(named)}
          <Dialog
            trigger="Save round"
            title={'Replace ' + named + '?'}
            description="Replace the saved pool, artwork and map statuses with this round."
            confirm="Replace saved round"
            disabled={!!busy || !list.length}
            onconfirm={() => save(true)}
          />
        {:else}
          <Button
            disabled={!!busy || !named || name.length > 64 || !list.length}
            onclick={() => save(false)}
          >
            Save round
          </Button>
        {/if}
        <Dialog
          trigger="Open round"
          title={'Open ' + saved + '?'}
          description="Replace the current pool, including any unsaved changes."
          confirm="Load maps"
          disabled={!saved || !!busy}
          onconfirm={load}
        />
        <Dialog
          trigger="Delete round"
          disabled={!saved || !!busy}
          title={'Delete ' + saved + '?'}
          description="The current preview will stay in place."
          confirm="Delete saved round"
          destructive
          onconfirm={() =>
            task('Deleting…', async () => {
              await deleteRound(saved);
              saved = '';
              names = await roundNames();
              status = 'Saved round deleted.';
            })}
        />
        <Dialog
          trigger="Reset picks and bans"
          disabled={!!busy || !list.length}
          title="Make all maps available?"
          description="Clear picks, bans and played states. Keep the slots, maps and artwork."
          confirm="Reset statuses"
          onconfirm={clearResults}
        />
      </Layout>
      {#if list.length}
        <Layout kind="duo">
          <Select
            label="Edit slot"
            options={[
              { label: 'Choose a map', value: '' },
              ...list.map((s) => ({ value: s.card.id, label: s.slot + ' · ' + s.card.title })),
            ]}
            bind:value={
              () => selection,
              (v) => {
                selection = v;
                replacement = '';
              }
            }
          />
          <Field
            label="Difficulty ID or link"
            bind:value={replacement}
            error={replacement && !map ? 'Use a specific difficulty.' : undefined}
          />
        </Layout>
        <Layout kind="row">
          <Dialog
            trigger="Set difficulty"
            disabled={!map || !selected || !!busy}
            title={'Update ' + (selected?.slot ?? 'slot') + '?'}
            description="Changing a linked difficulty resets its artwork and status. Reassigning the same ID releases the saved revision."
            confirm="Update slot"
            onconfirm={replace}
          />
          <Button
            variant="outline"
            disabled={!ids.length}
            onclick={() => copy(ids.map((id) => 'https://osu.ppy.sh/beatmaps/' + id))}
          >
            Copy map links
          </Button>
        </Layout>
      {:else}<Note>
          Use Paste links to build a round from a spreadsheet. Manual maps can be linked later.
        </Note>{/if}
    {:else if tab === 'Paste links'}
      <Select label="Default group" options={choices(groups)} bind:value={group} />
      <Note>
        Paste one row per slot, for example NM1 12345 or HD2
        https://osu.ppy.sh/beatmapsets/12#osu/345. Titles are optional. Correct flagged rows in
        place.
      </Note>
      <TextEditor label="Spreadsheet rows" bind:value={text} />
      <Layout kind="row">
        <Button disabled={!!busy || !rows.valid.length || !!rows.errors.length} onclick={applyRows}>
          Add {rows.valid.length} slots
        </Button>
        <Note live>{rows.valid.length} valid · {rows.errors.length} issues</Note>
      </Layout>
      {#each rows.errors.slice(0, 10) as err (err)}<Note>{err}</Note>{/each}
    {:else}
      {#if !external}
        {#if !sources.some((s) => s.available)}<Note>
            Add an installation in Settings to use local maps.
          </Note>{/if}
        <Layout kind="row">
          <Button disabled={!!busy || !source || !ids.length} onclick={() => check()}>
            Check maps
          </Button>
          <Button
            variant="outline"
            disabled={!!busy || !source || !ids.length}
            onclick={() => check(true)}
          >
            Refresh library and recheck
          </Button>
          {#if missing.length}<Button variant="outline" onclick={() => copy(missing)}>
              Copy missing links
            </Button>{/if}
        </Layout>
      {/if}
      {#if !labeled}<Note>
          Assign a difficulty ID to each map in Round, or paste a list of links.
        </Note>{/if}
      {#if tab === 'Export'}
        <Select
          label="Export format"
          {options}
          disabled={!!busy}
          bind:value={
            () => output,
            (v) => {
              output = v;
              receipt = status = '';
            }
          }
        />
        <Note>
          {output === 'charts'
            ? 'Downloads individual .osu charts from osu.ppy.sh. This archive has no audio.'
            : output === 'files'
              ? 'Select all source .osz files. Toolbox matches the IDs and strips other difficulties. No installation needed.'
              : output === 'zip'
                ? 'Only selected difficulties, grouped by set with local audio. Share only media you have rights to distribute.'
                : output === 'toolbox'
                  ? 'Save the matched difficulties as a new editable copy.'
                  : 'Creates a new folder with collection.db and a slot list. Game data stays untouched.'}
        </Note>
        {#if output === 'files' || output === 'zip'}
          <Note>
            Import only missing sets. In lazer a partial set can replace an existing full set.
          </Note>
        {/if}
        <Layout kind="row">
          <Button disabled={!!busy || !canExport} onclick={() => run(output)}>
            {output === 'zip'
              ? 'Create mappool ZIP'
              : output === 'files'
                ? 'Choose files and create ZIP'
                : output === 'charts'
                  ? 'Download charts ZIP'
                  : output === 'collection'
                    ? 'Export collection'
                    : 'Save Toolbox copy'}
          </Button>
        </Layout>
      {:else}
        <LabelValue>Dedicated osu!tourney installation</LabelValue>
        <Note>
          Copy only osu!.exe into a new empty folder. Launch that copy on Windows, sign in with
          supporter access, remember your credentials and close the game. If needed, get stable from
          the official site first.
        </Note>
        <Layout kind="row">
          <Button
            variant="outline"
            disabled={!!busy}
            onclick={() =>
              task('Opening…', async () => {
                await invoke('tournament_stable_download');
                status = 'Check your browser for the official stable installer.';
              })}
          >
            Get stable installer
          </Button>
          <Button
            variant="outline"
            disabled={!!busy}
            onclick={() =>
              task('Choosing client…', async () => {
                status = (await invoke<boolean>('tournament_stable_launch'))
                  ? 'Launch requested.'
                  : 'Launch cancelled.';
              })}
          >
            Launch separate client
          </Button>
        </Layout>
        <Layout kind="duo">
          <Field label="Tournament acronym" bind:value={acronym} />
          <Select
            label="Team size"
            bind:value={size}
            options={Array.from({ length: 8 }, (_, i) => ({
              label: i + 1 + 'v' + (i + 1),
              value: String(i + 1),
            }))}
          />
        </Layout>
        <Checkbox label="Choose a local .osk skin when preparing" bind:checked={skin} />
        <Checkbox
          label="Include ipc.txt for the optional official lazer overlay"
          bind:checked={ipc}
        />
        <Note>
          Copy the prepared files into that separate install. Back up any existing collection.db
          first. Read Host setup.txt before relaunching. Select the imported skin in osu!. The
          optional overlay requires Cutting Edge.
        </Note>
        <Button
          disabled={!!busy || !named || name.length > 64 || !playable || !acronym.trim()}
          onclick={() => run('host')}
        >
          Prepare host folder
        </Button>
      {/if}
    {/if}
    {#if list.length && tab !== 'Paste links'}
      <Table.Root aria-label="Round map checks">
        <Table.Header>
          <Table.Row>
            <Table.Head>Slot</Table.Head><Table.Head>Difficulty</Table.Head><Table.Head>
              {external ? 'Source' : 'Installation'}
            </Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each report as r (r.card.id)}
            <Table.Row>
              <Table.Cell>{r.slot}</Table.Cell>
              <Table.Cell wrap>
                {r.card.title}
                {r.card.beatmapId && r.card.title !== 'Beatmap #' + r.card.beatmapId
                  ? ' · #' + r.card.beatmapId
                  : ''}
              </Table.Cell>
              <Table.Cell wrap>
                {external ? (output === 'charts' ? 'Online' : 'Selected files') : r.check}
              </Table.Cell>
            </Table.Row>
          {/each}
        </Table.Body>
      </Table.Root>
    {/if}
  </Layout>
</Modal>
