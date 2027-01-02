<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  const small = new MediaQuery('(max-width: 620px)');
  import {
    Badge,
    Button,
    Icon,
    Layout,
    LabelValue,
    MediaCover,
    MediaCard,
    MediaRow,
    Note,
    Pager,
    Select,
    SplitCollection,
    Table,
  } from '@osu-toolbox/ui';
  import {
    combo,
    installed,
    pattern,
    pp,
    scenarios,
    type Candidate,
    type Picked,
    type Recommender,
  } from './model';

  let {
    rows,
    selected = $bindable(),
    scenario = $bindable(),
    table = $bindable(),
    positions,
    open,
    copy,
    desktop,
    feedback,
    busy,
  }: {
    rows: Picked[];
    selected: string;
    scenario: string;
    table: boolean;
    positions: { main: number; side: number };
    open: (m: Candidate) => void;
    copy: (m: Candidate) => void;
    desktop?: Recommender;
    feedback: string;
    busy: boolean;
  } = $props();
  const count = 6;
  const index = $derived(
    Math.max(
      0,
      rows.findIndex((r) => r.map.revision === selected),
    ),
  );
  const current = $derived(rows[index]!);
  const map = $derived(current.map);
  const page = $derived(Math.floor(index / count));
  const slice = $derived(rows.slice(page * count, (page + 1) * count));
  const preset = $derived(Number(scenario));
  const assumption = $derived(scenarios[preset]!);
  const targets = $derived(
    assumption.accuracy +
      '% target · ' +
      (map.mode === 3 ? 'Combo ignored' : assumption.misses ? '80% combo' : 'Full combo') +
      ' · ' +
      assumption.misses +
      (assumption.misses === 1 ? ' miss' : ' misses') +
      ' · ' +
      assumption.mods,
  );
  const options = $derived(
    scenarios.map((s, i) => ({
      label: map.mode === 3 ? s.label.replace(' FC', '') : s.label,
      value: String(i),
    })),
  );
  let covers = $state.raw<Record<string, string>>({});
  const cover = (c: Candidate) => c.cover ?? covers[c.revision];
  $effect(() => {
    const provider = desktop;
    const batch = slice;
    if (!provider) return;
    let stop = false;
    const urls: Record<string, string> = {};
    async function load() {
      if (!provider) return;
      for (const { map: m } of batch) {
        if (!m.clients.length) continue;
        try {
          const data = await provider.cover(m.revision);
          if (stop) return;
          if (!data.byteLength) continue;
          urls[m.revision] = URL.createObjectURL(new Blob([data]));
          covers = { ...urls };
        } catch {
          if (stop) return;
        }
      }
    }
    void load();
    return () => {
      stop = true;
      Object.values(urls).forEach((url) => URL.revokeObjectURL(url));
    };
  });
  async function switchView(next: boolean) {
    table = next;
    await tick();
    document.getElementById('pp-view')?.focus({ preventScroll: true });
    if (!small.current)
      document.getElementById('pick-' + map.revision)?.scrollIntoView({ block: 'nearest' });
  }
  function back() {
    document.getElementById('pick-' + map.revision)?.focus();
  }
  async function choose(m: Candidate) {
    selected = m.revision;
    positions.side = 0;
    await tick();
    const details = document.getElementById('pp-details');
    if (details) {
      details.focus({ preventScroll: true });
      details.scrollIntoView({ block: 'nearest' });
    }
  }
  async function changePage(p: number) {
    selected = rows[p * count]!.map.revision;
    positions.main = 0;
    positions.side = 0;
    await tick();
    back();
  }
  function escape(event: KeyboardEvent) {
    if (
      event.key === 'Escape' &&
      event.target instanceof Element &&
      event.target.closest('#pp-details, #pp-actions') &&
      !event.target.closest('select')
    ) {
      event.preventDefault();
      back();
    }
  }
</script>

