<script lang="ts">
  import PoolPick from './PoolPick.svelte';
  import { onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Button, Dialog, Field, LabelValue, Layout, Note, Select } from '@osu-toolbox/ui';
  import { errorText, numericId, lineup, type Action, type Referee, type Roster } from './lobby';

  let {
    roomId,
    pool,
    locked = $bindable(false),
    onroster,
    onfailure,
  }: {
    onfailure: (msg: string) => void;
    roomId: number;
    pool: import('./studio').MapCard[];
    locked: boolean;
    onroster: (players: Roster) => void;
  } = $props();
  let room = $state.raw<Referee>();
  export function currentMap() {
    return room?.beatmapId;
  }
  let notice = $state('');
  let joining = $state(false);
  let sending = $state(false);
  let names = $state<Record<number, string>>({});
  const requested = new Set<number>();
  let lookupError = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let polling: Promise<void> | undefined;
  let generation = 0;
  let duration = $state('60');
  let startDelay = $state('60');
  let beatmap = $state('');
  let ruleset = $state('0');
  let user = $state('');
  let command = $state('timer');
  const roster = $derived(room && lineup(room, names));
  const playing = $derived(
    room?.players.filter((p) => p.status.toLowerCase() !== 'spectating') ?? [],
  );
  const id = $derived(numericId(user.trim()));
  const seconds = $derived(numericId(duration));
  const validTimer = $derived(seconds > 0 && seconds <= 600);
  const delay = $derived(numericId(startDelay));
  const validDelay = $derived(startDelay === '0' || (delay > 0 && delay <= 600));
  const rulesets = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'].map((label, i) => ({
    label,
    value: String(i),
  }));
  const actions = [
    { label: 'Timers and gameplay', value: 'timer' },
    { label: 'Set beatmap', value: 'beatmap' },
    { label: 'Players and referees', value: 'users' },
  ];

  function sessionOf(r: Referee) {
    return { roomId: r.roomId, session: r.session };
  }
  async function resolvePlayers(r: Referee, key: number) {
    const ids = r.players
      .map((p) => p.userId)
      .filter((id) => !requested.has(id))
      .slice(0, 50);
    if (!ids.length) return;
    ids.forEach((id) => requested.add(id));
    try {
      const results = await invoke<{ id: number; username: string }[]>('tournament_players', {
        ids,
      });
      if (key === generation) for (const p of results) names[p.id] = p.username;
    } catch {
      if (key === generation) lookupError = true;
    }
  }
  async function disconnect(r: Referee) {
    await invoke('lazer_referee_disconnect', sessionOf(r));
  }
  async function leave() {
    ++generation;
    clearTimeout(timer);
    const old = room;
    room = undefined;
    requested.clear();
    names = {};
    lookupError = false;
    joining = sending = false;
    duration = startDelay = '60';
    notice = '';
    try {
      if (old) await disconnect(old);
    } catch {
      notice = 'Could not confirm disconnection. Check your room in lazer.';
      onfailure(notice);
    } finally {
      locked = false;
    }
  }
  onDestroy(() => {
    void leave();
  });

  function schedule(key: number) {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (key !== generation || sending || !room) return;
      polling = refresh(key).finally(() => {
        polling = undefined;
      });
    }, 2000);
  }
  async function refresh(key: number, action?: Action) {
    const old = room;
    try {
      const result = old
        ? await invoke<Referee>(action ? 'lazer_referee_control' : 'lazer_referee_poll', {
            ...sessionOf(old),
            ...(action ? { action } : {}),
          })
        : await invoke<Referee>('lazer_referee_connect', { roomId });
      if (
        key !== generation ||
        result.roomId !== roomId ||
        (old && old.session !== result.session)
      ) {
        if (!old) await disconnect(result);
        if (key === generation)
          throw 'The referee session changed. Reconnect to the intended room.';
        return;
      }
      room = result;
      if (action)
        notice =
          action.type === 'timer'
            ? 'Command accepted. Timer set for ' + action.seconds + ' seconds.'
            : 'Command accepted.';
      void resolvePlayers(result, key);
      schedule(key);
    } catch (error) {
      if (key !== generation) return;
      if (action) {
        notice = errorText(error) + ' Check the room before retrying.';
        schedule(key);
      } else {
        await leave();
        onfailure([errorText(error), notice].filter(Boolean).join(' '));
      }
    }
  }
  async function connect() {
    if (locked) return;
    onfailure('');
    locked = joining = true;
    notice = '';
    await refresh(++generation);
    joining = false;
  }
  async function send(action: Action) {
    if (!room || sending) return;
    const key = generation;
    sending = true;
    notice = '';
    clearTimeout(timer);
    await polling;
    if (key !== generation || !room) return;
    clearTimeout(timer);
    await refresh(key, action);
    sending = false;
  }
  async function openRoom() {
    try {
      await invoke('open_lazer_room', { roomId });
      notice =
        'Choose Spectate in lazer. Start the match in Toolbox if needed, then select the window under Gameplay.';
    } catch (error) {
      notice = errorText(error);
    }
  }
