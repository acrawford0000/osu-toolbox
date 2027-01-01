<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { Button, LabelValue, Layout, Table } from '@osu-toolbox/ui';
  import { modDescription, scoreMods, scoreTime } from '@osu-toolbox/score-queries';
  import { attemptsPerPage, type ScoreMapState } from './atlasState.svelte';
  import { acc, day, pp, sources } from './play';

  let { map, attempts = false }: { map: ScoreMapState; attempts?: boolean } = $props();
  let rows = $derived(attempts ? map.attemptRows : map.rows);
  let indices = $derived(attempts ? map.attempts : map.matches);
  let offset = $derived(attempts ? map.attemptPage * attemptsPerPage : map.page * map.size);
</script>

<Table.Root aria-label={attempts ? 'Attempts on this map' : 'Matching plays'} density="compact">
  <Table.Header>
    <Table.Row>
      <Table.Head>{attempts ? 'Attempt' : 'Play'}</Table.Head>
      <Table.Head>Played (UTC)</Table.Head>
      {#if !attempts}
        <Table.Head>Player</Table.Head>
        <Table.Head>Map region</Table.Head>
      {/if}
      <Table.Head>Mods</Table.Head>
      <Table.Head>PP</Table.Head>
      <Table.Head>Accuracy</Table.Head>
      <Table.Head>Misses</Table.Head>
      <Table.Head>Source</Table.Head>
    </Table.Row>
  </Table.Header>
  <Table.Body>
    {#each rows as s, i (s.id)}
      {@const index = indices[offset + i]!}
      {@const region = map.data?.regions[map.data.group[index]!]}
      {@const selected = s.id === map.selectedId}
      {@const hidden = attempts && !map.matches.includes(index)}
      {@const stamp = day(s) + ' ' + scoreTime(s)}
      <Table.Row data-state={selected ? 'selected' : undefined}>
        <Table.Cell>
          <Layout kind="tight">
            <Layout kind="line">
              <Button
                variant="link"
                size="auto"
                aria-pressed={selected}
                aria-label={attempts
                  ? (hidden ? 'Clear filters and select attempt ' : 'Select attempt ') + stamp
                  : 'Select ' + songTitle(s) + ' · ' + s.difficulty + ' · ' + stamp}
                onclick={() => (attempts ? map.chooseAttempt(index) : map.select(index, true))}
              >
                {#if attempts}
                  {hidden ? 'Clear filters and select' : selected ? 'Selected' : 'Select'}
                {:else}
                  <LabelValue truncate title={s.title}>{songTitle(s)}</LabelValue>
                {/if}
              </Button>
            </Layout>
            {#if !attempts}
              <LabelValue truncate title={s.artist + ' · ' + s.difficulty} size="tiny" tone="muted">
                {s.artist} · {s.difficulty}
              </LabelValue>
            {/if}
          </Layout>
        </Table.Cell>
        <Table.Cell>{stamp}</Table.Cell>
        {#if !attempts}
          <Table.Cell>{s.playerGroup?.label ?? s.player}</Table.Cell>
          <Table.Cell>{region?.mode} · {region?.label}</Table.Cell>
        {/if}
        <Table.Cell title={modDescription(s)}>{scoreMods(s)}</Table.Cell>
        <Table.Cell>{pp(s.pp)}</Table.Cell>
        <Table.Cell>{acc(s.accuracy)}</Table.Cell>
        <Table.Cell>{s.misses}</Table.Cell>
        <Table.Cell>{sources(s)}</Table.Cell>
      </Table.Row>
    {/each}
  </Table.Body>
</Table.Root>
