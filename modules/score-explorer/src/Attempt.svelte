<script lang="ts">
  import {
    Button,
    Dialog,
    Icon,
    Layout,
    LabelValue as Text,
    MediaCover,
    Note,
    Pager,
    Select,
    Table,
  } from '@osu-toolbox/ui';
  import {
    formatDelta,
    formatMetric,
    gainLabel,
    modDescription,
    scoreMods,
    scoreTime,
    comparisonModes,
    hitBreakdown,
    type Score,
  } from '@osu-toolbox/score-queries';
  import type { Workspace } from './workspace.svelte';
  import { pp, acc, sources, day, combo } from './play';
  let {
    view,
    s,
    mode,
    play,
    playingId,
    close,
    move,
    show,
  }: {
    view: Workspace;
    s: Score;
    mode: 'side' | 'bar' | 'row';
    play: (score: Score) => void;
    playingId?: string;
    close: () => void;
    move: (delta: number) => void;
    show: () => void;
  } = $props();
  let history = $derived(view.history);
  let ref = $derived(view.referenceScore);
  let labels = $derived([
    ...(history?.references.previous ? [{ value: 'previous', label: 'Previous attempt' }] : []),
    ...(history?.references.bestPP ? [{ value: 'bestPP', label: 'Best other PP' }] : []),
    ...(history?.references.bestAccuracy
      ? [{ value: 'bestAccuracy', label: 'Best accuracy' }]
      : []),
    ...(view.chosen ? [{ value: 'chosen', label: 'Chosen attempt' }] : []),
  ]);
  const metrics = [
    ['PP', 'pp', 1, ''],
    ['Accuracy', 'accuracy', 2, '%'],
    ['Misses', 'misses', 0, ''],
    ['Combo', 'combo', 0, '×'],
    ['FC PP', 'fcPp', 1, ''],
  ] as const;
  let available = $derived(view.local.includes(s.id));
  let remote = $derived(view.remote?.id === s.id ? view.remote.check : undefined);
  let opened = $state(false);
  let rank = $derived(view.page * view.size + (view.result?.ids.indexOf(s.id) ?? 0));
  function scope(value: string) {
    view.anyMods = value === 'all';
    view.history = undefined;
    view.reference = 'previous';
    void view.attempts(0, '');
  }
  function choose(value: string) {
    if (value !== 'chosen') {
      view.reference = value;
      view.chosen = '';
    }
  }
</script>