</script>

<Layout kind="inset">
  <Layout kind="between">
    {#if room}
      <LabelValue>
        {room.name} · {room.players.length} in room · {room.beatmapId
          ? 'Map ' + room.beatmapId
          : 'No map'}
      </LabelValue>
      <Dialog
        trigger="Disconnect referee"
        title="Leave the referee session?"
        description="This can also disconnect your in-game spectator from this room."
        confirm="Disconnect"
        onconfirm={leave}
      />
    {:else}
      <Note>
        Ask the tournament room host to add the account that owns your saved osu! OAuth client as a
        referee. Connect here before joining in lazer with that account.
      </Note>
      <Dialog
        trigger={joining ? 'Connecting…' : 'Connect as referee'}
        disabled={locked}
        title={'Join room ' + roomId + ' as referee?'}
        description="Toolbox will request delegate and multiplayer.write_manage with the client in Settings. Players see the owning account. Leaving this app can also remove your in-game spectator."
        confirm="Join as referee"
        onconfirm={connect}
      />
    {/if}
    <Button variant="outline" disabled={locked && !room} onclick={openRoom}>Join in lazer</Button>
  </Layout>
  {#if notice}<Note live>{notice}</Note>{/if}
  {#if room}
    <Note>
      Referee controls affect the real room. Match each name to the spectator view before going
      live.
    </Note>
    <Layout kind="duo">
      <Layout kind="compact">
        <LabelValue>Room participants</LabelValue>
        <Note live>
          {playing.length
            ? playing.filter((p) => p.status.toLowerCase() === 'ready').length +
              ' of ' +
              playing.length +
              ' players ready'
            : 'No playing participants'} · Spectators excluded
        </Note>
        {#each room.players as p (p.userId)}
          <Layout kind="between">
            <LabelValue>
              {names[p.userId] ?? '#' + p.userId} · {p.team ?? 'No team'} · {p.status}
            </LabelValue>
            <Button
              size="sm"
              variant="outline"
              onclick={() => {
                user = String(p.userId);
                command = 'users';
              }}
            >
              Select #{p.userId}
            </Button>
          </Layout>
        {/each}
        {#if lookupError}<Note>
            Could not resolve some names. Public IDs are shown instead.
          </Note>{/if}
        <Layout kind="row">
          <Button
            disabled={!roster}
            onclick={() => {
              if (roster) onroster(roster);
            }}
          >
            Use lineup
          </Button>
          <Note>
            {roster
              ? 'Red on the left, blue on the right. Spectators are excluded.'
              : 'Assign playing users to both teams to import a lineup.'}
          </Note>
        </Layout>
      </Layout><Layout kind="compact">
        <Select label="Referee controls" options={actions} bind:value={command} />
        {#if command === 'timer'}
          <Layout kind="row">
            {#each [30, 60, 90, 120] as n (n)}
              <Button
                variant="outline"
                disabled={sending}
                onclick={() => send({ type: 'timer', seconds: n })}
              >
                {n}s timer
              </Button>
            {/each}
            <Button
              variant="secondary"
              disabled={sending}
              onclick={() => send({ type: 'stopTimer' })}
            >
              Stop timer
            </Button>
          </Layout>
          <Layout kind="field-action">
            <Field
              label="Custom timer (seconds)"
              bind:value={duration}
              error={!validTimer ? 'Use whole seconds from 1 to 600.' : undefined}
            />
            <Button
              disabled={sending || !validTimer}
              onclick={() => send({ type: 'timer', seconds })}
            >
              Start timer
            </Button>
          </Layout>
          <Layout kind="field-action">
            <Field
              label="Start delay in seconds"
              bind:value={startDelay}
              error={!validDelay ? 'Use whole seconds from 0 to 600.' : undefined}
            />
            <Dialog
              trigger="Start game"
              disabled={sending || !validDelay}
              title={delay ? 'Start game in ' + delay + ' seconds?' : 'Start game immediately?'}
              description={'Start the selected map in room ' + roomId + '.'}
              confirm={delay ? 'Start countdown' : 'Start immediately'}
              onconfirm={() => send({ type: 'start', seconds: delay })}
            />
          </Layout>
          <Layout kind="row">
            <Button
              variant="outline"
              disabled={sending}
              onclick={() => send({ type: 'stopCountdown' })}
            >
              Cancel countdown
            </Button>
            <Dialog
              trigger="Abort game"
              disabled={sending}
              title="Abort the current game?"
              description={'Stop play for everyone in room ' + roomId + '.'}
              confirm="Abort game"
              destructive
              onconfirm={() => send({ type: 'abort' })}
            />
          </Layout>
        {:else if command === 'beatmap'}
          <PoolPick
            {pool}
            onpick={(id, r) => {
              beatmap = id;
              ruleset = r || '0';
            }}
          />
          <Layout kind="row">
            <Field label="Beatmap ID" bind:value={beatmap} />
            <Select label="Ruleset" bind:value={ruleset} options={rulesets} />
            <Button
              disabled={sending || !numericId(beatmap)}
              onclick={() =>
                send({
                  type: 'beatmap',
                  beatmapId: numericId(beatmap),
                  rulesetId: Number(ruleset),
                })}
            >
              Set beatmap
            </Button>
          </Layout>
        {:else}
          <Layout kind="row">
            <Field label="osu! user ID" bind:value={user} />
            <Button disabled={sending || !id} onclick={() => send({ type: 'invite', userId: id })}>
              Invite player
            </Button>
            <Button
              variant="outline"
              disabled={sending || !id}
              onclick={() => send({ type: 'move', userId: id, team: 'red' })}
            >
              Move to red
            </Button>
            <Button
              variant="outline"
              disabled={sending || !id}
              onclick={() => send({ type: 'move', userId: id, team: 'blue' })}
            >
              Move to blue
            </Button>
            <Dialog
              trigger="Add referee"
              disabled={sending || !id}
              title={'Add user #' + id + ' as referee?'}
              description={'Only the host can grant this account referee access to room ' +
                roomId +
                '.'}
              confirm="Grant access"
              onconfirm={() => send({ type: 'addReferee', userId: id })}
            />
            <Button
              variant="outline"
              disabled={sending}
              onclick={() => {
                if (room) void send({ type: 'lock', locked: !room.locked });
              }}
            >
              {room.locked ? 'Unlock room' : 'Lock room'}
            </Button>
          </Layout>
        {/if}
      </Layout>
    </Layout>
  {:else}
    <Note>
      For spectating only, use Join in lazer, then choose Spectate in the game. Requires lazer as
      your osu! link handler.
    </Note>
  {/if}
</Layout>
