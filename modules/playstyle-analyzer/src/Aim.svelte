<script lang="ts">
  import {
    Button,
    songTitle,
    Note,
    Panel,
    Layout,
    Select,
    Table,
    Pager,
    LabelValue,
    Badge,
  } from '@osu-toolbox/ui';
  import { scoreMods } from '@osu-toolbox/score-queries';
  import { summarize, belongs, compatible, type Evidence, type Period } from './aim';
  let {
    rows,
    watchReplay,
    periods,
    history,
    choice = $bindable(),
    against = $bindable(),
    page = $bindable(),
    allowTrial,
  }: {
    rows: Evidence[];
    watchReplay?: (id: string, client: 'stable' | 'lazer') => void;
    periods: Period[];
    history: () => void;
    choice: string;
    against: string;
    page: number;
    allowTrial: boolean;
  } = $props();
  const period = $derived(periods.find((p) => String(p.start) + p.client === choice));
  const selected = $derived(period ? rows.filter((r) => belongs(r.score, period)) : rows);
  const result = $derived(summarize(selected));
  const choices = $derived(
    periods.map((p) => ({
      value: String(p.start) + p.client,
      label:
        p.setup +
        ' · ' +
        p.client +
        ' · ' +
        p.width +
        ' × ' +
        p.height +
        ' mm · ' +
        new Date(p.start).toISOString().slice(0, 16) +
        ' UTC',
    })),
  );
  const another = $derived(periods.find((p) => String(p.start) + p.client === against));
  const format = (value: number | null) =>
    value === null ? '—' : (value > 0 ? '+' : '') + value.toFixed(2) + ' r';
  const current = $derived(Math.min(page, Math.max(0, Math.floor((selected.length - 1) / 6))));
</script>

<Panel title="Jump aim" compact>
  {#snippet action()}<Button variant="outline" onclick={history}>Tablet history</Button>{/snippet}
  <Layout kind="duo">
    <Select
      label="Confirmed period"
      options={[{ value: '', label: 'All recordings · no area assumed' }, ...choices]}
      bind:value={
        () => choice,
        (v) => {
          choice = v;
          against = '';
          page = 0;
        }
      }
    />
    {#if period}<Select
        label="Compare with"
        options={[
          { value: '', label: 'Choose another period' },
          ...choices.filter((c) => c.value !== choice),
        ]}
        bind:value={against}
      />{/if}
  </Layout>
  <Layout kind="row">
    <Badge variant="info">
      {result.direction > 0
        ? 'Overshoot tendency'
        : result.direction < 0
          ? 'Undershoot tendency'
          : 'No clear pattern'}
    </Badge>
    <LabelValue size="large">{format(result.bias)} along travel</LabelValue>
    <Note>
      {result.side?.toFixed(2) ?? '—'} r sideways · {result.maps} qualifying maps · {result.days} UTC
      days
    </Note>
  </Layout>
  <Note live>
    {selected.length} recordings · {result.early} early · {result.on} on time ({result.over} over, {result.under}
    under, {result.on - result.over - result.under} central) · {result.late} late
  </Note>
  <Note>
    By direction · {result.directions
      .map((value, i) => ['Right', 'Left', 'Down', 'Up'][i] + ' ' + format(value))
      .join(' · ')}. Each needs two jumps on each of three maps.
  </Note>
  {#if !period}<Note>
      Choose a confirmed period for an area trial. The replay cannot identify your input device.
    </Note>
  {:else if another}
    {#if compatible(period, another)}
      {@const other = summarize(rows.filter((r) => belongs(r.score, another)))}
      <Layout kind="inset">
        <LabelValue>
          Comparison · {format(other.bias)} along travel · {other.maps} maps · {other.on} on time · {other.days}
          UTC days
        </LabelValue>
        <Note>
          {result.enough && other.enough
            ? 'Compare absolute distance from zero. Map choice, timing and practice can also explain changes.'
            : 'Collect more recordings before comparing these periods.'}
        </Note>
      </Layout>
    {:else}<Note>
        Different setup, client, profile, centre, rotation or aspect ratio. Compare matching setups
        only.
      </Note>{/if}
  {:else if result.direction && allowTrial}
    {@const scale = 1 + result.direction * 0.02}
    <Layout kind="inset">
      <LabelValue size="large">
        Optional trial · {(period.width * scale).toFixed(2)} × {(period.height * scale).toFixed(2)} mm
      </LabelValue>
      <Note>
        Try {result.direction > 0 ? '2% larger to reduce travel' : '2% smaller to increase travel'} only
        if this setup is still active and the area fits. Keep centre, rotation and display unchanged.
        Repeat the same maps across days, log a new period, then compare. Revert to {period.width} × {period.height}
        mm if worse. Nothing is applied automatically.
      </Note>
    </Layout>
  {:else}<Note>
      {!allowTrial
        ? 'Finish a recent or all-history scan for a trial. Best plays are biased.'
        : 'No trial yet. Need ≥5 maps, ≥3 UTC days, ≥60 on-time jumps (up to 20 per map), multiple directions and consistent bias across days.'}
    </Note>{/if}
  <Note>
    On consecutive circle jumps, measure the cursor at one isolated press along the line between
    centres, in mod-adjusted radii (r). Positive is past centre. Within ±0.20 r counts as central.
    Only presses within ±16 ms contribute to bias. Map medians need six on-time jumps in a play.
    Timing and map selection can also affect these estimates.
  </Note>
</Panel>
{#if selected.length}
  <Panel title="Supporting recordings" compact>
    <Table.Root aria-label="Supporting recordings">
      <Table.Header>
        <Table.Row>
          {#each ['Beatmap', 'Played', 'On time', 'Along', 'Sideways', 'Over / under'] as title (title)}<Table.Head>
              {title}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header><Table.Body>
        {#each selected.slice(current * 6, current * 6 + 6) as row (row.score.id)}
          <Table.Row>
            <Table.Cell wrap>
              {songTitle(row.score)} [{row.score.difficulty}] · {scoreMods(row.score)}
              {#if watchReplay}<Button
                  variant="link"
                  aria-label={'Watch ' + songTitle(row.score)}
                  onclick={() => watchReplay?.(row.score.id, row.score.source)}
                >
                  Watch
                </Button>{/if}
            </Table.Cell>
            <Table.Cell>
              {row.score.date.slice(0, 16).replace('T', ' ')} UTC<Note>{row.score.source}</Note>
            </Table.Cell>
            <Table.Cell numeric>{row.on} / {row.count}</Table.Cell><Table.Cell numeric>
              {format(row.bias)}
            </Table.Cell><Table.Cell numeric>{row.side?.toFixed(2) ?? '—'}</Table.Cell><Table.Cell
              numeric
            >
              {row.over} / {row.under}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    {#if selected.length > 6}<Pager
        page={current}
        size={6}
        total={selected.length}
        noun="recordings"
        change={async (i) => {
          page = i;
        }}
      />{/if}
  </Panel>
{/if}