{#snippet cover(size: 'thumb' | 'hero' | 'compact')}
  <MediaCover
    src={view.artwork[s.id]}
    heading={s.title}
    byline={s.artist}
    detail={s.difficulty}
    rating={s.stars?.toFixed(2) ?? '—'}
    tag={scoreMods(s)}
    {size}
  />
{/snippet}
{#snippet actions()}
  <Layout kind="row">
    <Button
      variant="outline"
      size="sm"
      aria-pressed={view.pinned(s)}
      onclick={() => view.togglePin(s)}
    >
      <Icon name={view.pinned(s) ? 'Check' : 'ListPlus'} />{view.pinned(s)
        ? 'Pinned'
        : 'Pin for retry'}
    </Button>
    {#if view.desktop}
      {#if available || remote?.state === 'available'}
        <Button size="sm" disabled={view.busy} onclick={() => view.replay(s.id, !available)}>
          <Icon name="Download" />{available ? 'Export replay' : 'Download replay'}
        </Button>
      {:else}
        <Button
          size="sm"
          variant="secondary"
          disabled={view.checking || view.busy}
          onclick={() => view.replay(s.id, true, true)}
        >
          <Icon name="Search" />{view.checking ? 'Checking…' : 'Check online'}
        </Button>
      {/if}
    {:else}
      <Text size="tiny" tone="muted">
        {view.sample ? 'Sample · no replay' : 'Read-only · no replay'}
      </Text>
    {/if}
  </Layout>
  {#if view.desktop}
    <Layout kind="row">
      <Button variant="ghost" size="sm" onclick={() => play(s)}>
        <Icon name={playingId === s.id ? 'Pause' : 'Play'} />{playingId === s.id
          ? 'Pause song'
          : 'Play song'}
      </Button>
      {#if !available && !view.checking}<Text size="tiny" tone="muted">
          {view.replayWarning ? 'Local status unknown' : 'No local replay'}
        </Text>{/if}
    </Layout>
    {#if remote && remote.state !== 'available'}
      <Note live>
        {remote.state === 'unavailable'
          ? 'No online replay.'
          : remote.state === 'rate-limited'
            ? 'Rate limited. Retry later.'
            : remote.state === 'mismatch'
              ? 'Online score did not match.'
              : 'No online score ID.'}
      </Note>
    {/if}
  {/if}
{/snippet}
{#snippet numbers(full: boolean)}
  <Table.Root aria-label="Attempt comparison">
    <Table.Header>
      <Table.Row>
        <Table.Head scope="col">Metric</Table.Head><Table.Head scope="col">
          This play
        </Table.Head><Table.Head scope="col">
          {view.reference === 'previous' && !view.chosen ? 'Previous' : 'Reference'}
        </Table.Head><Table.Head scope="col">Change</Table.Head>
      </Table.Row>
    </Table.Header>
    <Table.Body>
      {#each metrics as [label, key, digits, unit] (key)}
        {#if full || key !== 'fcPp'}
          {@const current = s[key]}
          {@const previous = ref?.[key] ?? null}
          {@const change = formatDelta(
            current,
            previous,
            digits,
            key === 'accuracy' ? ' pts' : unit,
          )}
          {@const improved =
            current !== null &&
            previous !== null &&
            (key === 'misses' ? current < previous : current > previous)}
          <Table.Row>
            <Table.Cell><Text size="small" tone="muted">{label}</Text></Table.Cell>
            <Table.Cell numeric>
              <Text size="small"><strong>{formatMetric(current, digits, unit)}</strong></Text>
            </Table.Cell>
            <Table.Cell numeric>
              <Text size="small">{formatMetric(previous, digits, unit)}</Text>
            </Table.Cell>
            <Table.Cell numeric>
              <Text
                size="small"
                tone={previous === null || current === null || previous === current
                  ? 'muted'
                  : improved
                    ? 'positive'
                    : 'negative'}
              >
                {change}
              </Text>
            </Table.Cell>
          </Table.Row>
        {/if}
      {/each}
    </Table.Body>
  </Table.Root>
{/snippet}
{#snippet comparison()}
  <Layout kind="between">
    <strong>Attempt history</strong><Text size="tiny" tone="muted">
      {history ? history.total + ' plays' : 'Loading…'}
    </Text>
  </Layout>
  <Layout kind="options">
    {#if labels.length}
      <Select
        compact
        label="Compare against"
        options={labels}
        bind:value={() => (view.chosen ? 'chosen' : view.reference), choose}
      />
    {:else}<Text size="small" tone="muted">
        {history ? 'No matching attempts' : 'Looking up history…'}
      </Text>{/if}
    <Select
      compact
      label="Mod settings"
      options={[
        { value: 'same', label: 'Same mods' },
        { value: 'all', label: 'Any mods' },
      ]}
      bind:value={() => (view.anyMods ? 'all' : 'same'), scope}
    />
  </Layout>
  {#if ref}
    <Layout kind="between">
      <Text size="tiny" tone="muted">{day(ref)} · {scoreMods(ref)}</Text>
      <Text size="tiny" tone="muted">Same difficulty</Text>
    </Layout>
    {@render numbers(false)}
  {:else if history}
    <Note>Same player, mode and map revision. Try including other mod settings.</Note>
  {/if}
{/snippet}
{#snippet all()}
  <Dialog
    wide
    variant="ghost"
    title={s.title}
    description={s.artist + ' · ' + s.difficulty + ' · ' + s.mapper}
    trigger={history && history.total > 1
      ? 'View all ' + history.total + ' attempts'
      : 'Play details'}
    triggerLabel={'Details for ' + s.title}
    bind:open={opened}
  >
    <Layout kind="between">
      <strong>{s.player} · {comparisonModes[s.mode]}</strong>
      <Text tone="muted" size="small">{day(s)} · {scoreTime(s)} UTC</Text>
    </Layout>
    <Note>
      {modDescription(s)} · {sources(s)} · {s.rawScore.toLocaleString()} score · {combo(s)} combo
    </Note>
    <strong>Hit judgments</strong>
    <p>{hitBreakdown(s).label}</p>
    {#if ref}<Note>Reference · {day(ref)} · {scoreTime(ref)} UTC · {modDescription(ref)}</Note>{/if}
    {@render numbers(true)}
    <Note>Attempt history includes matching plays outside the current search.</Note>
    <Table.Root aria-label="Attempt history">
      <Table.Header>
        <Table.Row>
          {#each ['Played · UTC', 'Mods', 'PP', 'Accuracy', 'Misses', 'Compare'] as name (name)}<Table.Head
              scope="col"
            >
              {name}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each history?.rows ?? [] as row (row.id)}
          <Table.Row data-state={row.id === s.id ? 'selected' : undefined}>
            <Table.Cell>{day(row)} · {scoreTime(row)}</Table.Cell><Table.Cell>
              {scoreMods(row)}
            </Table.Cell>
            <Table.Cell numeric>{pp(row.pp)}</Table.Cell><Table.Cell numeric>
              {acc(row.accuracy)}
            </Table.Cell>
            <Table.Cell numeric>{row.misses}</Table.Cell>
            <Table.Cell>
              {#if s.id === row.id}This play{:else}
                <Button
                  size="sm"
                  variant="outline"
                  aria-pressed={ref?.id === row.id}
                  onclick={() => view.attempts(view.historyPage, row.id)}
                >
                  Compare
                </Button>
              {/if}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    {#if history && history.total > 8}<Pager
        page={view.historyPage}
        size={8}
        total={history.total}
        noun="attempts"
        change={(p) => view.attempts(p)}
      />{/if}
  </Dialog>
{/snippet}

{#if mode === 'bar'}
  <Layout kind="between">
    <Layout kind="line">
      {@render cover('thumb')}<Layout kind="tight">
        <Text truncate><strong>{s.title}</strong></Text><Text tone="muted" size="tiny" truncate>
          {s.artist} · {s.difficulty} · {scoreMods(s)}
        </Text>
      </Layout>
    </Layout>
    <Layout kind="row">
      {#if ref}<Layout kind="tight">
          <Text size="tiny" tone="muted">
            {!view.chosen && view.reference === 'previous' ? 'Previous attempt' : 'Reference'} · {scoreMods(
              ref,
            )}
          </Text><Text size="large">{pp(ref.pp)} PP</Text>
        </Layout>{/if}
      <Layout kind="tight">
        <Text size="tiny" tone="muted">This play</Text><Text size="large">{pp(s.pp)} PP</Text>
      </Layout>
      {#if ref}<Layout kind="tight">
          <Text size="tiny" tone="muted">Change</Text><Text
            tone={s.pp !== null && ref.pp !== null && s.pp >= ref.pp ? 'positive' : 'normal'}
            size="large"
          >
            {formatDelta(s.pp, ref.pp, 1, ' PP')}
          </Text>
        </Layout>{/if}
      <Button variant="ghost" onclick={show}><Icon name="History" />Inspect play</Button>
    </Layout>
    {@render actions()}
  </Layout>
{:else if mode === 'side'}
  <Layout kind="heading">
    <Layout kind="between">
      <strong>Selected play</strong>
      <Layout kind="line">
        <Button
          size="icon-sm"
          variant="ghost"
          disabled={rank <= 0}
          aria-label="Previous play"
          onclick={() => move(-1)}
        >
          <Icon name="ChevronLeft" />
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          disabled={rank + 1 >= (view.result?.total ?? 0)}
          aria-label="Next play"
          onclick={() => move(1)}
        >
          <Icon name="ChevronRight" />
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Close inspection panel"
          title="Close inspection panel (Escape)"
          onclick={close}
        >
          <Icon name="X" />
        </Button>
      </Layout>
    </Layout>
  </Layout>
  {@render cover('hero')}
  <Layout kind="inset">
    <Layout kind="between">
      <Text size="tiny" tone="muted">{day(s)} · {scoreTime(s)} UTC</Text><Text
        size="tiny"
        tone="muted"
      >
        {sources(s)}
      </Text>
    </Layout>
    <Layout kind="split">
      <Text size="small">Estimated PP if FC</Text><Text size="large">
        {pp(s.fcPp)}
        {#if s.fcPp !== null && s.pp !== null}<Text tone="positive" size="small">
            ({gainLabel(s)})
          </Text>{/if}
      </Text>
    </Layout>
    {@render actions()}
    <hr />
    {@render comparison()}
    <Layout kind="center">{@render all()}</Layout>
  </Layout>
{:else}
  <Layout kind="comparison">
    <Layout kind="tight">{@render cover('compact')}</Layout>
    <Layout kind="tight">
      <Layout kind="between">
        <strong>Attempt history</strong>
        <Layout kind="row">
          {#if labels.length}<Select
              compact
              label="Compare against"
              options={labels}
              bind:value={() => (view.chosen ? 'chosen' : view.reference), choose}
            />{/if}
          <Select
            compact
            label="Mod settings"
            options={[
              { value: 'same', label: 'Same mods' },
              { value: 'all', label: 'Any mods' },
            ]}
            bind:value={() => (view.anyMods ? 'all' : 'same'), scope}
          />
        </Layout>
      </Layout>
      <Table.Root density="dense" aria-label="Attempt comparison">
        <Table.Header>
          <Table.Row>
            {#each ['Attempt', 'Played · UTC', 'Mods', 'PP', 'Accuracy', 'Misses', 'Combo'] as name (name)}<Table.Head
                scope="col"
              >
                {name}
              </Table.Head>{/each}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each ref ? [s, ref] : [s] as row (row.id)}
            <Table.Row>
              <Table.Cell>{row.id === s.id ? 'This play' : 'Reference'}</Table.Cell><Table.Cell>
                {day(row)}
              </Table.Cell><Table.Cell>{scoreMods(row)}</Table.Cell>
              {#each metrics.slice(0, 4) as [label, key, digits, unit] (label)}
                <Table.Cell numeric>{formatMetric(row[key], digits, unit)}</Table.Cell>
              {/each}
            </Table.Row>
          {/each}
          {#if ref}
            <Table.Row>
              <Table.Cell colspan={3}>Change</Table.Cell>
              {#each metrics.slice(0, 4) as [label, key, digits, unit] (label)}
                <Table.Cell numeric>
                  <Text
                    tone={s[key] !== null &&
                    ref[key] !== null &&
                    (key === 'misses' ? s[key] < ref[key] : s[key] > ref[key])
                      ? 'positive'
                      : 'normal'}
                  >
                    {formatDelta(s[key], ref[key], digits, key === 'accuracy' ? ' pts' : unit)}
                  </Text>
                </Table.Cell>
              {/each}
            </Table.Row>
          {/if}
        </Table.Body>
      </Table.Root>
      {#if !ref && history}<Note>No other matching attempts.</Note>{/if}
    </Layout>
    <Layout kind="tight">{@render all()}{@render actions()}</Layout>
  </Layout>
{/if}
