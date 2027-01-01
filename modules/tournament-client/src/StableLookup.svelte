<script lang="ts">
  import { onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Button, LabelValue, Layout, Note, Select } from '@osu-toolbox/ui';
  import { listen, type Telemetry } from './telemetry';
  import { errorText, fromHistory, type History, type Roster } from './lobby';
  import type { Pair } from './match';

  let {
    roomId,
    onmap,
    onroster,
  }: {
    roomId: number;
    onmap: (revision?: string) => void;
    onroster: (players: Roster, teams?: Pair<string>) => void;
  } = $props();
  let busy = $state(false);
  let history = $state.raw<History>();
  let feed = $state.raw<Telemetry>();
  let size = $state('1');
  let notice = $state('');
  let stop: (() => void) | undefined;
  onDestroy(() => stop?.());
  const slots = Array.from({ length: 8 }, (_, i) => ({
    value: String(i + 1),
    label: i + 1 + 'v' + (i + 1),
  }));
  const roster = $derived(
    history
      ? fromHistory(history, Number(size))
      : (feed?.players.map((team) => team.map((p) => p.name)) as Roster | undefined),
  );
  async function lookup() {
    busy = true;
    notice = '';
    feed = history = undefined;
    try {
      history = await invoke<History>('stable_match', { roomId });
    } catch (error) {
      notice = errorText(error) + ' You can still use the room commands.';
    } finally {
      busy = false;
    }
  }
  function preview() {
    onmap();
    busy = true;
    feed = history = undefined;
    notice = 'Checking local tosu…';
    const deadline = setTimeout(() => {
      stop?.();
      busy = false;
      notice = 'No tournament roster. Select this room in osu!tourney first.';
    }, 6000);
    const disconnect = listen((frame, status, closed) => {
      if (!closed && !frame) return;
      stop?.();
      busy = false;
      if (!frame) {
        notice = status;
        return;
      }
      if (frame.identified && frame.room !== 'Room ' + roomId) {
        notice = 'tosu is showing another room.';
        return;
      }
      onmap(frame.identified ? frame.revision : undefined);
      if (!frame.players.flat().some((p) => p.name)) {
        notice = 'No player names available yet.';
        return;
      }
      feed = frame;
      notice = frame.identified
        ? 'Room ID matched.'
        : 'Stable did not report a room ID. Check both teams and every slot before using these names.';
    });
    stop = () => {
      clearTimeout(deadline);
      disconnect();
    };
  }
</script>

<Layout kind="tight">
  <Note>
    On the broadcast PC, configure osu!tourney with supporter access and select the room. Slots 1
    through team size go on the left. Players need only osu!.
  </Note>
  <Layout kind="row">
    <Button disabled={busy} onclick={preview}>Read local tosu</Button>
    <Button variant="outline" disabled={busy} onclick={lookup}>Look up match history</Button>
    <Note>Only history needs the saved osu! API connection.</Note>
  </Layout>
  {#if notice}<Note live>{notice}</Note>{/if}
  {#if history}
    <LabelValue>{history.name} · {history.ended ? 'Ended' : 'In progress'}</LabelValue>
    {#if history.seats.length}
      <Note>Last completed game in recent history. Check the current lobby before importing.</Note>
      <Select label="osu!tourney team size" options={slots} bind:value={size} />
      {#if !roster}<Note>Choose the configured size to fit all occupied slots.</Note>{/if}
    {:else}<Note>
        No completed game in recent history. Use the current BanchoBot reply below.
      </Note>{/if}
  {/if}
  {#if roster}
    {#each roster as side, i (i)}
      <LabelValue>
        {feed?.teams[i] || (i ? 'Right' : 'Left')} · {side.map((p) => p || 'Empty').join(' · ') ||
          'Empty'}
      </LabelValue>
    {/each}
    <Layout kind="row">
      <Button
        onclick={() => {
          if (roster) onroster(roster, feed?.teams);
        }}
      >
        {history ? 'Use previous lineup' : 'Confirm local lineup'}
      </Button>
      <Button
        variant="ghost"
        onclick={() => {
          feed = history = undefined;
          notice = '';
        }}
      >
        Dismiss
      </Button>
    </Layout>
  {/if}
</Layout>
