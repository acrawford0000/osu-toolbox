<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Button,
    Checkbox,
    ConnectionGraph,
    Icon,
    LabelValue,
    Layout,
    Metrics,
    Modal,
    Note,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { tagLabel, type PatternCount } from '@osu-toolbox/score-queries';
  import { modes } from './play';
  import type { Workspace } from './workspace.svelte';

  let { view }: { view: Workspace } = $props();
  const trigger = $props.id();
  const primary = ['skillset/jumps', 'skillset/streams', 'skillset/alt'];
  let tags = $derived(view.patterns);
  let report = $derived(tags.report);
  let selected = $state('');
  let estimated = $state(true);
  let summary = $derived(tags.summary);
  const reasons = [
    ['lowConfidence', 'Low confidence'],
    ['pending', 'Unprocessed'],
    ['unavailable', 'File unavailable'],
    ['unsupported', 'Unsupported'],
    ['converted', 'Conversion'],
    ['unresolved', 'Unresolved hash'],
  ] as const;
  let visibleReasons = $derived(reasons.filter(([key]) => summary?.total[key]));

  function rank(entries: ReadonlyMap<string, PatternCount> | undefined) {
    return Array.from(entries ?? [], ([id, counts]) => ({
      id,
      label: tagLabel(id),
      value: counts.community + (estimated ? counts.estimated : 0),
      ...counts,
    }))
      .filter((item) => item.value > 0)
      .sort((a, b) => b.value - a.value || a.label.localeCompare(b.label));
  }
  let all = $derived(rank(summary?.nodes));
  let quick = $derived.by(() => {
    const keys =
      tags.mode === '0' ? primary.filter((id) => all.some((item) => item.id === id)) : [];
    return [...new Set([...keys, ...all.map((item) => item.id)])].slice(0, 3);
  });
  let current = $derived(
    all.find((item) => item.id === selected) ?? all.find((item) => item.id === quick[0]),
  );
  let related = $derived(rank(current ? summary?.nodes.get(current.id)?.related : undefined));
  let first = $derived(related[0]);

  function maps(n: number) {
    return n.toLocaleString() + (n === 1 ? ' map' : ' maps');
  }
  function provenance(counts: PatternCount) {
    return (
      counts.community.toLocaleString() +
      ' community' +
      (estimated ? ' · ' + counts.estimated.toLocaleString() + ' estimated' : '')
    );
  }

  async function reload(player: string, mode: string) {
    const workspace = view;
    // Another app may have classified more maps without changing score history.
    await workspace.patterns.refresh(player, mode, true);
    if (workspace.filters.pattern && !workspace.patterns.error && !workspace.patterns.analyzing)
      void workspace.refresh(workspace.page);
  }
  function show() {
    selected = view.filters.pattern?.tag ?? '';
    estimated = view.filters.pattern?.estimated ?? true;
    tags.open = true;
    void reload(view.filters.player, view.filters.mode);
  }
  onMount(() => {
    if (tags.open) show();
  });
  function apply() {
    if (!current) return;
    view.patch({ player: tags.player, mode: tags.mode, pattern: { tag: current.id, estimated } });
    tags.open = false;
  }
</script>

<Button id={trigger} variant="ghost" onclick={show}>
  <Icon name="Layers" />{tags.analyzing ? 'Analyzing tags…' : 'Gameplay tags'}
</Button>
<Modal
  title="Gameplay tags"
  description="Explore tags on the maps you play and filter scores by the center tag."
  bind:open={() => tags.open, (open) => (tags.open = open)}
  returnFocus={() => document.getElementById(trigger)}
