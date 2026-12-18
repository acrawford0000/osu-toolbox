<script lang="ts">
  import { EventTimeline } from '@osu-toolbox/ui';
  let selectedEvent = $state(1);
  import {
    Button,
    Modal,
    AudioPlayer,
    Checkbox,
    ConnectionGraph,
    HistoryChart,
    Identity,
    Layout,
    PageHeader,
    Select,
  } from '@osu-toolbox/ui';
  let open = $state(false);
  const groups = [
    { id: 'north', label: 'North', value: 25, detail: 'North observations' },
    { id: 'south', label: 'South', value: 17, detail: 'South observations' },
    { id: 'east', label: 'East', value: 12, detail: 'East observations' },
    { id: 'west', label: 'West', value: 9, detail: 'West observations' },
  ];
  let center = $state.raw(groups[0]!);
  const dates = [0, 1, 2, 3, 4, 5, 6, 7, 8].map((day) => Date.UTC(2026, 0, day + 1));
  let selected = $state('count');
  let lines = $state.raw(
    ['North', 'South'].map((label, i) => ({
      label,
      detail: 'Example',
      key: i,
      visible: true,
      points: dates.map((timestamp, n) => ({
        timestamp: timestamp + i * 8 * 3600000,
        value: Math.round(n * 1.5 + i * 5 + Math.sin(n + i) * 3),
      })),
    })),
  );
  function toggle(key: number) {
    lines = lines.map((l) => (l.key === key ? { ...l, visible: !l.visible } : l));
  }
</script>

{#snippet events()}
  <EventTimeline
    duration={180000}
    current={selectedEvent}
    select={(id) => (selectedEvent = id)}
    items={[
      { id: 0, time: 48749, label: 'Intro', urgent: false },
      { id: 1, time: 84375, label: 'Timing', urgent: true },
      { id: 2, time: 126012, label: 'Outro', urgent: false },
    ]}
  />
{/snippet}

<PageHeader title="History" description="Compare independent observations at a shared cursor." />
<HistoryChart
  {lines}
  onToggle={toggle}
  decimals={0}
  suffix=""
  inverted={selected === 'rank'}
  metric={selected === 'rank' ? 'Rank' : 'Count'}
  title="Recorded values"
  description="Drag to compare dates"
>
  {#snippet toolbar()}<Select
      compact
      label="Metric"
      bind:value={selected}
      groups={[
        { label: 'Activity', options: [{ value: 'count', label: 'Count' }] },
        { label: 'Position', options: [{ value: 'rank', label: 'Rank' }] },
      ]}
    />{/snippet}
</HistoryChart>
<Checkbox
  label="Include recent observations"
  description="Example checkbox with a supporting description."
/>
<Layout kind="grid">
  <Layout kind="frame"><Identity name="North" description="Image fallback" /></Layout>
</Layout>

<Layout kind="grid">
  <AudioPlayer />
  <Button variant="outline" onclick={() => (open = true)}>Show recorded values</Button>
</Layout>
<Modal
  bind:open
  title="Recorded values"
  description="A detail view can open without changing the results layout."
>
  <Identity name="North" description="Example observation" />
</Modal>
{@render events()}
<ConnectionGraph
  label="Related observations"
  {center}
  neighbors={groups.filter((g) => g !== center)}
  select={(id) => (center = groups.find((g) => g.id === id)!)}
/>
