<script lang="ts">
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import { Badge, Button, Icon, LabelValue, Layout, Table } from '@osu-toolbox/ui';
  import type { Recording } from './desktop';
  import { accuracy, title } from './library';
  let {
    rows,
    selected,
    inspect,
    mark,
    details,
    order,
  }: {
    rows: Recording[];
    selected: string;
    mark: Snippet<[Recording]>;
    inspect: (row: Recording) => void;
    details: Snippet<[Recording]>;
    order: string;
  } = $props();
  const narrow = new MediaQuery('max-width: 759px');
  const compact = new MediaQuery('max-width: 999px');
  const tiny = new MediaQuery('max-width: 499px');
  const columns = $derived(tiny.current ? 2 : narrow.current ? 4 : compact.current ? 6 : 9);
</script>

<Table.Root aria-label="Recordings" density="compact">
  <Table.Header>
    <Table.Row>
      <Table.Head scope="col">Beatmap</Table.Head>
      {#if !tiny.current}
        <Table.Head scope="col">Player</Table.Head>
        <Table.Head scope="col">Played {order === 'oldest' ? '↑' : !order ? '↓' : ''}</Table.Head>
      {/if}
      {#if !compact.current}
        <Table.Head scope="col">Mods</Table.Head>
        <Table.Head scope="col">Accuracy {order === 'accuracy' ? '↓' : ''}</Table.Head>
        <Table.Head scope="col">Combo {order === 'combo' ? '↓' : ''}</Table.Head>
      {/if}
      {#if !narrow.current}
        <Table.Head scope="col">Copies</Table.Head>
        <Table.Head scope="col">Beatmap file</Table.Head>
      {/if}
      <Table.Head scope="col">Details</Table.Head>
    </Table.Row>
  </Table.Header>
  <Table.Body>
    {#each rows as row, i (row.key)}
      {@const active = selected === row.key}
      {@const play = row.attempt}
      <Table.Row data-state={active ? 'selected' : undefined}>
        <Table.Cell wrap>
          <Layout kind="line">
            {@render mark(row)}
            {#if row.favorite}<LabelValue tone="accent">
                <Icon name="Star" size={14} />
              </LabelValue>{/if}
            <LabelValue>
              <strong>{title(row)}</strong>
              {#if play.difficulty}[{play.difficulty}]{/if}
            </LabelValue>
          </Layout>
          {#if narrow.current && (row.copies.length > 1 || row.mapAvailable !== true)}
            <Layout kind="row">
              {#if row.copies.length > 1}<Badge>{row.copies.length} copies</Badge>{/if}
              {#if row.mapAvailable === false}
                <Badge variant="warning">Missing beatmap</Badge>
              {:else if row.mapAvailable === null}
                <LabelValue tone="muted" size="tiny">Beatmap unchecked</LabelValue>
              {/if}
            </Layout>
          {/if}
          {#if tiny.current}
            <LabelValue size="tiny" tone="muted">
              {play.player} · {play.date.slice(0, 16).replace('T', ' ') || 'Unknown date'}
            </LabelValue>
          {/if}
        </Table.Cell>
        {#if !tiny.current}
          <Table.Cell wrap>{play.player || 'Unknown'}</Table.Cell>
          <Table.Cell numeric>
            {#if play.date}
              <Layout kind="tight">
                {play.date.slice(11, 16)}
                <LabelValue tone="muted" size="tiny">{play.date.slice(0, 10)}</LabelValue>
              </Layout>
            {:else}Unknown{/if}
          </Table.Cell>
        {/if}
        {#if !compact.current}
          <Table.Cell>
            <LabelValue truncate title={play.modsDisplay}>{play.modsDisplay || 'NM'}</LabelValue>
          </Table.Cell>
          <Table.Cell numeric><strong>{accuracy(play.accuracy)}</strong></Table.Cell>
          <Table.Cell numeric>{play.combo}×</Table.Cell>
        {/if}
        {#if !narrow.current}
          <Table.Cell numeric>{row.copies.length}</Table.Cell>
          <Table.Cell>
            {#if row.mapAvailable === null}
              <LabelValue tone="muted">Unchecked</LabelValue>
            {:else if row.mapAvailable}
              <LabelValue tone="muted">Found</LabelValue>
            {:else}<Badge variant="warning">Missing</Badge>{/if}
          </Table.Cell>
        {/if}
        <Table.Cell>
          <Button
            id={'replay-row-' + i}
            variant="ghost"
            size="sm"
            aria-label={(active ? 'Hide ' : 'Inspect ') +
              title(row) +
              ' by ' +
              play.player +
              ' ' +
              play.date}
            aria-expanded={active}
            aria-controls={active ? 'replay-details' : undefined}
            onclick={() => inspect(row)}
          >
            <Icon name={active ? 'ChevronUp' : 'ChevronDown'} size={14} />
            {active ? 'Hide' : 'Inspect'}
          </Button>
        </Table.Cell>
      </Table.Row>
      {#if active}
        <Table.Row data-state="detail">
          <Table.Cell colspan={columns} id="replay-details" wrap>
            <Layout kind="inset">{@render details(row)}</Layout>
          </Table.Cell>
        </Table.Row>
      {/if}
    {/each}
  </Table.Body>
</Table.Root>