>
  {#snippet actions()}
    <Button size="sm" disabled={!current || tags.analyzing} onclick={apply}>Filter scores</Button>
  {/snippet}
  <Layout kind="inset">
    <Layout kind="field-action">
      <Select
        compact
        icon="UserRound"
        label="Tag player"
        options={[{ value: '', label: 'All players' }, ...view.summary.players]}
        bind:value={() => tags.player, (value) => void tags.refresh(value)}
      />
      <Select
        compact
        label="Tag mode"
        options={modes.slice(1)}
        bind:value={
          () => tags.mode || '0',
          (value) => {
            selected = '';
            void tags.refresh(tags.player, value);
          }
        }
      />
    </Layout>
    {#if tags.error}
      <Layout kind="between">
        <p role="alert">{tags.error}</p>
        {#if !summary}
          <Button size="sm" variant="outline" onclick={() => reload(tags.player, tags.mode)}>
            Try again
          </Button>
        {/if}
      </Layout>
    {/if}
    {#if summary && report}
      <Metrics
        items={[
          { label: 'Maps played', value: summary.maps.toLocaleString() },
          { label: 'Community', value: summary.community.toLocaleString() },
          { label: 'Estimated', value: summary.estimated.toLocaleString() },
          {
            label: 'Untagged',
            value: summary.total.untagged.toLocaleString(),
          },
        ]}
      />
      {#if summary.nodes.size}
        <Layout kind="between">
          <Layout kind="row">
            {#each quick as id (id)}
              <Button
                size="sm"
                variant={current?.id === id ? 'secondary' : 'outline'}
                aria-pressed={current?.id === id}
                onclick={() => (selected = id)}
              >
                {tagLabel(id)}
              </Button>
            {/each}
          </Layout>
          <Checkbox label="Include estimates" bind:checked={estimated} />
        </Layout>
      {/if}
      {#if current}
        <Select
          label="Gameplay tag"
          compact
          options={all.map((item) => ({
            value: item.id,
            label: item.label + ' · ' + maps(item.value) + ' · ' + provenance(item),
          }))}
          bind:value={() => current?.id ?? '', (value) => (selected = value)}
        />
        <Layout kind="tight">
          {#if related.length}
            <LabelValue size="small" tone="muted">
              Select a circle to explore that tag. Outer counts show maps with both tags.
            </LabelValue>
          {/if}
          <ConnectionGraph
            label="Gameplay tag connections"
            center={{ ...current, detail: current.id + ' · ' + provenance(current) }}
            neighbors={related.map((node) => ({
              ...node,
              detail:
                'Focus on ' +
                node.label +
                ' · ' +
                maps(node.value) +
                ' with both tags · ' +
                provenance(node),
            }))}
            select={(id) => (selected = id)}
          />
        </Layout>
        <Note live>
          {#if first}
            <strong>{current.label} + {first.label}</strong> · {first.value.toLocaleString()} of
            {maps(current.value)} ({((first.value * 100) / current.value).toFixed(1)}%) · {provenance(
              first,
            )}
          {:else}
            {maps(current.value)} with {current.label}. No other gameplay tags appear alongside it.
          {/if}
        </Note>
      {:else if !summary.maps}
        <StateView
          title="No maps for this player and mode"
          description="Try another player or mode."
        />
      {:else if summary.estimated}
        <Note live>
          Only estimated tags are available here. Turn on Include estimates to see them.
        </Note>
      {:else}
        <Note live>
          No tags yet. Analyze available local maps to check their native mode and estimate missing
          tags.
        </Note>
      {/if}
      <hr />
      <Layout kind="between">
        {#if tags.analyzing}
          <Note live>
            {tags.stopping ? 'Stopping…' : 'Analyzing all modes…'}
            {#if tags.total}{tags.processed.toLocaleString()} / {maps(tags.total)}{/if}
          </Note>
          <Button
            size="sm"
            variant="outline"
            disabled={tags.stopping}
            onclick={() => tags.cancel()}
          >
            Cancel analysis
          </Button>
        {:else}
          <LabelValue size="small" tone="muted">
            Community · {report.communityVersion} · Model · {report.version}
          </LabelValue>
          <Button variant="outline" size="sm" onclick={() => view.analyzePatterns()}>
            <Icon name="ChartNoAxesCombined" />Analyze local maps
          </Button>
        {/if}
      </Layout>
      {#if tags.stopped}<Note live>
          Analysis stopped. Run it again to reuse completed batches.
        </Note>{/if}
      {#if summary.total.untagged}
        <Layout kind="tight">
          <strong>Untagged maps by star rating</strong>
          <LabelValue size="small" tone="muted">
            For this player and mode, each map uses its latest rated no-mod play when available,
            otherwise its latest rated play. Unknown means no rating is available.
          </LabelValue>
          <Table.Root density="compact" aria-label="Untagged maps by star rating">
            <Table.Header>
              <Table.Row>
                <Table.Head scope="col">Stars</Table.Head>
                <Table.Head scope="col">Played</Table.Head>
                <Table.Head scope="col">Untagged</Table.Head>
                {#each visibleReasons as [key, label] (key)}
                  <Table.Head scope="col">{label}</Table.Head>
                {/each}
              </Table.Row>
            </Table.Header>
            <Table.Body>
              {#each [...summary.bands, summary.total] as row (row.label)}
                <Table.Row>
                  <Table.Head scope="row">{row.label}</Table.Head>
                  <Table.Cell numeric>{row.played.toLocaleString()}</Table.Cell>
                  <Table.Cell numeric>{row.untagged.toLocaleString()}</Table.Cell>
                  {#each visibleReasons as [key] (key)}
                    <Table.Cell numeric>{row[key].toLocaleString()}</Table.Cell>
                  {/each}
                </Table.Row>
              {/each}
            </Table.Body>
          </Table.Root>
          {#if summary.total.pending}
            <LabelValue size="small" tone="muted">
              Unprocessed maps have no current result. Analyze local maps to check which files are
              available.
            </LabelValue>
          {/if}
        </Layout>
      {/if}
      <Layout kind="tight">
        <LabelValue size="tiny" tone="muted">
          Counts include each played revision once, before other filters. Only native maps receive
          tags. Local analysis checks all players and modes and estimates missing tags from map
          patterns.
        </LabelValue>
        <LabelValue size="tiny" tone="muted">
          Whole library · {report.reused.toLocaleString()} cached · {report.missing.toLocaleString()}
          unchecked or unresolved · {report.abstained.toLocaleString()} low confidence · {(
            report.converted ?? 0
          ).toLocaleString()} conversions only
        </LabelValue>
      </Layout>
    {:else if !tags.error}
      <Note live>Loading gameplay tags…</Note>
    {/if}
  </Layout>
</Modal>
