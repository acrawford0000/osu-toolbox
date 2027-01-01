<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import {
    Button,
    Icon,
    LabelValue,
    Layout,
    MediaRow,
    Modal,
    Note,
    Pager,
    playback,
  } from '@osu-toolbox/ui';
  import { scoreMods, scoreTime, type Score } from '@osu-toolbox/score-queries';
  import { acc, combo, day, pp } from './play';
  import { attemptsPerPage } from './atlasState.svelte';
  import type { Workspace } from './workspace.svelte';
  import MapRows from './MapRows.svelte';

  let { view, play }: { view: Workspace; play: (s: Score) => Promise<boolean> } = $props();
  const trigger = $props.id();
  let map = $derived(view.map);
  let pending = $state(false);
  let failure = $state<{ id: string; message: string }>();

  async function playSong(s: Score, playing: boolean) {
    if (pending) return;
    pending = true;
    failure = undefined;
    try {
      if (playing) await playback.toggle();
      else await play(s);
    } catch (e) {
      failure = {
        id: s.id,
        message: e instanceof Error ? e.message : 'This track could not be played.',
      };
    } finally {
      pending = false;
    }
  }
</script>

{#snippet metric(label: string, value: string | number)}
  <Layout kind="tight">
    <LabelValue size="tiny" tone="muted">{label}</LabelValue>
    <strong>{value}</strong>
  </Layout>
{/snippet}

{#if map.score}
  {@const s = map.score}
  {@const player = s.playerGroup?.label ?? s.player}
  {@const track = view.sample ? 'sample:' + s.mapHash : s.mapHash || s.id}
  {@const playing = playback.playing && playback.track?.id === track}
  {@const pinned = view.pinned(s)}
  {@const count = map.attempts.length}
  {@const changing = s.id !== map.selectedId}
  {@const stamp = scoreTime(s) ? day(s) + ', ' + scoreTime(s).slice(0, 5) + ' UTC' : 'Date unknown'}
  <MediaRow
    compact
    heading={songTitle(s)}
    tag={scoreMods(s)}
    byline={[s.artist, s.difficulty, player, stamp].join(' · ')}
    src={view.artwork[s.id]}
    open={changing
      ? undefined
      : {
          label: 'Inspect ' + songTitle(s) + ' · ' + s.difficulty,
          onclick: () => view.showDetails(s),
        }}
  >
    {#snippet metrics()}
      <Button
        id={trigger}
        size="sm"
        variant="ghost"
        aria-haspopup="dialog"
        aria-disabled={changing}
        onclick={() => {
          // Keep the trigger focusable when the modal closes before lookup finishes.
          if (!changing) map.showAttempts(true);
        }}
      >
        <Icon name="List" size={14} />{count.toLocaleString()}
        {count === 1 ? 'attempt' : 'attempts'}
      </Button>
      {@render metric('PP', pp(s.pp))}
      {@render metric('Accuracy', acc(s.accuracy))}
      {@render metric('Misses', s.misses)}
      {@render metric('Combo', combo(s))}
    {/snippet}
    {#snippet actions()}
      {#if view.desktop || view.sample}
        <Button
          size="icon-sm"
          variant="outline"
          aria-label={playing ? 'Pause song' : 'Play song'}
          title={playing ? 'Pause song' : 'Play song'}
          disabled={pending || changing}
          onclick={() => playSong(s, playing)}
        >
          <Icon name={playing ? 'Pause' : 'Music'} />
        </Button>
      {/if}
      <Button
        size="icon-sm"
        variant="outline"
        aria-pressed={pinned}
        disabled={changing}
        aria-label={pinned ? 'Unpin from retry list' : 'Pin for retry'}
        title={pinned ? 'Unpin from retry list' : 'Pin for retry'}
        onclick={() => view.togglePin(s)}
      >
        <Icon name={pinned ? 'PinOff' : 'Pin'} />
      </Button>
      <Button disabled={changing} aria-haspopup="dialog" onclick={() => view.showDetails(s)}>
        Play details
      </Button>
    {/snippet}
  </MediaRow>
  {#if failure?.id === s.id}<Note live>{failure.message}</Note>{/if}
  <Modal
    title="Attempts"
    description={songTitle(s) + ' · ' + s.difficulty + ' · ' + player}
    bind:open={() => map.attemptsOpen, (open) => map.showAttempts(open)}
    returnFocus={() => document.getElementById(trigger)}
  >
    <Layout kind="inset">
      <strong>{songTitle(s)} · {s.difficulty} · {player}</strong>
      <LabelValue size="small" tone="muted">
        {s.mapHash
          ? 'All attempts by this player on the same revision and mode, including other mods.'
          : 'No map revision was recorded. Only this play can be identified.'}
      </LabelValue>
      <MapRows {map} attempts />
      {#if count > attemptsPerPage}
        <Pager
          page={map.attemptPage}
          size={attemptsPerPage}
          total={count}
          noun="attempts"
          change={(page) => map.readRows(page, true)}
        />
      {/if}
    </Layout>
  </Modal>
{/if}
