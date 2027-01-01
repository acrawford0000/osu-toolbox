<script lang="ts">
  import PoolPick from './PoolPick.svelte';
  import { Button, Field, LabelValue, Layout, Note, Select } from '@osu-toolbox/ui';
  import { actions, joinCommand, parseSettings, roomCommand } from './stable-commands';
  import type { Pair } from './match';

  let {
    room,
    pool,
    onroster,
    onmap,
    initialSize = '1',
  }: {
    room: string;
    pool: import('./studio').MapCard[];
    onmap: (id?: number) => void;
    onroster: (pair: Pair<string[]>) => Promise<boolean>;
    initialSize?: string;
  } = $props();

  const slots = Array.from({ length: 16 }, (_, i) => ({
    label: String(i + 1),
    value: String(i + 1),
  }));
  const modes = [
    { value: '', label: 'Keep current mode' },
    { value: '0', label: 'osu!' },
    { value: '1', label: 'osu!taiko' },
    { value: '2', label: 'osu!catch' },
    { value: '3', label: 'osu!mania' },
  ];
  const colours = [
    { value: 'blue', label: 'Blue' },
    { value: 'red', label: 'Red' },
  ];

  let action = $state('settings');
  const clock = $derived(action === 'timer' ? 'timer' : 'start');
  let countdown = $state({ timer: '60', start: '10' });
  let player = $state('');
  let commandField = $state<HTMLSelectElement | null>(null);
  let review = $state<ReturnType<typeof parseSettings>>();
  const players = $derived(review && 'roster' in review && review.verified ? review.players : []);
  let picked = $state('');
  const assigning = $derived(action === 'move' || action === 'team');
  const selected = $derived(assigning ? players.find((p) => String(p.slot) === picked) : undefined);
  let slot = $state('1');
  let colour = $state('blue');
  let beatmap = $state('');
  let mode = $state('');
  const target = $derived(
    action === 'map'
      ? beatmap
      : action === 'timer' || action === 'start'
        ? countdown[clock]
        : assigning || action === 'invite' || action === 'addref'
          ? (selected?.name ?? player)
          : '',
  );
  const option = $derived(action === 'map' ? mode : action === 'move' ? slot : colour);
  const command = $derived(roomCommand(action, target, option));
  const join = $derived(joinCommand(room));

  let feedback = $state<{ line: string; label: string }>();
  let request = 0;
  async function copy(line: string) {
    const current = ++request;
    feedback = undefined;
    try {
      await navigator.clipboard.writeText(line);
      if (current === request) feedback = { line, label: 'Copied ' + line };
    } catch {
      if (current === request) feedback = { line, label: 'Copy manually · ' + line };
    }
  }

  let capacity = $state('');
  const size = $derived(capacity || (/^[1-8]$/.test(initialSize) ? initialSize : '1'));
  let status = $state('');

  function resetReview() {
    if (review && 'roster' in review && review.beatmapId) onmap();
    review = undefined;
    picked = '';
    status = '';
    feedback = undefined;
    request++;
  }
  function prepare(next: string) {
    action = next;
    feedback = undefined;
    request++;
  }

  function paste(event: ClipboardEvent) {
    event.preventDefault();
    resetReview();
    review = parseSettings(event.clipboardData?.getData('text/plain') ?? '', room, Number(size));
    onmap('roster' in review ? review.beatmapId : undefined);
  }

  async function replace() {
    if (!review || 'error' in review) return;
    if (!(await onroster(review.roster))) return;
    review = undefined;
    picked = '';
    status = 'Roster submitted. Check both sides in Teams.';
  }
</script>

