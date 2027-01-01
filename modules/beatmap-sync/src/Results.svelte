<script lang="ts">
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    Badge,
    songTitle,
    Button,
    Icon,
    LabelValue,
    Layout,
    MediaRow,
    Modal,
    Note,
    Panel,
    SearchField,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import type {
    Difficulty,
    Direction,
    Entry,
    Finding,
    Page,
    Query,
    Side,
    Summary,
  } from './desktop';
  import { sourceSize } from './source-size';

  let {
    table,
    direction,
    report,
    results,
    pending,
    busy,
    invalid,
    selected = $bindable(),
    difficulty = $bindable(),
    search = $bindable(),
    finding = $bindable(),
    filter,
    stableName,
    lazerName,
  }: {
    table: boolean;
    direction: Direction;
    report: Summary;
    results?: Page;
    pending: boolean;
    busy: boolean;
    invalid: boolean;
    selected: string;
    difficulty: string;
    search: string;
    finding: Query['finding'];
    filter: () => void;
    stableName: string;
    lazerName: string;
  } = $props();

  const narrow = new MediaQuery('max-width: 879px');
  const compact = new MediaQuery('max-width: 1023px');
  const roomy = new MediaQuery('min-width: 1280px');
  const labels = {
    toLazer: 'Missing in lazer',
    toStable: 'Missing in stable',
    mixed: 'Mixed',
    duplicate: 'Duplicate',
    conflict: 'Conflict',
    unknown: 'Unknown',
    match: 'Match',
  };
  let countVisible = $derived(
    report.sets -
      (direction === 'toLazer'
        ? report.toStable.sets
        : direction === 'toStable'
          ? report.toLazer.sets
          : 0),
  );
  const options = $derived([
    { value: 'differences', label: `Differences (${countVisible - report.matched})` },
    { value: 'all', label: `All sets (${countVisible})` },
    ...Object.entries(labels).map(([value, label]) => ({ value, label })),
    { value: 'failed', label: 'Failed checks' },
  ]);
  let input = $state<HTMLInputElement | null>(null);
  let dialog = $state(false);
  let items = $derived(results?.items ?? []);
  let current = $derived(items.find((item) => item.key === selected));

  function reset() {
    search = '';
    finding = 'differences';
    filter();
    input?.focus();
  }

  function plan(item: Entry) {
    if (item.finding === 'match') return 'No change';
    if (item.finding === 'toLazer' || item.finding === 'toStable') {
      if (item.failed) return 'File check failed';
      return item.finding === 'toLazer' ? 'stable → lazer' : 'lazer → stable';
    }
    return 'Held for review';
  }

  function byline(item: Entry) {
    for (const diff of item.difficulties) {
      const counts = [];
      if (diff.stable && diff.stable.copies > 1)
        counts.push(diff.stable.copies + ' stable locations');
      if (diff.lazer && diff.lazer.copies > 1) counts.push(diff.lazer.copies + ' lazer locations');
      if (counts.length) return [item.artist, diff.name, ...counts].join(' · ');
    }
    return item.artist + ' · mapped by ' + item.mapper;
  }

  function count(n: number) {
    return n === 0 ? 'Missing' : n === 1 ? '1 difficulty' : n + ' difficulties';
  }

  function opener(key: string) {
    return document.getElementById('sync-set-' + key);
  }

  async function dismiss() {
    const key = selected;
    selected = difficulty = '';
    await tick();
    opener(key)?.focus();
  }

  async function inspect(key: string) {
    if (table && selected === key) return dismiss();
    if (selected !== key) difficulty = '';
    selected = key;
    dialog = !table && compact.current;
    if (dialog) return;
    await tick();
    if (!table) document.getElementById('sync-close')?.focus({ preventScroll: true });
    else {
      opener(key)?.focus({ preventScroll: true });
      opener(key)?.closest('tr')?.nextElementSibling?.scrollIntoView({ block: 'nearest' });
    }
  }

  function escape(event: KeyboardEvent) {
    if (
      event.key !== 'Escape' ||
      event.defaultPrevented ||
      !current ||
      dialog ||
      (!table && compact.current)
    )
      return;
    if (!(event.target instanceof Element && event.target.closest('[data-sync-results]'))) return;
    event.preventDefault();
    void dismiss();
  }

  function identity(diff: Difficulty) {
    return JSON.stringify([diff.id, diff.name, diff.stable?.revision, diff.lazer?.revision]);
  }