<svelte:window onkeydown={escape} />
{#snippet switcher()}
  <Layout kind="group">
    <Button
      size="sm"
      variant={table ? 'ghost' : 'secondary'}
      aria-pressed={!table}
      id={!table ? 'pp-view' : undefined}
      onclick={() => switchView(false)}
    >
      <Icon name="List" />Ranked list
    </Button>
    <Button
      size="sm"
      variant={table ? 'secondary' : 'ghost'}
      aria-pressed={table}
      id={table ? 'pp-view' : undefined}
      onclick={() => switchView(true)}
    >
      <Icon name="Table2" />Table
    </Button>
  </Layout>
{/snippet}
{#snippet countLabel()}
  <h2 aria-live="polite">
    <LabelValue size="large">
      {rows.length}
      {rows.length === 1 ? 'recommendation' : 'recommendations'}
    </LabelValue>
  </h2>
{/snippet}

{#snippet estimate(m: Candidate, big = false)}
  <LabelValue
    size={big ? 'headline' : 'large'}
    tone={big || m.revision === map.revision ? 'accent' : 'normal'}
  >
    {pp(m, preset)}
  </LabelValue>
{/snippet}
{#snippet scenariosControl()}
  <Layout kind="row">
    <Select compact label="Scenario for all maps" {options} bind:value={scenario} />
    <Button variant="ghost" size="sm" onclick={() => (scenario = '0')} aria-label="Reset scenario">
      <Icon name="RotateCcw" size={14} />Reset
    </Button>
  </Layout>
{/snippet}
{#snippet actions()}
  <Layout kind="tight">
    <Layout kind="row">
      <Button disabled={busy} onclick={() => open(map)}>
        <Icon name="ExternalLink" />Open in osu!
      </Button>
      <Button variant="outline" onclick={() => copy(map)}><Icon name="Copy" />Copy link</Button>
    </Layout>
    <LabelValue size="tiny" tone="muted">Uses your default osu! client.</LabelValue>
    {#if feedback}<Note live>{feedback}</Note>{/if}
  </Layout>
{/snippet}
{#snippet tags(m: Candidate)}
  <LabelValue size="tiny" tone={m.tags.length ? 'normal' : 'muted'}>{pattern(m)}</LabelValue>
{/snippet}
{#snippet detail()}
  <div tabindex="-1" id="pp-details" aria-label="Selected difficulty" role="region">
    <Layout kind="frame">
      <MediaCover
        size="compact"
        src={cover(map)}
        heading={songTitle(map)}
        byline={map.artist}
        detail={map.difficulty}
        rating={map.stars.toFixed(2)}
        tag={assumption.mods}
      />
      <Layout kind="inset">
        <Layout kind="row">
          <Badge variant="secondary">
            <Icon name="HardDrive" size={14} />{map.clients.length
              ? 'Installed in ' + installed(map)
              : 'Not indexed'}
          </Badge>
          {@render tags(map)}
        </Layout>
        <Layout kind="tight">
          <h3><LabelValue size="large">Why this map?</LabelValue></h3>
          <LabelValue size="small">{current.reason}</LabelValue>
          {#if desktop && !map.support}<LabelValue size="tiny" tone="muted">
              Local chart · Ranked status unverified
            </LabelValue>{/if}
        </Layout>
        <Layout kind="between">
          <Layout kind="line">
            <Icon name="Calculator" /><strong>Estimated play PP</strong>
          </Layout>{@render estimate(map, true)}
        </Layout>
        <Layout kind="between">
          <Layout kind="tight">
            <LabelValue size="small">Scenario for all maps</LabelValue><LabelValue
              size="tiny"
              tone="muted"
            >
              Stable scoring
            </LabelValue>
          </Layout>
          {@render scenariosControl()}
        </Layout>
        <Layout kind="between">
          {#each [['Accuracy', map.estimates[preset]?.accuracy.toFixed(2) + '%'], ['Combo', combo(map, preset)], ['Misses', assumption.misses], ['Mods', assumption.mods]] as item (item[0])}
            <Layout kind="tight">
              <LabelValue size="tiny" tone="muted">{item[0]}</LabelValue><strong>
                {item[0] === 'Accuracy' && !map.estimates[preset] ? '—' : item[1]}
              </strong>
            </Layout>
          {/each}
        </Layout>
        {#if !map.estimates[preset]}<Note live>PP unavailable. Try another scenario.</Note>{/if}
      </Layout>
    </Layout>
  </div>
{/snippet}
{#snippet paging()}
  {#if rows.length > count}<Pager
      {page}
      size={count}
      total={rows.length}
      change={changePage}
      noun="maps"
    />{/if}
{/snippet}
{#if table}
  <Layout kind="between">{@render countLabel()}{@render switcher()}</Layout>
  <Layout kind="review">
    <Layout kind="line"><Icon name="Calculator" /><strong>Scenario for all maps</strong></Layout>
    <LabelValue size="small">Stable scoring · {targets}</LabelValue>
    {@render scenariosControl()}
  </Layout>
  <Layout kind="frame">
    <Table.Root aria-label="Ranked difficulties">
      <Table.Header>
        <Table.Row>
          {#each ['#', 'Song / Difficulty', 'Stars', 'Max combo', 'Patterns', 'Installed in', 'Est. play PP'] as heading (heading)}
            <Table.Head>{heading}</Table.Head>
          {/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each slice as row, i (row.map.revision)}
          {@const m = row.map}
          <Table.Row
            data-state={map.revision === m.revision ? 'selected' : undefined}
            onclick={(event) => {
              if (!(event.target as Element).closest('button')) void choose(m);
            }}
          >
            <Table.Cell>{page * count + i + 1}</Table.Cell>
            <Table.Cell wrap>
              <Layout kind="line">
                <MediaCover
                  size="thumb"
                  src={cover(m)}
                  heading={songTitle(m)}
                  byline={m.artist}
                /><Layout kind="tight">
                  <Button
                    variant="link"
                    size="auto"
                    id={'pick-' + m.revision}
                    aria-pressed={m.revision === map.revision}
                    aria-label={'Select ' + songTitle(m) + ' · ' + m.difficulty}
                    onclick={() => choose(m)}
                  >
                    {songTitle(m)}
                  </Button><LabelValue tone="muted" size="tiny">
                    {m.artist} · {m.difficulty}
                  </LabelValue>
                </Layout>
              </Layout>
            </Table.Cell>
            <Table.Cell numeric>★ {m.stars.toFixed(2)}</Table.Cell><Table.Cell numeric>
              {m.maxCombo}×
            </Table.Cell>
            <Table.Cell wrap>{@render tags(m)}</Table.Cell><Table.Cell>
              {installed(m)}
            </Table.Cell><Table.Cell numeric>{@render estimate(m)}</Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  </Layout>
  {@render paging()}
  <div tabindex="-1" id="pp-details" aria-label="Selected difficulty" role="region">
    <Layout kind="compact">
      <Layout kind="between">
        <Layout kind="tight">
          <LabelValue size="large">{songTitle(map)} · {map.difficulty}</LabelValue>
          <LabelValue tone="muted" size="small">
            {map.artist} · {map.stars.toFixed(2)}★ · {combo(map, preset)} · {pattern(map)}
          </LabelValue>
          <LabelValue size="small">{current.reason}</LabelValue>
          {#if desktop && !map.support}<LabelValue size="tiny" tone="muted">
              Local chart · Ranked status unverified
            </LabelValue>{/if}
        </Layout>
        <Layout kind="tight">
          {@render estimate(map, true)}<LabelValue size="tiny" tone="muted">
            {map.estimates[preset]
              ? map.estimates[preset].accuracy.toFixed(2) + '% accuracy'
              : 'Try another scenario'}
          </LabelValue>
        </Layout>
        {@render actions()}
      </Layout>
    </Layout>
  </div>
{:else}
  <SplitCollection
    label="Ranked difficulties"
    sideLabel="Difficulty inspector"
    {positions}
    inset
    resetKey={slice[0]?.map.revision}
  >
    {#snippet heading()}{@render countLabel()}{@render switcher()}{/snippet}
    {#snippet sideHeading()}<h2>
        <LabelValue size="large">Selected difficulty</LabelValue>
      </h2>{/snippet}
    {#each slice as row, i (row.map.revision)}
      {@const m = row.map}
      <MediaCard
        id={'pick-' + m.revision}
        label={'Select ' + songTitle(m) + ' · ' + m.difficulty}
        selected={m.revision === map.revision}
        onclick={() => choose(m)}
      >
        <MediaRow
          compact={small.current}
          selected={m.revision === map.revision}
          src={cover(m)}
          heading={page * count + i + 1 + '. ' + songTitle(m)}
          byline={m.artist + ' · ' + m.difficulty}
        >
          <Layout kind="row">
            {@render tags(m)}<LabelValue size="tiny" tone="muted">
              {installed(m)} · {m.maxCombo}× max
            </LabelValue>
          </Layout>
          {#snippet actions()}
            <Layout kind="row">
              <LabelValue size="small">★ {m.stars.toFixed(2)}</LabelValue>
              {@render estimate(m)}
            </Layout>
          {/snippet}
        </MediaRow>
      </MediaCard>
    {/each}
    {#snippet side()}{@render detail()}{/snippet}
    {#snippet sideFooter()}<div id="pp-actions">{@render actions()}</div>{/snippet}
    {#snippet footer()}
      {@render paging()}
      <LabelValue size="tiny" tone="muted">Ranked by fit · {targets} · Stable scoring</LabelValue>
    {/snippet}
  </SplitCollection>
{/if}