<Layout kind="stack">
  <Layout kind="tight">
    <LabelValue>Referee chat</LabelValue>
    <Note>
      Join the room in osu! or copy the join command to a trusted IRC client. Only the room creator
      can add you as a referee. Ask them to send !mp addref Your_Name in the room.
    </Note>
    {#if join}
      <Layout kind="between">
        <LabelValue size="small">{join}</LabelValue>
        <Button size="sm" variant="outline" onclick={() => copy(join)}>Copy join</Button>
      </Layout>
    {/if}
  </Layout>

  <Layout kind="duo">
    <Layout kind="compact">
      <Select
        label="Room command"
        options={actions}
        bind:ref={commandField}
        bind:value={() => action, prepare}
      />
      {#if action === 'ready'}
        <Note>
          Send this settings request in #mp_{room}, then paste the full reply to check readiness
          without replacing the roster.
        </Note>
      {/if}
      {#if action === 'timer' || action === 'start'}
        <Field
          label={action === 'timer' ? 'Custom timer (seconds)' : 'Start delay in seconds'}
          bind:value={countdown[clock]}
          error={target && !command ? 'Use whole seconds from 1 to 3600.' : undefined}
        />
        <Layout kind="row">
          {#each action === 'timer' ? [30, 60, 90, 120] : [5, 10, 15, 30] as preset (preset)}
            <Button
              size="sm"
              variant={target === String(preset) ? 'secondary' : 'outline'}
              aria-pressed={target === String(preset)}
              onclick={() => (countdown[clock] = String(preset))}
            >
              {preset}s
            </Button>
          {/each}
        </Layout>
      {:else if action === 'map'}
        <PoolPick
          {pool}
          onpick={(id, r) => {
            beatmap = id;
            mode = r;
          }}
        />
        <Field
          label="Beatmap ID or URL"
          bind:value={beatmap}
          error={beatmap && !command ? 'Use a difficulty ID or its osu.ppy.sh link.' : undefined}
        />
        <Select label="Game mode" options={modes} bind:value={mode} />
      {:else if ['move', 'team', 'addref', 'invite'].includes(action)}
        {#if assigning && players.length}
          <Select
            label="Player from reply"
            options={[
              { value: '', label: 'Enter a player manually' },
              ...players.map((p) => ({
                value: String(p.slot),
                label: p.slot + ' · ' + p.name + ' · ' + p.status,
              })),
            ]}
            bind:value={
              () => picked,
              (v) => {
                picked = v;
                if (v) player = '';
              }
            }
          />
        {/if}
        {#if !selected}
          <Field
            label={action === 'addref' ? 'Referee username or #ID' : 'Player username or #ID'}
            bind:value={player}
            error={player && !command ? 'Enter one osu! username or #ID.' : undefined}
          />
        {/if}
        {#if action === 'move'}
          <Select label="Destination slot" options={slots} bind:value={slot} />
        {:else if action === 'team'}
          <Select label="Team colour" options={colours} bind:value={colour} />
        {:else if action === 'addref'}
          <Note>Only the room creator can send this command.</Note>
        {/if}
      {/if}
      <Layout kind="between">
        <LabelValue size="small">{command}</LabelValue>
        <Button size="sm" disabled={!command} onclick={() => copy(command)}>Copy command</Button>
      </Layout>
      {#if feedback && (feedback.line === command || feedback.line === join)}<Note live>
          {feedback.label}
        </Note>{/if}
      <Note>Send the command in #mp_{room} yourself. No API key or player install required.</Note>
    </Layout>

    <Layout kind="compact">
      <LabelValue>Roster from !mp settings</LabelValue>
      <Select
        label="Slots per side"
        options={slots.slice(0, 8)}
        bind:value={
          () => size,
          (v) => {
            capacity = v;
            resetReview();
          }
        }
      />
      <div onpaste={paste}>
        <Field
          label="Paste BanchoBot reply"
          placeholder="Players and Slot lines"
          bind:value={() => '', () => (status = 'Use Paste to preview the reply.')}
        />
      </div>
      {#if review && 'roster' in review}
        {#if review.warning}<Note>{review.warning}</Note>{/if}
        {#if review.verified}
          <Note live>
            Last reply · {players.filter((p) => p.status === 'ready').length} of {players.length} players
            ready · {2 * Number(size) - players.length} empty slots
          </Note>
        {/if}
        {#each review.roster as side, team (team)}
          <LabelValue size="small">
            {team ? 'Right' : 'Left'} · {side
              .map((name, i) => {
                const n = team * side.length + i + 1;
                const state = players.find((p) => p.slot === n)?.status;
                return n + ' ' + (name || 'Empty') + (state ? ' (' + state + ')' : '');
              })
              .join(' · ')}
          </LabelValue>
        {/each}
        <Note>Replace names in slot order. Empty slots clear old names.</Note>
        <Layout kind="row">
          <Button size="sm" onclick={replace}>Replace roster</Button>
          {#if review.verified}
            <Button
              size="sm"
              variant="outline"
              onclick={() => {
                prepare('start');
                commandField?.focus();
              }}
            >
              Prepare start
            </Button>
          {/if}
          <Button size="sm" variant="outline" onclick={resetReview}>Discard</Button>
        </Layout>
      {:else if review}
        <Note live>{review.error}</Note>
      {:else}
        <Note live>
          {status ||
            'Paste one settings reply to preview the players by slot. The original text is discarded.'}
        </Note>
      {/if}
    </Layout>
  </Layout>
</Layout>