</script>

<svelte:window onkeydown={escape} />

{#snippet findingBadge(value: Finding)}
  <Badge
    variant={value === 'match'
      ? 'success'
      : value === 'toLazer' || value === 'toStable'
        ? 'info'
        : 'warning'}
  >
    {labels[value]}
  </Badge>
{/snippet}

{#snippet revision(side: Side | null, expanded: boolean, unknown: boolean)}
  {#if side}
    <LabelValue size="small" title={side.revision}>
      {expanded ? side.revision : side.revision.slice(0, 8) + '…'}
      {#if side.copies > 1}
        · {side.copies} indexed locations{/if}
    </LabelValue>
  {:else}
    <LabelValue size="small" tone="muted">{unknown ? 'Unverified' : 'Missing'}</LabelValue>
  {/if}
{/snippet}

{#snippet difficultyButton(diff: Difficulty, active: boolean)}
  <Button
    variant="ghost"
    size="auto"
    aria-label={'Inspect ' + diff.name}
    aria-expanded={active}
    onclick={() => (difficulty = active ? '' : identity(diff))}
  >
    <strong>{diff.name}</strong>
    {#if diff.id}<LabelValue size="tiny" tone="muted">#{diff.id}</LabelValue>{/if}
    <Icon name={active ? 'ChevronUp' : 'ChevronDown'} size={14} />
  </Button>
{/snippet}

{#snippet difficultyTable(item: Entry)}
  <Layout kind={item.difficulties.length > 8 ? 'scroll' : 'tight'}>
    <Table.Root density="dense" aria-label={'Indexed difficulties for ' + songTitle(item)}>
      <Table.Header>
        <Table.Row>
          <Table.Head scope="col">Difficulty</Table.Head>
          <Table.Head scope="col">stable</Table.Head>
          <Table.Head scope="col">lazer</Table.Head>
          <Table.Head scope="col">Finding</Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each item.difficulties as diff (identity(diff))}
          {@const active = difficulty === identity(diff)}
          {@const unknown = diff.finding === 'unknown' || item.finding === 'unknown'}
          <Table.Row data-state={active ? 'selected' : undefined}>
            <Table.Cell wrap>{@render difficultyButton(diff, active)}</Table.Cell>
            <Table.Cell wrap>{@render revision(diff.stable, active, unknown)}</Table.Cell>
            <Table.Cell wrap>{@render revision(diff.lazer, active, unknown)}</Table.Cell>
            <Table.Cell>{@render findingBadge(diff.finding)}</Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  </Layout>
{/snippet}

{#snippet evidence(item: Entry)}
  {#if !table}
    <Layout kind="tight">
      <LabelValue size="small" tone="muted">{item.artist} · mapped by {item.mapper}</LabelValue>
      <Layout kind="row">
        {@render findingBadge(item.finding)}
        <Badge variant="outline">{plan(item)}</Badge>
      </Layout>
    </Layout>
  {/if}
  {#if item.files !== null && item.bytes !== null}
    <LabelValue size="small">
      {item.files}
      {item.files === 1 ? 'file' : 'files'} · {sourceSize(item.bytes)}
    </LabelValue>
  {/if}

  {#if !item.difficulties.length}
    <Note>
      This group exceeds the difficulty limit. Its revisions are unverified and excluded from
      estimates.
    </Note>
  {:else if table && !narrow.current}
    {@render difficultyTable(item)}
  {:else}
    <Layout kind={item.difficulties.length > 4 ? 'scroll' : 'tight'}>
      {#each item.difficulties as diff (identity(diff))}
        {@const active = difficulty === identity(diff)}
        <Layout kind="list-row">
          <Layout kind="tight">
            <Layout kind="between">
              {@render difficultyButton(diff, active)}
              {@render findingBadge(diff.finding)}
            </Layout>
            <Layout kind={active ? 'tight' : 'small-grid'}>
              <LabelValue>
                <LabelValue size="tiny" tone="muted">stable</LabelValue>
                {@render revision(
                  diff.stable,
                  active,
                  diff.finding === 'unknown' || item.finding === 'unknown',
                )}
              </LabelValue>
              <LabelValue>
                <LabelValue size="tiny" tone="muted">lazer</LabelValue>
                {@render revision(
                  diff.lazer,
                  active,
                  diff.finding === 'unknown' || item.finding === 'unknown',
                )}
              </LabelValue>
            </Layout>
          </Layout>
        </Layout>
      {/each}
    </Layout>
  {/if}
  {@const conflict = item.difficulties.find((d) => d.finding === 'conflict')}
  <Layout kind="tight">
    {#if conflict}
      <LabelValue size="small">
        <strong>
          {conflict.name} has two revisions{conflict.id ? ' of beatmap #' + conflict.id : ''}.
        </strong>
      </LabelValue>
    {/if}
    {#if item.failed}
      <Note>Source size unknown. Check access to the indexed files, then retry failed sets.</Note>
    {:else if item.finding === 'duplicate'}
      <Note>
        Several indexed locations share a revision. The entire set is excluded from estimates.
      </Note>
    {:else if item.finding === 'unknown' && item.difficulties.length}
      <Note>
        Uncertain revisions prevent a reliable comparison. The entire set is excluded from
        estimates.
      </Note>
    {:else if item.finding === 'mixed' || item.finding === 'conflict'}
      <Note>The entire set is excluded from estimates.</Note>
    {:else if item.finding === 'match'}
      <Note>Indexed revisions match in both installations.</Note>
    {:else if !report.checked && item.difficulties.length}
      <Note>Check files to estimate the source size for this set.</Note>
    {/if}
  </Layout>
{/snippet}

{#snippet controls()}
  <Layout kind="stackable-field-action">
    <Layout kind="search">
      <SearchField
        disabled={busy}
        quick
        compact
        label="Search beatmaps"
        placeholder="Search beatmaps"
        bind:ref={input}
        bind:value={
          () => search,
          (v) => {
            search = v;
            filter();
          }
        }
      />
      <Select
        compact
        disabled={busy}
        label="Finding"
        {options}
        bind:value={
          () => finding,
          (v) => {
            finding = v as Query['finding'];
            filter();
          }
        }
      />
    </Layout>
    <Button variant="outline" disabled={busy} onclick={reset}>
      <Icon name="FilterX" />Clear filters
    </Button>
  </Layout>
{/snippet}

{#snippet rows()}
  <Layout kind={items.length > 4 ? 'scroll' : 'stack'}>
    {#each items as item (item.key)}
      {@const active = item.key === selected}
      <MediaRow
        compact={!roomy.current}
        heading={songTitle(item)}
        open={compact.current
          ? { label: 'Open ' + songTitle(item), onclick: () => inspect(item.key) }
          : undefined}
        byline={byline(item)}
        selected={active}
      >
        <LabelValue size="tiny">
          {item.stable} stable · {item.lazer} lazer · {plan(item)}
        </LabelValue>
        {#snippet actions()}
          {@render findingBadge(item.finding)}
          <Button
            id={'sync-set-' + item.key}
            size="sm"
            variant="ghost"
            aria-label={'Inspect ' + songTitle(item)}
            aria-haspopup={compact.current ? 'dialog' : undefined}
            aria-expanded={active && (!compact.current || dialog)}
            onclick={() => inspect(item.key)}
          >
            {active && !compact.current ? 'Viewing' : 'Inspect'}
          </Button>
        {/snippet}
      </MediaRow>
    {/each}
  </Layout>
{/snippet}

{#snippet installationHeading(client: 'stable' | 'lazer', name: string)}
  {@const alias = name.trim() || client}
  {@const label =
    alias.split(/\s+/, 1)[0]?.toLowerCase() === client ? alias : client + ' · ' + alias}
  <Table.Head scope="col">
    <LabelValue truncate title={label}>{label}</LabelValue>
  </Table.Head>
{/snippet}

{#snippet comparison()}
  <Layout kind="frame">
    <Table.Root density="compact" aria-label="Beatmap comparison">
      <Table.Header>
        <Table.Row>
          <Table.Head scope="col">Beatmap set</Table.Head>
          {#if !narrow.current}
            {@render installationHeading('stable', stableName)}
            {@render installationHeading('lazer', lazerName)}
          {/if}
          <Table.Head scope="col">Finding</Table.Head>
          {#if !narrow.current}<Table.Head scope="col">Plan</Table.Head>{/if}
          <Table.Head scope="col">Details</Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each items as item (item.key)}
          {@const active = item.key === selected}
          <Table.Row
            data-state={active ? 'selected' : undefined}
            onclick={(event) => {
              if (!(event.target as Element).closest('button')) inspect(item.key);
            }}
          >
            <Table.Cell wrap>
              <Layout kind="tight">
                <LabelValue tone={active ? 'accent' : 'normal'}>
                  <strong>{songTitle(item)}</strong>
                </LabelValue>
                <LabelValue size="tiny" tone="muted">
                  {byline(item)}
                </LabelValue>
                {#if narrow.current}
                  <LabelValue size="tiny">
                    {item.stable} stable · {item.lazer} lazer · {plan(item)}
                  </LabelValue>
                {/if}
              </Layout>
            </Table.Cell>
            {#if !narrow.current}
              <Table.Cell wrap>{count(item.stable)}</Table.Cell>
              <Table.Cell wrap>{count(item.lazer)}</Table.Cell>
            {/if}
            <Table.Cell>{@render findingBadge(item.finding)}</Table.Cell>
            {#if !narrow.current}<Table.Cell>{plan(item)}</Table.Cell>{/if}
            <Table.Cell>
              <Button
                id={'sync-set-' + item.key}
                variant="ghost"
                size="sm"
                aria-label={'Inspect ' + songTitle(item)}
                aria-expanded={active}
                onclick={() => inspect(item.key)}
              >
                {active ? 'Collapse' : 'Inspect'}<Icon
                  name={active ? 'ChevronUp' : 'ChevronRight'}
                  size={14}
                />
              </Button>
            </Table.Cell>
          </Table.Row>
          {#if active}
            <Table.Row data-state="detail">
              <Table.Cell wrap colspan={narrow.current ? 3 : 6}>
                <Layout kind="inset">{@render evidence(item)}</Layout>
              </Table.Cell>
            </Table.Row>
          {/if}
        {/each}
      </Table.Body>
    </Table.Root>
  </Layout>
{/snippet}

<div data-sync-results>
  <Layout kind={table || compact.current || !items.length ? 'stack' : 'inspector'}>
    <Layout>
      {@render controls()}
      {#if invalid}
        <Note live>Shorten the search to 32 words and 1,024 bytes or fewer.</Note>
      {:else if pending && !results}
        <StateView kind="loading" title="Reading comparison…" />
      {:else if !items.length}
        {#if report.sets === report.matched && !search && finding === 'differences'}
          <StateView
            title="All indexed revisions match"
            description="Choose All sets to inspect matching difficulties."
          />
        {:else}
          <StateView
            title="No matching sets"
            description={direction === 'both'
              ? 'Try another search or finding.'
              : 'Try a different finding, search or direction.'}
          />
        {/if}
      {:else if table}
        {@render comparison()}
      {:else}
        {@render rows()}
      {/if}
    </Layout>
    {#if !table && current}
      {#if compact.current}
        <Modal
          bind:open={dialog}
          title={songTitle(current)}
          description="Indexed difficulty comparison"
          returnFocus={() => opener(selected)}
        >
          <Layout kind="inset">{@render evidence(current)}</Layout>
        </Modal>
      {:else}
        <Panel title={songTitle(current)} icon="FileMusic">
          {#snippet action()}
            <Button id="sync-close" variant="ghost" size="sm" onclick={dismiss}>
              <Icon name="X" size={14} />Close
            </Button>
          {/snippet}
          {@render evidence(current)}
        </Panel>
      {/if}
    {/if}
  </Layout>
</div>
